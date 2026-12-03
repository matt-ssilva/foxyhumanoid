//! Census of what the draws' descriptor tables hold (`VICTORY_VIEW_CENSUS=1`;
//! off by default): the numbers the design of a persistent view cache needs
//! (proposal 3 of `docs/proposta-3-indirecao.md`).
//!
//! - Of the slots of fresh tables (made afresh for a draw): how many a frame,
//!   and how many different descriptors (by their record words) in each
//!   frame-rate window and in each minute, i.e. how many views a cache would
//!   have to hold and how often a slot would find its view there.
//! - Where the tables lie in the title's heap, by 64 Ki slots, fresh and
//!   direct: how many lie past what the host heap mirrors (606,783 slots on
//!   a host capped at 1,000,000 views).

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const SHARDS: usize = 16;
/// 64 Ki slots a bucket; 32 buckets reach 2 Mi slots.
const BUCKETS: usize = 32;

/// Kinds of record ([`crate::descriptor::record_class`]).
const CLASSES: usize = 4;
const NAMES: [&str; CLASSES] = ["other (samplers, console records, empty)", "views", "constant buffers", "placed views"];
type Sets = [Mutex<Option<HashSet<u64>>>; SHARDS];
static WINDOW: [Sets; CLASSES] = [const { [const { Mutex::new(None) }; SHARDS] }; CLASSES];
static MINUTE: [Sets; CLASSES] = [const { [const { Mutex::new(None) }; SHARDS] }; CLASSES];
static SLOTS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static FRESH_AT: [AtomicU64; BUCKETS] = [const { AtomicU64::new(0) }; BUCKETS];
static DIRECT_AT: [AtomicU64; BUCKETS] = [const { AtomicU64::new(0) }; BUCKETS];
static MINUTE_STARTED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_VIEW_CENSUS").is_some_and(|v| v == "1"))
}

/// A slot of a fresh table holds the record `words`.
pub(crate) fn slot(words: [u32; 3]) {
    let class = crate::descriptor::record_class(words);
    SLOTS[class].fetch_add(1, Relaxed);
    // FNV-1a over the three words, then a mix: the shard from the top bits.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for w in words {
        h = (h ^ u64::from(w)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= h >> 29;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let shard = (h >> 60) as usize % SHARDS;
    WINDOW[class][shard].lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(h);
    MINUTE[class][shard].lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(h);
}

/// A draw's table starts at slot `index` of the title's heap.
pub(crate) fn table(index: u32, fresh: bool) {
    let bucket = (index as usize >> 16).min(BUCKETS - 1);
    if fresh { &FRESH_AT[bucket] } else { &DIRECT_AT[bucket] }.fetch_add(1, Relaxed);
}

fn take(sets: &Sets) -> usize {
    sets.iter().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).take().map_or(0, |s| s.len())).sum()
}

/// For the log, after a frame-rate line over `frames` frames.
pub(crate) fn line(frames: f64) {
    if !on() {
        return;
    }
    let frames = frames.max(1.0);
    let by_class = (0..CLASSES)
        .map(|c| {
            let slots = SLOTS[c].swap(0, Relaxed);
            let distinct = take(&WINDOW[c]);
            format!("{}: {:.0} slots, {distinct} different", NAMES[c], slots as f64 / frames)
        })
        .collect::<Vec<_>>()
        .join("; ");
    let buckets = |at: &[AtomicU64; BUCKETS]| {
        at.iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let n = n.swap(0, Relaxed);
                (n > 0).then(|| format!("{}k:{:.0}", i * 64, n as f64 / frames))
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    tracing::info!(
        "view census (VICTORY_VIEW_CENSUS), slots of fresh tables per frame and different descriptors in the window of \
         {frames:.1} frames: {by_class}; tables by where they start in the title's heap (per frame, 64 Ki slots), \
         fresh [{}], direct [{}]",
        buckets(&FRESH_AT),
        buckets(&DIRECT_AT)
    );
    let mut started = MINUTE_STARTED.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::Instant::now();
    match *started {
        Some(t) if now.duration_since(t).as_secs() >= 60 => {
            let minute = (0..CLASSES).map(|c| format!("{} {}", NAMES[c], take(&MINUTE[c]))).collect::<Vec<_>>().join(", ");
            tracing::info!("view census: different descriptors in fresh tables in the last minute: {minute}");
            *started = Some(now);
        }
        None => *started = Some(now),
        _ => {}
    }
}
