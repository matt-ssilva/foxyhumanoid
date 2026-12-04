//! The new copy cache's table (`VICTORY_CACHE2`; `docs/h17-cpu.md`, piece 1):
//! a state for each 64 KiB block of title memory, and what level 1 (the
//! census) counts with it. Plain Rust, nothing of Windows and nothing else of
//! the crate, so that its tests run anywhere (`scripts/cache2-table-test.sh`).
//!
//! A block's state is atomics only: the threads that find the title's writes
//! (write watch, guards), land what shaders wrote, stream data in and refresh
//! copies note into it at once, and no lock is taken. What one window holds
//! is taken out by [`Table::scan`], which leaves the blocks empty for the
//! next. A note that races the scan lands in one window or the other: a
//! census needs no more.

use std::collections::BTreeMap;
use std::sync::atomic::{
    AtomicPtr, AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed},
};

/// The unit of the table: the console's page (as `crate::watch::PAGE`).
pub(crate) const BLOCK: usize = 64 << 10;
/// The kernel's page: a part of a block, a bit in a mask of parts.
pub(crate) const PART: usize = 4096;
/// Every part of a block.
pub(crate) const WHOLE: u16 = u16::MAX;
/// Blocks to a piece of the table: 256 MiB of addresses.
const PIECE_BLOCKS: usize = 1 << 12;
/// Pieces for the 128 TiB a process has.
pub(crate) const PIECES: usize = 1 << (47 - 16 - 12);

/// What one block held in the window that [`Table::scan`] last ended.
#[derive(Default)]
pub(crate) struct Block {
    /// Something was noted since the last scan (a quick skip for the others).
    touched: AtomicU32,
    /// The frame (plus one; 0 is none) of the title's last write found, and
    /// the frames of the window with one.
    cpu_frame: AtomicU32,
    cpu_frames: AtomicU32,
    /// The same of what shaders wrote landing in it.
    gpu_frame: AtomicU32,
    gpu_frames: AtomicU32,
    /// Parts landed since the title's writes were last found: a write found
    /// there next may be our landing and not the title's.
    landed: AtomicU32,
    /// Bytes of the window: of parts the title wrote, landed, streamed in
    /// (the kernel's reads into title memory, DirectStorage), read from title
    /// memory by refreshes of copies.
    cpu_bytes: AtomicU64,
    gpu_bytes: AtomicU64,
    stream_bytes: AtomicU64,
    taken: AtomicU64,
    /// Reads of the title's own code after shaders wrote it (sampled).
    reads: AtomicU32,
    /// Times it was made unreadable to sample those reads.
    sampled: AtomicU32,
}

/// What a block was in a window. The order is the report's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Class {
    /// Shaders wrote it and the title neither wrote it nor (where sampled)
    /// read it: what need not go back to title memory.
    GpuOnly,
    /// Shaders wrote it and the title read it after: what must go back.
    GpuRead,
    /// Shaders and the title both wrote it.
    Mixed,
    /// The title wrote it in at least half of the window's frames: what is
    /// sent up again and again, the write watch's own work.
    Upload,
    /// The title wrote it in fewer: written now and then, at rest between.
    Sometimes,
    /// Only the kernel or DirectStorage wrote it (data streamed in).
    Streamed,
    /// Refreshes read it with no write found (copies of memory that is not
    /// watched are taken whole).
    Quiet,
}

impl Class {
    pub(crate) const ALL: [Class; 7] = [
        Class::GpuOnly,
        Class::GpuRead,
        Class::Mixed,
        Class::Upload,
        Class::Sometimes,
        Class::Streamed,
        Class::Quiet,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Class::GpuOnly => "GPU only",
            Class::GpuRead => "GPU, then read by the title",
            Class::Mixed => "GPU and title",
            Class::Upload => "title, most frames",
            Class::Sometimes => "title, now and then",
            Class::Streamed => "streamed in",
            Class::Quiet => "copied, no write found",
        }
    }
}

/// Totals of a class (or of one allocation in it) over a window.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Sums {
    pub(crate) blocks: u64,
    pub(crate) cpu: u64,
    pub(crate) gpu: u64,
    pub(crate) stream: u64,
    pub(crate) taken: u64,
    pub(crate) reads: u64,
    pub(crate) sampled: u64,
}

impl Sums {
    fn add(&mut self, other: &Sums) {
        self.blocks += other.blocks;
        self.cpu += other.cpu;
        self.gpu += other.gpu;
        self.stream += other.stream;
        self.taken += other.taken;
        self.reads += other.reads;
        self.sampled += other.sampled;
    }
}

/// A window's census: by class, and by allocation and class.
#[derive(Default, Debug)]
pub(crate) struct Census {
    pub(crate) by_class: [Sums; Class::ALL.len()],
    /// Allocation (its start; [`Allocs`]) and class. Blocks no known
    /// allocation holds are under start 0.
    pub(crate) by_owner: BTreeMap<(usize, Class), Sums>,
}

/// The parts of a block that `[from, to)` (offsets in it, `from < to`)
/// touches.
fn parts(from: usize, to: usize) -> u16 {
    let (first, last) = (from / PART, (to - 1) / PART);
    let bits = if last - first + 1 >= 16 {
        WHOLE
    } else {
        ((1u32 << (last - first + 1)) - 1) as u16
    };
    bits << first
}

/// The frame as a block keeps it: never 0.
fn stamp(frame: u64) -> u32 {
    (frame as u32).wrapping_add(1).max(1)
}

/// The table: a piece of [`PIECE_BLOCKS`] blocks is made the first time one
/// of its blocks is noted, and never freed.
pub(crate) struct Table<const N: usize>([AtomicPtr<Block>; N]);

impl<const N: usize> Table<N> {
    pub(crate) const fn new() -> Self {
        Table([const { AtomicPtr::new(std::ptr::null_mut()) }; N])
    }

    /// Block `block`'s state, its piece made if `make` (none outside the
    /// table).
    fn block(&self, block: usize, make: bool) -> Option<&Block> {
        let place = self.0.get(block / PIECE_BLOCKS)?;
        let mut piece = place.load(Acquire);
        if piece.is_null() {
            if !make {
                return None;
            }
            let made: Box<[Block]> = (0..PIECE_BLOCKS).map(|_| Block::default()).collect();
            let made = Box::into_raw(made).cast::<Block>();
            piece = match place.compare_exchange(std::ptr::null_mut(), made, AcqRel, Acquire) {
                Ok(_) => made,
                Err(theirs) => {
                    // SAFETY: made just now as a boxed slice of this length,
                    // and another thread's piece is there.
                    drop(unsafe {
                        Box::from_raw(std::ptr::slice_from_raw_parts_mut(made, PIECE_BLOCKS))
                    });
                    theirs
                }
            };
        }
        // SAFETY: a piece of PIECE_BLOCKS blocks, never freed.
        Some(unsafe { &*piece.add(block % PIECE_BLOCKS) })
    }

    /// For each block `[at, at + len)` touches: the block and the offsets in
    /// it.
    fn each(&self, at: usize, len: usize, mut f: impl FnMut(&Block, usize, usize)) {
        let end = at.saturating_add(len);
        let mut from = at;
        while from < end {
            let block = from / BLOCK;
            let to = ((block + 1) * BLOCK).min(end);
            if let Some(state) = self.block(block, true) {
                f(state, from - block * BLOCK, to - block * BLOCK);
            }
            from = to;
        }
    }

    /// The write watch or the guards found block `block` written: the parts
    /// in `parts` ([`WHOLE`] where the parts are not known). Parts landed
    /// since the last such find are taken for our own landing, not the
    /// title's write.
    pub(crate) fn note_written(&self, block: usize, parts: u16, frame: u64) {
        let Some(state) = self.block(block, true) else {
            return;
        };
        let landed = state.landed.swap(0, Relaxed) as u16;
        let title = parts & !landed;
        if title == 0 {
            return;
        }
        let now = stamp(frame);
        if state.cpu_frame.swap(now, Relaxed) != now {
            state.cpu_frames.fetch_add(1, Relaxed);
        }
        state
            .cpu_bytes
            .fetch_add(u64::from(title.count_ones()) * PART as u64, Relaxed);
        state.touched.store(1, Relaxed);
    }

    /// What shaders wrote went into title memory `[at, at + len)`.
    pub(crate) fn note_landed(&self, at: usize, len: usize, frame: u64) {
        let now = stamp(frame);
        self.each(at, len, |state, from, to| {
            state.landed.fetch_or(u32::from(parts(from, to)), Relaxed);
            if state.gpu_frame.swap(now, Relaxed) != now {
                state.gpu_frames.fetch_add(1, Relaxed);
            }
            state.gpu_bytes.fetch_add((to - from) as u64, Relaxed);
            state.touched.store(1, Relaxed);
        });
    }

    /// The kernel or DirectStorage wrote title memory `[at, at + len)`.
    pub(crate) fn note_stream(&self, at: usize, len: usize) {
        self.each(at, len, |state, from, to| {
            state.stream_bytes.fetch_add((to - from) as u64, Relaxed);
            state.touched.store(1, Relaxed);
        });
    }

    /// A refresh read title memory `[at, at + len)` into a copy.
    pub(crate) fn note_taken(&self, at: usize, len: usize) {
        self.each(at, len, |state, from, to| {
            state.taken.fetch_add((to - from) as u64, Relaxed);
            state.touched.store(1, Relaxed);
        });
    }

    /// The title's own code read block `block` after shaders wrote it.
    pub(crate) fn note_read(&self, block: usize) {
        if let Some(state) = self.block(block, true) {
            state.reads.fetch_add(1, Relaxed);
            state.touched.store(1, Relaxed);
        }
    }

    /// Block `block` was made unreadable to sample the title's reads.
    pub(crate) fn note_sampled(&self, block: usize) {
        if let Some(state) = self.block(block, true) {
            state.sampled.fetch_add(1, Relaxed);
            state.touched.store(1, Relaxed);
        }
    }

    /// Ends the window of `frames` frames: what each block touched in it
    /// held, by class and owner, the blocks emptied for the next.
    pub(crate) fn scan(&self, frames: u64, allocs: &Allocs) -> Census {
        let frames = frames.max(1);
        let mut census = Census::default();
        for (p, place) in self.0.iter().enumerate() {
            let piece = place.load(Acquire);
            if piece.is_null() {
                continue;
            }
            for i in 0..PIECE_BLOCKS {
                // SAFETY: a piece of PIECE_BLOCKS blocks, never freed.
                let state = unsafe { &*piece.add(i) };
                if state.touched.swap(0, Relaxed) == 0 {
                    continue;
                }
                let cpu_frames = u64::from(state.cpu_frames.swap(0, Relaxed));
                let gpu_frames = u64::from(state.gpu_frames.swap(0, Relaxed));
                let sums = Sums {
                    blocks: 1,
                    cpu: state.cpu_bytes.swap(0, Relaxed),
                    gpu: state.gpu_bytes.swap(0, Relaxed),
                    stream: state.stream_bytes.swap(0, Relaxed),
                    taken: state.taken.swap(0, Relaxed),
                    reads: u64::from(state.reads.swap(0, Relaxed)),
                    sampled: u64::from(state.sampled.swap(0, Relaxed)),
                };
                let class = classify(cpu_frames, gpu_frames, &sums, frames);
                census.by_class[class as usize].add(&sums);
                let at = (p * PIECE_BLOCKS + i) * BLOCK;
                let owner = allocs.find(at).map_or(0, |a| a.at);
                census
                    .by_owner
                    .entry((owner, class))
                    .or_default()
                    .add(&sums);
            }
        }
        census
    }
}

/// A block's class in a window of `frames` frames.
fn classify(cpu_frames: u64, gpu_frames: u64, sums: &Sums, frames: u64) -> Class {
    if gpu_frames > 0 {
        if sums.reads > 0 {
            Class::GpuRead
        } else if cpu_frames > 0 {
            Class::Mixed
        } else {
            Class::GpuOnly
        }
    } else if cpu_frames > 0 {
        if cpu_frames * 2 >= frames {
            Class::Upload
        } else {
            Class::Sometimes
        }
    } else if sums.stream > 0 {
        Class::Streamed
    } else {
        Class::Quiet
    }
}

/// Level 2 (`VICTORY_GUARD_FRAMES`): a view block a write fault opened in
/// frame `frame`, made read-only last in frame `guarded` (0: never noted),
/// opened before in frame `opened` (0: never), resting `rest` frames from
/// then. Opened in the frame of its guard or the next, its rest doubles (from
/// 2, up to `most`); clean for more than twice its rest (plus 2) since it was
/// last opened, it rests no more; else it keeps its rest. The new rest, and
/// whether this was such a quick reopening.
pub(crate) fn next_rest(
    guarded: u64,
    opened: u64,
    rest: u32,
    frame: u64,
    most: u32,
) -> (u32, bool) {
    let soon = guarded != 0 && frame <= guarded + 1;
    let cooled = opened != 0 && frame > opened + 2 * u64::from(rest.max(1)) + 2;
    if soon {
        ((rest.max(1) * 2).min(most), true)
    } else if cooled {
        (0, false)
    } else {
        (rest, false)
    }
}

/// An allocation of title memory as the title asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Alloc {
    pub(crate) at: usize,
    pub(crate) len: usize,
    /// The protection asked for (with the console's bits: 0x400 is
    /// write-combined).
    pub(crate) protect: u32,
    /// The kind asked for (with the page-size bits).
    pub(crate) kind: u32,
    /// A reservation of 64 KiB pages that physical pages are mapped into
    /// later.
    pub(crate) placeholder: bool,
    /// Where in the title's main image the call was made from (an offset;
    /// the same in every run), if found.
    pub(crate) site: Option<usize>,
    /// The title was seen reading what shaders wrote in it (level 3: what
    /// shaders write there goes back again).
    pub(crate) read: bool,
}

/// The title's allocations by start; inside one already known, a call (a
/// commit, say) adds nothing: the outer one owns the memory.
#[derive(Default, Debug)]
pub(crate) struct Allocs(BTreeMap<usize, Alloc>);

impl Allocs {
    pub(crate) const fn new() -> Self {
        Allocs(BTreeMap::new())
    }

    pub(crate) fn insert(&mut self, alloc: Alloc) {
        if alloc.len == 0 || self.find(alloc.at).is_some() {
            return;
        }
        self.0.insert(alloc.at, alloc);
    }

    /// The title let go of `[at, at + len)` (`len` 0: of the allocation at
    /// `at`): the allocations that begin in it are forgotten.
    pub(crate) fn remove(&mut self, at: usize, len: usize) {
        if len == 0 {
            self.0.remove(&at);
            return;
        }
        let gone: Vec<usize> = self
            .0
            .range(at..at.saturating_add(len))
            .map(|(&k, _)| k)
            .collect();
        for k in gone {
            self.0.remove(&k);
        }
    }

    /// The allocation that holds `at`.
    pub(crate) fn find(&self, at: usize) -> Option<&Alloc> {
        self.0
            .range(..=at)
            .next_back()
            .map(|(_, a)| a)
            .filter(|a| at < a.at.saturating_add(a.len))
    }

    /// Notes that the title read what shaders wrote at `at`; whether that is
    /// news for its allocation.
    pub(crate) fn mark_read(&mut self, at: usize) -> bool {
        let Some((_, alloc)) = self.0.range_mut(..=at).next_back() else {
            return false;
        };
        if at >= alloc.at.saturating_add(alloc.len) || alloc.read {
            return false;
        }
        alloc.read = true;
        true
    }

    pub(crate) fn get(&self, at: usize) -> Option<&Alloc> {
        self.0.get(&at)
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Box<Table<16>> {
        Box::new(Table::new())
    }

    fn class_of(census: &Census, class: Class) -> Sums {
        census.by_class[class as usize]
    }

    #[test]
    fn rests_double_on_quick_reopening_and_cool_down() {
        // First fault: nothing known of a guard yet.
        assert_eq!(next_rest(0, 0, 0, 10, 32), (0, false));
        // Guarded in frame 10, opened again in 11: rests 2, then 4, 8, ...
        assert_eq!(next_rest(10, 10, 0, 11, 32), (2, true));
        assert_eq!(next_rest(13, 11, 2, 13, 32), (4, true));
        assert_eq!(next_rest(17, 13, 4, 18, 32), (8, true));
        assert_eq!(next_rest(40, 30, 16, 41, 32), (32, true));
        assert_eq!(next_rest(80, 70, 32, 80, 32), (32, true));
        // Opened two frames after its guard, not long after its last
        // opening: keeps its rest.
        assert_eq!(next_rest(20, 18, 8, 22, 32), (8, false));
        // Clean for more than twice its rest: rests no more.
        assert_eq!(next_rest(20, 18, 8, 18 + 2 * 8 + 3, 32), (0, false));
        assert_eq!(next_rest(20, 18, 8, 18 + 2 * 8 + 2, 32), (8, false));
    }

    #[test]
    fn parts_of_offsets() {
        assert_eq!(parts(0, 1), 1);
        assert_eq!(parts(0, PART), 1);
        assert_eq!(parts(0, PART + 1), 0b11);
        assert_eq!(parts(PART * 15, BLOCK), 1 << 15);
        assert_eq!(parts(0, BLOCK), WHOLE);
        assert_eq!(parts(100, PART * 3 - 1), 0b111);
    }

    #[test]
    fn our_landing_is_not_the_titles_write() {
        let t = table();
        // Shaders' bytes land in the first two parts; the watch then finds
        // those two parts written: nothing of the title's.
        t.note_landed(BLOCK, 2 * PART, 5);
        t.note_written(1, 0b11, 5);
        let c = t.scan(1, &Allocs::new());
        assert_eq!(class_of(&c, Class::GpuOnly).blocks, 1);
        assert_eq!(class_of(&c, Class::GpuOnly).cpu, 0);
        assert_eq!(class_of(&c, Class::GpuOnly).gpu, 2 * PART as u64);
    }

    #[test]
    fn a_write_beyond_the_landing_is_the_titles() {
        let t = table();
        t.note_landed(BLOCK, 2 * PART, 5);
        // Whole block found written (a guarded view): 14 parts are the title's.
        t.note_written(1, WHOLE, 5);
        let c = t.scan(1, &Allocs::new());
        let mixed = class_of(&c, Class::Mixed);
        assert_eq!(mixed.blocks, 1);
        assert_eq!(mixed.cpu, 14 * PART as u64);
        // The landing is taken by that find: the next write is the title's.
        t.note_written(1, 0b1, 6);
        let c = t.scan(1, &Allocs::new());
        assert_eq!(class_of(&c, Class::Upload).cpu, PART as u64);
    }

    #[test]
    fn frames_with_writes_are_counted_once_each() {
        let t = table();
        for frame in [1, 1, 1, 2, 3] {
            t.note_written(3, 1, frame);
        }
        // 3 frames of 4 written: most frames.
        let c = t.scan(4, &Allocs::new());
        assert_eq!(class_of(&c, Class::Upload).blocks, 1);
        assert_eq!(class_of(&c, Class::Upload).cpu, 5 * PART as u64);
        // 1 of 8: now and then.
        t.note_written(3, 1, 9);
        let c = t.scan(8, &Allocs::new());
        assert_eq!(class_of(&c, Class::Sometimes).blocks, 1);
    }

    #[test]
    fn the_scan_empties_the_window() {
        let t = table();
        t.note_taken(5 * BLOCK, 100);
        let c = t.scan(1, &Allocs::new());
        assert_eq!(class_of(&c, Class::Quiet).taken, 100);
        let c = t.scan(1, &Allocs::new());
        assert!(c.by_class.iter().all(|s| *s == Sums::default()));
    }

    #[test]
    fn a_range_is_split_at_blocks() {
        let t = table();
        t.note_stream(BLOCK - 10, 20 + BLOCK);
        let c = t.scan(1, &Allocs::new());
        let s = class_of(&c, Class::Streamed);
        assert_eq!(s.blocks, 3);
        assert_eq!(s.stream, 20 + BLOCK as u64);
    }

    #[test]
    fn a_read_after_the_gpu_makes_it_go_back() {
        let t = table();
        t.note_landed(2 * BLOCK, 64, 1);
        t.note_sampled(2);
        t.note_read(2);
        let c = t.scan(1, &Allocs::new());
        assert_eq!(class_of(&c, Class::GpuRead).reads, 1);
        assert_eq!(class_of(&c, Class::GpuRead).sampled, 1);
    }

    #[test]
    fn blocks_go_to_their_allocation() {
        let t = table();
        let mut allocs = Allocs::new();
        let a = Alloc {
            at: BLOCK,
            len: 4 * BLOCK,
            protect: 0x404,
            kind: 0x2000,
            placeholder: false,
            site: Some(0x1234),
            read: false,
        };
        allocs.insert(a);
        // A commit inside it adds nothing.
        allocs.insert(Alloc {
            at: 2 * BLOCK,
            len: BLOCK,
            ..a
        });
        assert_eq!(allocs.len(), 1);
        t.note_landed(3 * BLOCK, 10, 1);
        t.note_landed(9 * BLOCK, 10, 1);
        let c = t.scan(1, &allocs);
        assert_eq!(
            c.by_owner.get(&(BLOCK, Class::GpuOnly)).map(|s| s.blocks),
            Some(1)
        );
        assert_eq!(
            c.by_owner.get(&(0, Class::GpuOnly)).map(|s| s.blocks),
            Some(1)
        );
        assert!(allocs.mark_read(2 * BLOCK + 5));
        assert!(!allocs.mark_read(2 * BLOCK + 9));
        assert!(allocs.find(BLOCK).is_some_and(|a| a.read));
        assert!(!allocs.mark_read(9 * BLOCK));
        allocs.remove(BLOCK, 0);
        assert!(allocs.find(3 * BLOCK).is_none());
    }

    #[test]
    fn outside_the_table_nothing_is_noted() {
        let t = table();
        t.note_written(16 * PIECE_BLOCKS, 1, 1);
        t.note_taken(16 * PIECE_BLOCKS * BLOCK, 10);
        let c = t.scan(1, &Allocs::new());
        assert!(c.by_class.iter().all(|s| *s == Sums::default()));
    }

    #[test]
    fn notes_from_many_threads_all_count() {
        let t: &'static Table<16> = Box::leak(table());
        let threads: Vec<_> = (0..8)
            .map(|k| {
                std::thread::spawn(move || {
                    for n in 0..1000 {
                        t.note_taken((k * 7 + n % 5) * BLOCK, 1);
                    }
                })
            })
            .collect();
        threads.into_iter().for_each(|h| h.join().unwrap());
        let c = t.scan(1, &Allocs::new());
        assert_eq!(class_of(&c, Class::Quiet).taken, 8000);
    }
}
