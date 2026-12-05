//! The lazy copy-back (`VICTORY_LAZY_BACK=1`; `docs/h17-cpu.md` §1g): what
//! shaders write in a small copy of write-combined title memory stays on the
//! card until something touches it.
//!
//! At a submission ([`split`]) the declared ranges of a fit copy
//! ([`crate::shadow::Shadow::lazy_fit`]) leave the submission's copy-back: no
//! compare, no fetch, no landing. The whole 4 KiB pages they hold lose their
//! access ([`PAGES`]), and the declaring submission stays "in the air" for the
//! copy (its ranges are not done with: [`crate::shadow::Shadow::copy_back_done`]
//! waits for the bringing back). The rules of which writer's bytes a touch gets,
//! and of the snapshots on the card that keep them, are
//! [`crate::cache2::lazy`]'s.
//!
//! A touch ([`fault`], [`need`]) brings the copy's region back as the relay
//! would have landed it: the bytes now on the card (or in a snapshot) against
//! the copy's CPU side, through [`crate::shadow::Shadow::card_merge_relay`];
//! a byte only the title changed stays the title's. What is fetched goes
//! through a copy queue, list, read-back buffer and fence of this module's own
//! ([`Fetcher`]), never through the submission lock.
//!
//! Who touches decides what is waited for:
//! - the title's code and the kernel on its behalf get the bytes of the last
//!   writer the title was told of ([`crate::host::finished`]); none told yet,
//!   they get title memory as it is (the old bytes, as on the console before
//!   the card has run), and the region comes back on [`service`]'s thread once
//!   the writer has been told;
//! - our own code (a step of a submission that reads title memory, a buffer
//!   let go) gets the bytes of the last writer, waited for on the card;
//! - our fault-taking copies get their failing exit, and the region comes
//!   back on [`service`]'s thread: they may hold a lock the bringing back
//!   takes.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

use crate::cache2::lazy::{Declared, Lazy, PAGE, Runs, Source};
use crate::shadow::Shadow;

/// `VICTORY_LAZY_BACK=1`: off unless asked. It needs the fault-taking copies
/// (`VICTORY_SAFE_COPY`), the relay and copies in the card's memory.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var_os("VICTORY_LAZY_BACK").is_some_and(|v| v == "1");
        let can = crate::safecopy::on() && crate::shadow::relay() && crate::shadow::cards();
        if asked {
            if can {
                tracing::info!(
                    most_kb = most() >> 10,
                    slots_mb = slots_most() >> 20,
                    "what shaders write in small copies of write-combined title memory stays on the card until touched (VICTORY_LAZY_BACK=1)"
                );
            } else {
                tracing::warn!("VICTORY_LAZY_BACK=1 is left off: it needs VICTORY_SAFE_COPY, the relay and copies in the card's memory");
            }
        }
        asked && can
    })
}

/// The largest copy made lazy (`VICTORY_LAZY_BACK_MAX_KB`, 4096 unless given).
/// Copies of write-combined memory of 1 MB or more are left on the card with no
/// copy-back at all by `VICTORY_WC_NO_BACK` (on in the launcher), so with it
/// this takes those under 1 MB.
fn most() -> usize {
    static MOST: OnceLock<usize> = OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_LAZY_BACK_MAX_KB").ok().and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(4096) << 10
    })
}

/// The card memory the snapshots may take in all (`VICTORY_LAZY_BACK_SLOTS_MB`,
/// 256 unless given): two slots of its size for each copy made lazy.
fn slots_most() -> u64 {
    static MOST: OnceLock<u64> = OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_LAZY_BACK_SLOTS_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(256) << 20
    })
}

/// Who touches a lazy region ([`need`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    /// The title's code (a fault).
    Title,
    /// The kernel, for the title (a file read into it or written from it).
    Kernel,
    /// Our own code, in the order of the submissions (a step that reads or
    /// writes title memory).
    Ours,
    /// The title let go of the buffer: its memory may be someone else's next.
    Release,
}

/// Title pages (4 KiB, by number) without access for a lazy copy: set before
/// the protection, cleared after it is given back.
static PAGES: crate::watch::Bits = crate::watch::Bits::new();

/// Whether `at` lies in a page a lazy copy holds without access.
#[inline]
pub(crate) fn page_lazy(at: usize) -> bool {
    PAGES.any(at / PAGE, at / PAGE + 1)
}

/// What a writer declared (as declared: `Shadow::copy_back_done` takes the
/// same), and the number of the last send of CPU sides to the card taken
/// before its submission (what a fetch that ran after its lists holds).
struct WriterInfo {
    declared: Vec<(usize, usize)>,
    sent_before: u64,
}

/// A copy's lazy state, with what it needs on the card.
struct Entry {
    copy: Weak<Shadow>,
    /// Held while it is lazy: its card side holds what shaders wrote.
    held: Option<Arc<Shadow>>,
    lazy: Lazy,
    /// Two buffers of the copy's card size, made when it is first made lazy.
    slots: Option<[ID3D12Resource; 2]>,
    /// Each run of the region, as title addresses, with the protection it had.
    saved: Vec<((usize, usize), u32)>,
    writers: BTreeMap<u64, WriterInfo>,
    /// A bringing back is under way: others wait for [`CHANGED`].
    busy: bool,
    /// Found unfit (aliased memory, another protection): not tried again.
    unfit: bool,
    /// The bytes its slots take.
    slot_bytes: u64,
}

#[derive(Default)]
struct State {
    copies: HashMap<u64, Entry>,
    /// The protected runs: start → (end, copy).
    runs: BTreeMap<usize, (usize, u64)>,
    slot_bytes: u64,
    /// The host fence's value behind each submission, by number.
    fences: BTreeMap<u64, u64>,
    heads: u64,
}

static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(|| Mutex::new(State::default()));

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Told when a bringing back ends (`Entry::busy`).
static CHANGED: Condvar = Condvar::new();

/// The oldest `WriterInfo::sent_before` of a lazy writer ([`oldest_send`]).
static OLDEST_SEND: AtomicU64 = AtomicU64::new(u64::MAX);

/// Per frame (the report): MB left on the card (declared bytes), regions made
/// lazy, snapshots, bringings back by who (title, kernel, ours, release, ours
/// failed over to the thread, early), microseconds bringing back and the
/// longest, MB brought back, copies resting after a touch, protections that
/// failed.
pub(crate) static STATS: [AtomicU64; 14] = [const { AtomicU64::new(0) }; 14];
mod stat {
    pub(super) const LEFT: usize = 0;
    pub(super) const MADE: usize = 1;
    pub(super) const SNAPSHOTS: usize = 2;
    pub(super) const BY: usize = 3; // 3..=6: title, kernel, ours, release
    pub(super) const FAILED_OVER: usize = 7;
    pub(super) const EARLY: usize = 8;
    pub(super) const US: usize = 9;
    pub(super) const LONGEST_US: usize = 10;
    pub(super) const BACK_BYTES: usize = 11;
    pub(super) const RESTING: usize = 12;
    pub(super) const REFUSED: usize = 13;
}

fn add(i: usize, n: u64) {
    STATS[i].fetch_add(n, Ordering::Relaxed);
}

/// Sends of CPU sides to the card noted after this one must stay noted
/// (`crate::shadow::card_dirty`): a lazy writer's bringing back merges a fetch
/// taken after it.
pub(crate) fn oldest_send() -> u64 {
    OLDEST_SEND.load(Ordering::Acquire)
}

fn note_oldest(s: &State) {
    let oldest = s.copies.values().flat_map(|e| e.writers.values().map(|w| w.sent_before)).min().unwrap_or(u64::MAX);
    OLDEST_SEND.store(oldest, Ordering::Release);
}

/// A snapshot of a lazy copy's region to take on the card at the head of a
/// submission, before its lists ([`crate::host`]'s `card_record`): each run
/// from the copy's card side to the same offsets of the slot.
pub(crate) struct HeadCopy {
    pub(crate) card: ID3D12Resource,
    pub(crate) slot: ID3D12Resource,
    pub(crate) runs: Runs,
    /// Its number on [`heads_fence`].
    pub(crate) number: u64,
}

/// The fence signalled behind the snapshots, with the numbers of
/// [`HeadCopy::number`].
pub(crate) fn heads_fence() -> Option<&'static ID3D12Fence> {
    struct Fence(ID3D12Fence);
    // SAFETY: fences are free-threaded.
    unsafe impl Send for Fence {}
    // SAFETY: as above.
    unsafe impl Sync for Fence {}
    static FENCE: OnceLock<Option<Fence>> = OnceLock::new();
    FENCE
        .get_or_init(|| {
            let host = crate::host::host()?;
            // SAFETY: plain creation.
            unsafe { host.device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) }.ok().map(Fence)
        })
        .as_ref()
        .map(|f| &f.0)
}

/// Submission `number` goes to the card behind host fence value `fence`.
pub(crate) fn flight_fence(number: u64, fence: u64) {
    if !on() {
        return;
    }
    let mut s = state();
    s.fences.insert(number, fence);
    // (Writers older than every lazy one are of no use.)
    let oldest = s.copies.values().filter_map(|e| e.writers.keys().next().copied()).min().unwrap_or(number);
    let keep = s.fences.split_off(&oldest.min(number));
    s.fences = keep;
}

/// The declared ranges of submission `flight` (numbered `crate::shadow`'s way),
/// in `frame`: those of fit copies are left on the card, but for the parts in
/// pages shared with other memory. Returns the ranges still to be copied back,
/// and the snapshots to take at the head of the submission. `sent_before`: the
/// number of the last send of CPU sides taken so far.
pub(crate) fn split(
    declared: Vec<(Arc<Shadow>, Vec<(usize, usize)>)>,
    flight: u64,
    frame: u64,
    sent_before: u64,
) -> (Vec<(Arc<Shadow>, Vec<(usize, usize)>)>, Vec<HeadCopy>) {
    if !on() {
        return (declared, Vec::new());
    }
    let mut out = Vec::with_capacity(declared.len());
    let mut heads = Vec::new();
    for (shadow, ranges) in declared {
        let unfit = shadow.lazy_unfit().or_else(|| ((shadow.span().1 as usize) > most()).then_some("larger than VICTORY_LAZY_BACK_MAX_KB"));
        if let Some(why) = unfit {
            seen(&shadow, why, &ranges);
            out.push((shadow, ranges));
            continue;
        }
        let eager = declare(&shadow, &ranges, flight, frame, sent_before, &mut heads);
        if !eager.is_empty() {
            out.push((shadow, eager));
        }
    }
    (out, heads)
}

/// [`split`] of one copy: the ranges (or parts) still to be copied back.
fn declare(
    shadow: &Arc<Shadow>,
    ranges: &[(usize, usize)],
    flight: u64,
    frame: u64,
    sent_before: u64,
    heads: &mut Vec<HeadCopy>,
) -> Vec<(usize, usize)> {
    let (start, len) = shadow.span();
    let (start, len) = (start as usize, len as usize);
    let id = shadow.id();
    let mut s = state();
    // A bringing back of this copy under way: its region must be back before
    // this submission's lists can write the card side again.
    while s.copies.get(&id).is_some_and(|e| e.busy) {
        s = CHANGED.wait(s).unwrap_or_else(|e| e.into_inner());
    }
    if !s.copies.contains_key(&id) {
        if s.copies.len() > 4096 {
            let mut freed = 0;
            s.copies.retain(|_, e| {
                let keep = e.held.is_some() || e.copy.strong_count() > 0;
                if !keep {
                    freed += e.slot_bytes;
                }
                keep
            });
            s.slot_bytes -= freed;
        }
        let unfit = !crate::shadow::alone(start as u64, len as u64);
        if unfit {
            let (buffers, loose) = crate::shadow::sharing(start as u64, len as u64);
            seen(shadow, &format!("its memory is shared: {buffers} title buffers and {loose} copies by address over it"), ranges);
        } else {
            seen(shadow, "made lazy when declared", ranges);
        }
        s.copies.insert(
            id,
            Entry {
                copy: Arc::downgrade(shadow),
                held: None,
                lazy: Lazy::default(),
                slots: None,
                saved: Vec::new(),
                writers: BTreeMap::new(),
                busy: false,
                unfit,
                slot_bytes: 0,
            },
        );
    }
    let mut eager = Vec::new();
    for &(address, end) in ranges {
        let (from, to) = (address.saturating_sub(start).min(len), end.saturating_sub(start).min(len));
        let s = &mut *s;
        let Some(entry) = s.copies.get_mut(&id) else {
            eager.push((address, end));
            continue;
        };
        if entry.unfit {
            eager.push((address, end));
            continue;
        }
        let mut next = entry.lazy.clone();
        let heads_now = s.heads;
        let d = next.declare(start, from, to, flight, frame, || heads_now + 1);
        let Declared::Lazy { protect, eager: parts, snapshot } = d else {
            eager.push((address, end));
            continue;
        };
        // The slots, the first time.
        if entry.slots.is_none() {
            let size = shadow.card_size();
            let made = (s.slot_bytes + 2 * size <= slots_most())
                .then(|| crate::host::host())
                .flatten()
                .and_then(|host| Some([host.uav_buffer(size)?, host.uav_buffer(size)?]));
            match made {
                Some(slots) => {
                    s.slot_bytes += 2 * size;
                    entry.slot_bytes = 2 * size;
                    entry.slots = Some(slots);
                }
                None => {
                    entry.lazy.rest_until(frame + 600);
                    eager.push((address, end));
                    continue;
                }
            }
        }
        // The new pages lose their access, all or none.
        let mut done: Vec<((usize, usize), u32)> = Vec::new();
        let mut refused = false;
        for &(a, b) in &protect {
            match protect_run(start + a, start + b) {
                Some(was) => done.push(((start + a, start + b), was)),
                None => {
                    refused = true;
                    break;
                }
            }
        }
        if refused {
            for &((a, b), was) in &done {
                give_back_run(a, b, was);
            }
            add(stat::REFUSED, 1);
            // Not made lazy again; but a lazy region stays so until touched:
            // this submission joins it as a writer, and what lies outside it is
            // copied back as today.
            entry.unfit = true;
            match entry.lazy.join_writer(flight, || heads_now + 1) {
                None => eager.push((address, end)),
                Some(head) => {
                    let w = entry.writers.entry(flight).or_insert_with(|| WriterInfo { declared: Vec::new(), sent_before });
                    if !w.declared.contains(&(address, end)) {
                        w.declared.push((address, end));
                    }
                    eager.extend(entry.lazy.outside_region(from, to).into_iter().map(|(a, b)| (start + a, start + b)));
                    if let (Some(head), Some(slots)) = (head, &entry.slots) {
                        s.heads = head.number;
                        add(stat::SNAPSHOTS, 1);
                        heads.push(HeadCopy {
                            card: shadow.buffer.clone(),
                            slot: slots[head.slot as usize].clone(),
                            runs: head.region,
                            number: head.number,
                        });
                    }
                }
            }
            continue;
        }
        if !entry.lazy.lazy() {
            add(stat::MADE, 1);
        }
        for &((a, b), _) in &done {
            s.runs.insert(a, (b, id));
        }
        entry.saved.extend(done);
        entry.lazy = next;
        entry.held = Some(shadow.clone());
        let w = entry.writers.entry(flight).or_insert_with(|| WriterInfo { declared: Vec::new(), sent_before });
        // (Each range once a writer: `copy_back_done` counts it once a
        // submission, however often it was declared.)
        if !w.declared.contains(&(address, end)) {
            w.declared.push((address, end));
        }
        add(stat::LEFT, (end - address) as u64);
        eager.extend(parts.into_iter().map(|(a, b)| (start + a, start + b)));
        if let (Some(head), Some(slots)) = (snapshot, &entry.slots) {
            s.heads = head.number;
            add(stat::SNAPSHOTS, 1);
            heads.push(HeadCopy {
                card: shadow.buffer.clone(),
                slot: slots[head.slot as usize].clone(),
                runs: head.region,
                number: head.number,
            });
        }
    }
    note_oldest(&s);
    eager
}

/// Diagnostics: says once a copy, the first time it is declared written, whether
/// it is taken and why not, with its size and what this submission declared:
/// to hold against the copies that fetch the most (the traffic lines).
fn seen(shadow: &Shadow, why: &str, ranges: &[(usize, usize)]) {
    static SEEN: Mutex<Option<std::collections::HashSet<u64>>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let set = seen.get_or_insert_with(Default::default);
    if set.len() > 20_000 || !set.insert(shadow.id()) {
        return;
    }
    let (start, len) = shadow.span();
    let declared: usize = ranges.iter().map(|&(a, b)| b.saturating_sub(a)).sum();
    tracing::info!(
        copy = format_args!("{start:#x}+{len:#x}"),
        declared = format_args!("{declared:#x}"),
        why,
        "lazy copy-back: a copy declared written for the first time"
    );
}

/// Takes the access away from title memory `[a, b)` (whole pages) if it is all
/// committed private read-write memory, write-combined or not: the protection
/// it had, or `None` (nothing changed).
fn protect_run(a: usize, b: usize) -> Option<u32> {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOMBINE, VirtualProtect,
        VirtualQuery,
    };
    // SAFETY: plain data filled in by the query.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a valid out pointer of the right size.
    let n = unsafe { VirtualQuery(a as *const _, &mut info, size_of_val(&info)) };
    if n == 0
        || info.State != MEM_COMMIT
        || info.Type != MEM_PRIVATE
        || !(info.Protect == PAGE_READWRITE || info.Protect == PAGE_READWRITE | PAGE_WRITECOMBINE)
        || (info.BaseAddress as usize).saturating_add(info.RegionSize) < b
    {
        tracing::info!(
            run = format_args!("{a:#x}..{b:#x}"),
            state = format_args!("{:#x}", info.State),
            kind = format_args!("{:#x}", info.Type),
            protect = format_args!("{:#x}", info.Protect),
            region_end = format_args!("{:#x}", (info.BaseAddress as usize).saturating_add(info.RegionSize)),
            "lazy copy-back: a run could not be protected"
        );
        return None;
    }
    // The bits before the protection: who faults in between finds them.
    for page in a / PAGE..b / PAGE {
        PAGES.set(page);
    }
    let mut old = 0;
    // SAFETY: the title's committed private memory, given back by
    // `give_back_run` or forgotten when freed.
    let made = unsafe { VirtualProtect(a as *const _, b - a, PAGE_NOACCESS, &mut old) } != 0;
    if made && old == info.Protect {
        return Some(old);
    }
    if made {
        // Not what was there a moment ago: as it was.
        // SAFETY: as above.
        unsafe { VirtualProtect(a as *const _, b - a, old, &mut old) };
    }
    PAGES.clear_all(a / PAGE, b / PAGE);
    None
}

/// Gives title memory `[a, b)` its protection `was` back (plain read-write if
/// the system refuses the write-combined modifier back), then clears its bits.
fn give_back_run(a: usize, b: usize, was: u32) {
    use windows_sys::Win32::System::Memory::{PAGE_NOACCESS, PAGE_READWRITE, VirtualProtect};
    let mut old = 0;
    // SAFETY: pages we took the access from, still the title's.
    unsafe {
        let back = VirtualProtect(a as *const _, b - a, was, &mut old) != 0
            || VirtualProtect(a as *const _, b - a, PAGE_READWRITE, &mut old) != 0;
        if back && old != PAGE_NOACCESS {
            // Changed by someone else since: theirs stands.
            VirtualProtect(a as *const _, b - a, old, &mut old);
        }
    }
    PAGES.clear_all(a / PAGE, b / PAGE);
}

/// The copy whose protected run holds `at`.
fn copy_at(s: &State, at: usize) -> Option<u64> {
    let (_, &(end, id)) = s.runs.range(..=at).next_back()?;
    (at < end).then_some(id)
}

/// An access faulted at `at`, in a page of a lazy copy (`title`: of the title's
/// code; `safe`: of one of our fault-taking copies). Whether the access can be
/// made again now.
pub(crate) fn fault(at: usize, title: bool, safe: bool, code: usize) -> bool {
    let id = {
        let s = state();
        copy_at(&s, at)
    };
    let Some(id) = id else {
        // Brought back by another thread since the fault: made again.
        return !page_lazy(at);
    };
    if safe {
        // Our fault-taking copy may hold a lock that the bringing back takes:
        // its failing exit, and the region comes back on the service thread.
        add(stat::FAILED_OVER, 1);
        warn_ours(code, at);
        service().push(id);
        return false;
    }
    if !title {
        warn_ours(code, at);
    }
    bring_back(id, if title { Who::Title } else { Who::Ours });
    !page_lazy(at)
}

/// Our own code touched a lazy page where no call of [`need`] came first: the
/// place (once a site), loud in diagnostics.
fn warn_ours(code: usize, at: usize) {
    static SEEN: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    // The calls that led here, as offsets in our image (`layer+…`) where they
    // are ours: the first eight frames of ours past the handler.
    let mut frames = [std::ptr::null_mut::<std::ffi::c_void>(); 48];
    // SAFETY: a buffer of that many pointers.
    let n = unsafe { windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace(0, 48, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let base = image_base();
    let ours: Vec<String> = frames[..n]
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f >= base && f < base + (64 << 20))
        .take(16)
        .map(|f| format!("layer+{:#x}", f - base))
        .collect();
    let key = ours.iter().take(8).fold(code as u64, |h, f| h.rotate_left(5) ^ f.len() as u64 ^ f.as_bytes().iter().fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(u64::from(b))));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.contains(&key) || seen.len() > 64 {
        return;
    }
    seen.push(key);
    let stack = ours.join(" ");
    #[cfg(feature = "diagnostics")]
    tracing::error!(
        code = format_args!("{code:#x}"),
        at = format_args!("{at:#x}"),
        image = format_args!("{base:#x}"),
        stack = %stack,
        "our code touched a page the lazy copy-back left on the card without asking for it first (VICTORY_LAZY_BACK)"
    );
    #[cfg(not(feature = "diagnostics"))]
    tracing::warn!(
        code = format_args!("{code:#x}"),
        at = format_args!("{at:#x}"),
        image = format_args!("{base:#x}"),
        stack = %stack,
        "our code touched a page the lazy copy-back left on the card without asking for it first (VICTORY_LAZY_BACK)"
    );
}

/// Where our image begins.
fn image_base() -> usize {
    unsafe extern "C" {
        static __ImageBase: u8;
    }
    std::ptr::addr_of!(__ImageBase) as usize
}

/// `[at, at + len)` of title memory is about to be touched by `who`: what the
/// lazy copy-back left on the card there comes back first.
pub(crate) fn need(at: usize, len: usize, who: Who) {
    if !on() || len == 0 || !PAGES.any(at / PAGE, (at + len).div_ceil(PAGE)) {
        return;
    }
    let ids: Vec<u64> = {
        let s = state();
        let first = s.runs.range(..=at).next_back().map_or(at, |(&a, _)| a);
        s.runs.range(first..at + len).filter(|&(&a, &(b, _))| a < at + len && b > at).map(|(_, &(_, id))| id).collect()
    };
    for id in ids {
        bring_back(id, who);
    }
}

/// A title buffer was made over title memory `[at, at + len)`: a lazy copy
/// there comes back (its memory is shared now), and copies it overlaps are
/// not made lazy again.
pub(crate) fn aliased(at: usize, len: usize) {
    if !on() || len == 0 {
        return;
    }
    need(at, len, Who::Kernel);
    let end = at.saturating_add(len);
    let mut s = state();
    for entry in s.copies.values_mut() {
        if let Some(copy) = entry.copy.upgrade() {
            let (a, l) = copy.span();
            if (a as usize) < end && ((a + l) as usize) > at {
                entry.unfit = true;
            }
        }
    }
}

/// The title let go of title memory `[at, at + len)`: lazy regions there are
/// forgotten, their pages left alone (they are not the title's any more), and
/// their writers done with.
pub(crate) fn freed(at: usize, len: usize) {
    if !on() {
        return;
    }
    // (Length 0: the whole allocation that starts at `at`.)
    let in_allocation = |a: usize| {
        use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(a as *const _, &mut info, size_of_val(&info)) };
        n != 0 && info.AllocationBase as usize == at
    };
    let end = at.saturating_add(len);
    if len != 0 && !PAGES.any(at / PAGE, end.div_ceil(PAGE)) {
        return;
    }
    let mut done: Vec<(Arc<Shadow>, Vec<(usize, usize)>)> = Vec::new();
    {
        let mut s = state();
        if s.runs.is_empty() {
            return;
        }
        let ids: Vec<u64> = s
            .runs
            .range(at..)
            .take_while(|&(&a, _)| len == 0 || a < end)
            .filter(|&(&a, _)| len != 0 || in_allocation(a))
            .map(|(_, &(_, id))| id)
            .chain(s.runs.range(..at).next_back().filter(|&(_, &(b, _))| b > at).map(|(_, &(_, id))| id))
            .collect();
        for id in ids {
            let s = &mut *s;
            let Some(entry) = s.copies.get_mut(&id) else { continue };
            for ((a, b), _) in entry.saved.drain(..) {
                PAGES.clear_all(a / PAGE, b / PAGE);
                s.runs.remove(&a);
            }
            entry.lazy.forget();
            if let Some(shadow) = entry.held.take() {
                done.push((shadow, std::mem::take(&mut entry.writers).into_values().flat_map(|w| w.declared).collect()));
            }
            entry.writers.clear();
        }
        note_oldest(&s);
    }
    for (shadow, ranges) in done {
        writers_done(&shadow, ranges);
    }
}

/// Each writer's ranges are done with (each writer once, as the relay would
/// have done after its landing).
fn writers_done(shadow: &Shadow, ranges: Vec<(usize, usize)>) {
    for range in ranges {
        shadow.copy_back_done(&[range]);
    }
}

/// Brings copy `id`'s region back for `who` (see the module), on this thread.
fn bring_back(id: u64, who: Who) {
    let began = std::time::Instant::now();
    let mut s = state();
    loop {
        match s.copies.get(&id) {
            None => return,
            Some(e) if !e.lazy.lazy() => return,
            Some(e) if e.busy => s = CHANGED.wait(s).unwrap_or_else(|e| e.into_inner()),
            Some(_) => break,
        }
    }
    let told = crate::host::finished();
    let st: &mut State = &mut s;
    let Some(entry) = st.copies.get_mut(&id) else { return };
    let Some(shadow) = entry.held.clone() else { return };
    let source = match who {
        // In the order of the submissions: the last writer, waited for below.
        Who::Ours => entry.writers.keys().next_back().map(|&flight| Source::Card { flight }),
        _ => {
            entry.lazy.ran(told);
            entry.lazy.source(told)
        }
    };
    let Some(mut source) = source else { return };
    let mut who_fetches = who;
    if let Source::Slot { head, .. } = &source
        && !entry.lazy.slot_holds(head)
    {
        // A later writer's snapshot goes into the same slot (three writers
        // after the one told, all on their way): the last writer's bytes, once
        // the card has run it, as title memory on the console would hold them
        // by then.
        if let Some(&last) = entry.writers.keys().next_back() {
            source = Source::Card { flight: last };
            who_fetches = Who::Ours;
        }
    }
    entry.busy = true;
    let frame = crate::frame::current();
    if let Source::Early { flight } = source {
        // Nothing the title was told of yet: the old bytes, as on the console;
        // the region comes back once the writer is told (or is forgotten for a
        // buffer let go, whose memory may be someone else's next).
        let saved = std::mem::take(&mut entry.saved);
        for &((a, b), was) in &saved {
            give_back_run(a, b, was);
            st.runs.remove(&a);
        }
        add(stat::EARLY, 1);
        if who == Who::Release {
            let ranges: Vec<(usize, usize)> = std::mem::take(&mut entry.writers).into_values().flat_map(|w| w.declared).collect();
            entry.lazy.forget();
            entry.held = None;
            entry.busy = false;
            note_oldest(st);
            drop(s);
            CHANGED.notify_all();
            writers_done(&shadow, ranges);
            return;
        }
        // The runs stay recorded in the entry (for the service), unprotected.
        entry.saved = saved.into_iter().map(|(r, _)| (r, u32::MAX)).collect();
        drop(s);
        service().push_after(id, flight, who);
        return;
    }
    let writer = match &source {
        Source::Card { flight } | Source::Slot { flight, .. } => *flight,
        Source::Early { .. } => unreachable!(),
    };
    let region: Runs = entry.lazy.region().to_vec();
    let slots = entry.slots.clone();
    // What the fetch holds of the sends of CPU sides: those taken before the
    // writer's submission (the card side), or before the later writer's (its
    // head's snapshot is taken ahead of that submission's sends).
    let sent_before = match &source {
        Source::Slot { .. } => entry.writers.range(writer + 1..).next().map_or(0, |(_, w)| w.sent_before),
        _ => entry.writers.get(&writer).map_or(0, |w| w.sent_before),
    };
    let wait_fence = st.fences.get(&writer).copied();
    drop(s);
    let fetched = fetch_region(&shadow, &region, &source, slots.as_ref(), who_fetches, writer, wait_fence);
    finish(id, &shadow, &region, fetched, sent_before, who, frame, began);
}

/// What the region holds on the card for `source`, packed run after run;
/// `None` if it could not be fetched (then title memory keeps its bytes, and
/// the copy keeps what the card wrote: as for memory that is not mapped).
fn fetch_region(
    shadow: &Arc<Shadow>,
    region: &Runs,
    source: &Source,
    slots: Option<&[ID3D12Resource; 2]>,
    who: Who,
    writer: u64,
    wait_fence: Option<u64>,
) -> Option<Vec<u8>> {
    let host = crate::host::host()?;
    let mut from = shadow.buffer.clone();
    match source {
        Source::Card { .. } if who == Who::Ours => {
            // The last writer, on the card: its fence once it is known (the
            // thread that sends may not have put it in the line yet).
            let began = std::time::Instant::now();
            let fence = loop {
                if let Some(f) = wait_fence.or_else(|| state().fences.get(&writer).copied()) {
                    break Some(f);
                }
                if began.elapsed().as_secs() >= 5 {
                    break None;
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            };
            match fence {
                Some(f) => {
                    if !host.wait_for_fence(f, 10_000) {
                        tracing::error!(writer, "lazy copy-back: the card did not run the last writer within 10 s; fetched as it is");
                    }
                }
                None => tracing::error!(writer, "lazy copy-back: no fence for the last writer after 5 s; fetched as it is"),
            }
        }
        Source::Card { .. } => {}
        Source::Slot { head, .. } => {
            // Once the snapshot is on the card; if the queue stands still before
            // it (a wait the title has yet to meet), the later writer's lists
            // have not run either: the card side still holds the bytes.
            if let (Some(fence), Some(slots)) = (heads_fence(), slots) {
                // SAFETY: a fence's completed value.
                let done = |n: u64| unsafe { fence.GetCompletedValue() } >= n;
                let began = std::time::Instant::now();
                while !done(head.number) && began.elapsed().as_millis() < 200 {
                    std::thread::sleep(std::time::Duration::from_micros(100));
                }
                if done(head.number) {
                    from = slots[head.slot as usize].clone();
                }
            }
        }
        Source::Early { .. } => return None,
    }
    fetcher().fetch(host, &from, region)
}

/// The fetched region goes into title memory and the copy's CPU side (as the
/// relay merges), the pages get their access back, the writers are done with.
#[allow(clippy::too_many_arguments)]
fn finish(
    id: u64,
    shadow: &Arc<Shadow>,
    region: &Runs,
    fetched: Option<Vec<u8>>,
    sent_before: u64,
    who: Who,
    frame: u64,
    began: std::time::Instant,
) {
    let saved: Vec<((usize, usize), u32)> = {
        let mut s = state();
        let Some(entry) = s.copies.get_mut(&id) else { return };
        std::mem::take(&mut entry.saved)
    };
    // Accessible first (the merge reads and writes title memory through the
    // title's own addresses), then merged: a title access in between sees the
    // old bytes of what is not merged yet, as a read racing the card would.
    for &((a, b), was) in &saved {
        if was != u32::MAX {
            give_back_run(a, b, was);
        }
    }
    let mut bytes = 0u64;
    if fetched.is_none() && saved.iter().any(|&(_, was)| was != u32::MAX) {
        tracing::error!(
            copy = id,
            "lazy copy-back: a region could not be fetched from the card; title memory keeps its old bytes there"
        );
    }
    if let Some(fetched) = &fetched {
        let mut scratch = Vec::new();
        let mut at = 0;
        for &(a, b) in region {
            let n = b - a;
            if let Some(gpu) = fetched.get(at..at + n) {
                bytes += shadow.card_merge_relay(a, gpu, sent_before, &mut scratch) as u64;
            }
            at += n;
        }
    }
    let ranges: Vec<(usize, usize)> = {
        let mut s = state();
        for &((a, _), _) in &saved {
            s.runs.remove(&a);
        }
        let Some(entry) = s.copies.get_mut(&id) else { return };
        let ranges = std::mem::take(&mut entry.writers).into_values().flat_map(|w| w.declared).collect();
        let was_resting = entry.lazy.resting(frame);
        entry.lazy.returned(frame, who == Who::Title);
        if who == Who::Title && !was_resting {
            add(stat::RESTING, 1);
        }
        entry.held = None;
        entry.busy = false;
        note_oldest(&s);
        ranges
    };
    CHANGED.notify_all();
    writers_done(shadow, ranges);
    let us = began.elapsed().as_micros() as u64;
    add(
        stat::BY
            + match who {
                Who::Title => 0,
                Who::Kernel => 1,
                Who::Ours => 2,
                Who::Release => 3,
            },
        1,
    );
    add(stat::US, us);
    STATS[stat::LONGEST_US].fetch_max(us, Ordering::Relaxed);
    add(stat::BACK_BYTES, bytes);
}

/// A copy queue, list, read-back buffer and fence of the lazy copy-back's own.
struct Fetcher {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    event: windows::Win32::Foundation::HANDLE,
    value: u64,
    back: Option<(ID3D12Resource, u64)>,
}

// SAFETY: D3D12 objects are free-threaded; the event is waited on under the
// lock that holds the fetcher.
unsafe impl Send for Fetcher {}

struct Fetchers(Mutex<Option<Fetcher>>);

fn fetcher() -> &'static Fetchers {
    static F: Fetchers = Fetchers(Mutex::new(None));
    &F
}

impl Fetchers {
    /// The runs of `from` (offsets in it), packed, once the card has copied
    /// them on this module's queue.
    fn fetch(&self, host: &crate::host::Host, from: &ID3D12Resource, runs: &Runs) -> Option<Vec<u8>> {
        let total: u64 = runs.iter().map(|&(a, b)| (b - a) as u64).sum();
        if total == 0 {
            return Some(Vec::new());
        }
        let mut f = self.0.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: plain object creation and recording; what the list names
        // lives until it ran (waited for below).
        unsafe {
            if f.is_none() {
                let device = &host.device;
                let queue: ID3D12CommandQueue =
                    device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COPY, ..Default::default() }).ok()?;
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY).ok()?;
                let list: ID3D12GraphicsCommandList =
                    device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COPY, &allocator, None).ok()?;
                list.Close().ok()?;
                *f = Some(Fetcher {
                    queue,
                    allocator,
                    list,
                    fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?,
                    event: CreateEventW(None, false, false, None).ok()?,
                    value: 0,
                    back: None,
                });
            }
            let f = f.as_mut()?;
            if f.back.as_ref().is_none_or(|&(_, size)| size < total) {
                let size = total.next_power_of_two().max(1 << 20);
                f.back = Some((host.read_back_buffer(size)?, size));
            }
            let (back, _) = f.back.as_ref()?;
            f.allocator.Reset().ok()?;
            f.list.Reset(&f.allocator, None).ok()?;
            let mut at = 0u64;
            for &(a, b) in runs {
                f.list.CopyBufferRegion(back, at, from, a as u64, (b - a) as u64);
                at += (b - a) as u64;
            }
            f.list.Close().ok()?;
            f.queue.ExecuteCommandLists(&[Some(f.list.cast().ok()?)]);
            f.value += 1;
            f.queue.Signal(&f.fence, f.value).ok()?;
            if f.fence.GetCompletedValue() < f.value {
                f.fence.SetEventOnCompletion(f.value, f.event).ok()?;
                WaitForSingleObject(f.event, 10_000);
                if f.fence.GetCompletedValue() < f.value {
                    tracing::error!("lazy copy-back: the card did not copy a region back within 10 s");
                    return None;
                }
            }
            let mut out = vec![0u8; total as usize];
            let mut data = std::ptr::null_mut();
            back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: total as usize }), Some(&mut data)).ok()?;
            std::ptr::copy_nonoverlapping(data.cast::<u8>(), out.as_mut_ptr(), total as usize);
            back.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            Some(out)
        }
    }
}

/// The lazy copy-back's own thread: regions to bring back that the thread
/// that touched them could not wait for.
struct Service {
    jobs: Mutex<std::collections::VecDeque<(u64, Option<(u64, Who)>)>>,
    ready: Condvar,
}

fn service() -> &'static Service {
    static S: OnceLock<&'static Service> = OnceLock::new();
    S.get_or_init(|| {
        let s: &'static Service = Box::leak(Box::new(Service { jobs: Mutex::default(), ready: Condvar::new() }));
        let _ = std::thread::Builder::new().name("victory lazy copy-back".into()).spawn(move || s.run());
        s
    })
}

impl Service {
    /// Brings copy `id` back for our own code that could not wait.
    fn push(&self, id: u64) {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).push_back((id, None));
        self.ready.notify_one();
    }

    /// Brings copy `id` back once submission `flight` has been told (for
    /// `who`, who touched it first).
    fn push_after(&self, id: u64, flight: u64, who: Who) {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).push_back((id, Some((flight, who))));
        self.ready.notify_one();
    }

    fn run(&self) {
        loop {
            let (id, after) = {
                let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(job) = jobs.pop_front() {
                        break job;
                    }
                    jobs = self.ready.wait(jobs).unwrap_or_else(|e| e.into_inner());
                }
            };
            match after {
                None => bring_back(id, Who::Ours),
                Some((flight, who)) => self.after(id, flight, who),
            }
        }
    }

    /// The early case's second half: once `flight` is told, the region (whose
    /// pages the title has had back since) is merged from the card as the
    /// relay would have, and done with.
    fn after(&self, id: u64, flight: u64, who: Who) {
        let began = std::time::Instant::now();
        while crate::host::finished() < flight {
            if began.elapsed().as_secs() >= 30 {
                tracing::error!(flight, "lazy copy-back: a writer was not told within 30 s; its region comes back as it is now");
                break;
            }
            std::thread::sleep(std::time::Duration::from_micros(250));
        }
        let (shadow, region, source, slots, sent_before, wait_fence, writer) = {
            let mut s = state();
            let told = crate::host::finished();
            let st: &mut State = &mut s;
            let Some(entry) = st.copies.get_mut(&id) else { return };
            let Some(shadow) = entry.held.clone() else { return };
            entry.lazy.ran(told);
            let Some(source) = entry.lazy.source(told.max(flight)) else { return };
            let writer = match &source {
                Source::Card { flight } | Source::Slot { flight, .. } | Source::Early { flight } => *flight,
            };
            let sent_before = match &source {
                Source::Slot { .. } => entry.writers.range(writer + 1..).next().map_or(0, |(_, w)| w.sent_before),
                _ => entry.writers.get(&writer).map_or(0, |w| w.sent_before),
            };
            let wait_fence = st.fences.get(&writer).copied();
            let region: Runs = entry.lazy.region().to_vec();
            (shadow, region, source, entry.slots.clone(), sent_before, wait_fence, writer)
        };
        let fetched = match source {
            Source::Early { .. } => {
                // Told already or given up waiting: the last writer, on the card.
                fetch_region(&shadow, &region, &Source::Card { flight: writer }, slots.as_ref(), Who::Ours, writer, wait_fence)
            }
            _ => fetch_region(&shadow, &region, &source, slots.as_ref(), Who::Kernel, writer, wait_fence),
        };
        finish(id, &shadow, &region, fetched, sent_before, who, crate::frame::current(), began);
    }
}

/// The report's line (per frame).
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let v: Vec<u64> = STATS.iter().map(|s| s.swap(0, Ordering::Relaxed)).collect();
    let per = |n: u64| n as f64 / frames;
    let brought = v[stat::BY..stat::BY + 4].iter().sum::<u64>();
    let (copies, lazy) = {
        let s = state();
        (s.copies.len(), s.copies.values().filter(|e| e.lazy.lazy()).count())
    };
    tracing::info!(
        "the lazy copy-back per frame (VICTORY_LAZY_BACK=1): {:.2} MB declared left on the card, {:.1} regions made lazy, \
         {:.1} snapshots on the card; brought back {:.2} (by the title {:.2}, the kernel {:.2}, our code {:.2}, buffers let go {:.2}; \
         {:.2} handed to its thread by our copies, {:.2} early), {:.3} ms each on average, the longest since the last line {:.2} ms, \
         {:.2} MB put into title memory; {:.2} copies resting after the title touched them; {:.2} refused protections; \
         {lazy} copies lazy now of {copies} known",
        per(v[stat::LEFT]) / 1048576.0,
        per(v[stat::MADE]),
        per(v[stat::SNAPSHOTS]),
        per(brought),
        per(v[stat::BY]),
        per(v[stat::BY + 1]),
        per(v[stat::BY + 2]),
        per(v[stat::BY + 3]),
        per(v[stat::FAILED_OVER]),
        per(v[stat::EARLY]),
        if brought == 0 { 0.0 } else { v[stat::US] as f64 / brought as f64 / 1000.0 },
        v[stat::LONGEST_US] as f64 / 1000.0,
        per(v[stat::BACK_BYTES]) / 1048576.0,
        per(v[stat::RESTING]),
        per(v[stat::REFUSED]),
    );
}
