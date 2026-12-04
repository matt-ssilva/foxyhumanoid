//! The new copy cache (h17; `docs/h17-cpu.md`, piece 1): `VICTORY_CACHE2=1..4`.
//!
//! One table for all title memory, a state for each 64 KiB block
//! ([`table`]), in place of each copy asking about itself. Level 1, the
//! census, only counts: who wrote each block in a window (the title, what
//! shaders wrote landing in it, data streamed in), what refreshes read of it,
//! and the allocation that holds it (where in the title it was made, with
//! what it asked for). It changes nothing that is copied, nor when: a line
//! of the report says how many MB a frame each class of block had, and which
//! allocations most. Levels 2 to 4 act on the same table (`docs/h17-cpu.md`).
//!
//! The notes come from where things already happen: the write watch's and
//! the guards' finds (`crate::watch`, the journal), landings and our writes
//! for the title's buffer copies (`watch::landing`, `watch::wrote`), the
//! kernel's and DirectStorage's writes (`kernel_will_write`,
//! `title_memory_written`, `kernel_writing`), refreshes (`crate::shadow`),
//! and the title's allocations (`victory-hle`'s `XMemVirtualAlloc`).

// The lazy copy-back's state (`VICTORY_LAZY_BACK`, §1g); wired in by the next step.
#[allow(dead_code)]
pub(crate) mod lazy;
mod table;

use std::sync::RwLock;

pub(crate) use table::{Class, next_rest};

static TABLE: table::Table<{ table::PIECES }> = table::Table::new();
static ALLOCS: RwLock<table::Allocs> = RwLock::new(table::Allocs::new());

/// `VICTORY_CACHE2`: 0 (unset, the default) off; 1 the census; 2 to 4 the
/// levels that act (`docs/h17-cpu.md`). Anything else is 0.
pub(crate) fn level() -> u8 {
    static LEVEL: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| parse_level(std::env::var("VICTORY_CACHE2").ok().as_deref()))
}

fn parse_level(value: Option<&str>) -> u8 {
    value
        .and_then(|v| v.trim().parse::<u8>().ok())
        .filter(|&n| n <= 4)
        .unwrap_or(0)
}

/// Whether the census counts (any level).
pub fn census_on() -> bool {
    level() >= 1
}

fn frame() -> u64 {
    crate::frame::current()
}

/// The journal noted block `block` (64 KiB, by number) written: the parts in
/// `parts` (a bit for each 4 KiB; all sixteen if not known).
pub(crate) fn written(block: usize, parts: u16) {
    if census_on() {
        TABLE.note_written(block, parts, frame());
    }
}

/// What shaders wrote, or our copy for a buffer copy of the title's, went
/// into title memory `[at, at + len)`.
pub(crate) fn landed(at: usize, len: usize) {
    if census_on() && len != 0 {
        TABLE.note_landed(at, len, frame());
    }
}

/// The kernel or DirectStorage wrote title memory `[at, at + len)`.
pub(crate) fn streamed(at: usize, len: usize) {
    if census_on() && len != 0 {
        TABLE.note_stream(at, len);
    }
}

/// A refresh read title memory `[at, at + len)` into a copy.
pub(crate) fn taken(at: usize, len: usize) {
    if census_on() && len != 0 {
        TABLE.note_taken(at, len);
    }
}

/// The title's own code read title memory at `at` after shaders wrote it
/// (where reads are sampled).
#[allow(dead_code)]
pub(crate) fn read(at: usize) {
    if !census_on() {
        return;
    }
    TABLE.note_read(at / table::BLOCK);
    if level() >= 3
        && ALLOCS
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .mark_read(at)
    {
        let allocs = ALLOCS.read().unwrap_or_else(|e| e.into_inner());
        if let Some(a) = allocs.find(at) {
            tracing::warn!(
                at = format_args!("{at:#x}"),
                alloc = format_args!("{:#x}", a.at),
                site = a
                    .site
                    .map_or_else(|| "?".to_string(), |s| format!("title+{s:#x}")),
                "new copy cache level 3: the title read what shaders wrote in this allocation: \
                 what they write there goes back again"
            );
        }
    }
}

/// Level 3 (`VICTORY_CACHE2=3` or more): whether what shaders write into the
/// copy of `[start, start + len)` (write-combined memory, the caller has
/// checked) may stay on the card, not fetched back into title memory: the
/// allocation that holds it is known, is no reservation of views (whose
/// reads the watch cannot sample: `VICTORY_CACHE2_LAZY_VIEWS=1` takes them
/// too) and the title was never seen reading what shaders wrote in it. The
/// watch samples it meanwhile (`crate::watch::watch_lazy`).
pub(crate) fn lazy_back(start: usize, len: usize) -> bool {
    static VIEWS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if level() < 3 || len == 0 {
        return false;
    }
    let views = *VIEWS
        .get_or_init(|| std::env::var_os("VICTORY_CACHE2_LAZY_VIEWS").is_some_and(|v| v == "1"));
    let allocs = ALLOCS.read().unwrap_or_else(|e| e.into_inner());
    allocs.find(start).is_some_and(|a| {
        !a.read
            && (views || !a.placeholder)
            && start.saturating_add(len) <= a.at.saturating_add(a.len)
    })
}

/// Block `at` was made unreadable to sample the title's reads.
pub(crate) fn sampled(at: usize) {
    if census_on() {
        TABLE.note_sampled(at / table::BLOCK);
    }
}

/// The title allocated `[at, at + len)` (`victory-hle`'s `XMemVirtualAlloc`):
/// what it asked for (`protect`, `kind`, whether a reservation that physical
/// pages are mapped into later) and from where in its main image (`site`, an
/// offset). Inside an allocation already known (a commit) nothing is added.
pub fn title_allocated(
    at: usize,
    len: usize,
    protect: u32,
    kind: u32,
    placeholder: bool,
    site: Option<usize>,
) {
    if !census_on() {
        return;
    }
    let alloc = table::Alloc {
        at,
        len,
        protect,
        kind,
        placeholder,
        site,
        read: false,
    };
    ALLOCS
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(alloc);
}

/// The title let go of `[at, at + len)` (`len` 0: the allocation at `at`).
pub(crate) fn title_freed(at: usize, len: usize) {
    if census_on() {
        ALLOCS
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(at, len);
    }
}

/// How many of the top allocations the report names.
const TOP: usize = 6;

/// The census of the frames since the last line: MB a frame by class, and
/// the allocations that held the most of what levels 2 and 3 would change
/// (what landed in blocks the title never touched; what refreshes read in
/// blocks the title writes).
pub(crate) fn line(frames: f64) {
    if !census_on() || frames < 1.0 {
        return;
    }
    let allocs = ALLOCS.read().unwrap_or_else(|e| e.into_inner());
    let census = TABLE.scan(frames as u64, &allocs);
    let mb = |bytes: u64| bytes as f64 / 1e6 / frames;
    let classes: Vec<String> = Class::ALL
        .iter()
        .map(|&class| {
            let s = census.by_class[class as usize];
            format!(
                "{}: {} blocks, title {:.1} MB, landed {:.1}, streamed {:.1}, refreshes read {:.1}, title reads {}",
                class.name(),
                s.blocks,
                mb(s.cpu),
                mb(s.gpu),
                mb(s.stream),
                mb(s.taken),
                s.reads
            )
        })
        .collect();
    tracing::info!(
        "new copy cache (VICTORY_CACHE2={}), census per frame over {frames:.0} frames ({} allocations known): {}",
        level(),
        allocs.len(),
        classes.join("; ")
    );
    let name = |owner: usize| match allocs.get(owner) {
        Some(a) => format!(
            "{:#x} ({:.0} MB, protect {:#x}, kind {:#x}{}, site {})",
            a.at,
            a.len as f64 / 1e6,
            a.protect,
            a.kind,
            if a.placeholder { ", reservation" } else { "" },
            a.site
                .map_or_else(|| "?".to_string(), |s| format!("title+{s:#x}"))
        ),
        None => "no allocation known".to_string(),
    };
    let top = |pick: &dyn Fn(Class, &table::Sums) -> u64| {
        let mut all: Vec<(usize, u64, u64)> = Vec::new();
        for (&(owner, class), sums) in &census.by_owner {
            let n = pick(class, sums);
            if n == 0 {
                continue;
            }
            match all.iter_mut().find(|e| e.0 == owner) {
                Some(e) => {
                    e.1 += n;
                    e.2 += sums.blocks;
                }
                None => all.push((owner, n, sums.blocks)),
            }
        }
        all.sort_unstable_by_key(|e| std::cmp::Reverse(e.1));
        all.truncate(TOP);
        all.iter()
            .map(|&(owner, n, blocks)| {
                format!("{} {:.1} MB in {blocks} blocks", name(owner), mb(n))
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    if crate::watch::read_samples() != 0 {
        // Of the blocks sampled in the window, by allocation: how many the
        // title read (a block can be sampled more than once).
        let mut by: Vec<(usize, u64, u64)> = Vec::new();
        for (&(owner, _), sums) in &census.by_owner {
            if sums.sampled == 0 && sums.reads == 0 {
                continue;
            }
            let read = u64::from(sums.reads > 0) * sums.blocks;
            match by.iter_mut().find(|e| e.0 == owner) {
                Some(e) => {
                    e.1 += sums.sampled;
                    e.2 += read;
                }
                None => by.push((owner, sums.sampled, read)),
            }
        }
        by.sort_unstable_by_key(|e| std::cmp::Reverse(e.1));
        by.truncate(TOP + 2);
        let text: Vec<String> = by
            .iter()
            .map(|&(owner, sampled, read)| {
                format!("{} sampled {sampled}, read {read}", name(owner))
            })
            .collect();
        tracing::info!(
            "new copy cache census of reads, by allocation (blocks sampled, of them read by the title): {}",
            text.join("; ")
        );
    }
    let gpu_only = top(&|class, s| if class == Class::GpuOnly { s.gpu } else { 0 });
    let read_written = top(&|class, s| {
        if matches!(class, Class::Upload | Class::Sometimes | Class::Mixed) {
            s.taken
        } else {
            0
        }
    });
    if crate::watch::read_samples() != 0 {
        use std::sync::atomic::Ordering::Relaxed;
        let [title, ours, writes, made, timed, ours_only, again] =
            [0, 1, 2, 3, 4, 5, 6].map(|i| crate::watch::READ_SAMPLE[i].load(Relaxed));
        tracing::info!(
            "new copy cache census of reads (VICTORY_CACHE2_READS=1 in {}), since the start: {made} blocks shaders \
             wrote made unreadable for a moment, {title} read by the title before they were given back, {ours} touches \
             of ours (the block made unreadable again after each), {writes} written, {timed} given back untouched, \
             {ours_only} given back touched by us alone, {again} accesses made again after another thread \
             gave the block back",
            crate::watch::read_samples()
        );
    }
    tracing::info!(
        "new copy cache census, landed in blocks the title never touched, most by allocation: {gpu_only}"
    );
    tracing::info!(
        "new copy cache census, read by refreshes in blocks the title writes, most by allocation: {read_written}"
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn levels() {
        use super::parse_level;
        assert_eq!(parse_level(None), 0);
        assert_eq!(parse_level(Some("1")), 1);
        assert_eq!(parse_level(Some(" 4 ")), 4);
        assert_eq!(parse_level(Some("5")), 0);
        assert_eq!(parse_level(Some("on")), 0);
    }
}
