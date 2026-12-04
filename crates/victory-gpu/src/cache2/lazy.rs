//! The state of the lazy copy-back (`VICTORY_LAZY_BACK=1`; `docs/h17-cpu.md`
//! §1g), one [`Lazy`] per copy in the card's memory: plain Rust with nothing
//! of Windows or the card, so its rules are tested alone
//! (`scripts/cache2-table-test.sh`).
//!
//! What shaders write in a lazy copy stays on the card: no compare, no fetch,
//! no landing at the submission. The title pages of the copy's region (the
//! whole 4 KiB pages inside what was declared) are left without access, and
//! the first touch brings the region back exactly as the relay would have
//! landed it. Until then the declaring submissions stay "in the air" for the
//! copy ([`crate::shadow`]'s `Flights`), so a title write is merged under them
//! as one under any flight.
//!
//! The rules this file holds:
//! - one region a copy, the hull of what its submissions declared, cut to
//!   whole pages ([`interior`]): a touch brings all of it back;
//! - the writers in the order of the queue, each a submission's number, and
//!   for each writer after the first a snapshot of the region taken on the
//!   card at the head of its submission, before its lists (two slots a copy,
//!   by turns): what the writer before it left there, for a title that reads
//!   it while the later writer runs ([`Lazy::source`]);
//! - after a touch by the title the copy goes back to the copy-back of
//!   today for a rest that doubles each time (2, 4, 8 … up to [`MOST_REST`]
//!   frames), then tries again ([`Lazy::returned`]).

/// Bytes of a title page as the protection sees them.
pub(crate) const PAGE: usize = 4 << 10;

/// The longest rest, in frames, of a copy the title touched.
pub(crate) const MOST_REST: u32 = 256;

/// The snapshot slots of a copy on the card.
pub(crate) const SLOTS: u8 = 2;

/// The whole pages inside `[from, to)`, as offsets in the copy whose title
/// address is `base`: empty (`from == to`) if there is none. A page the
/// range holds only in part also holds memory of something else, which a
/// touch of that would bring back.
pub(crate) fn interior(base: usize, from: usize, to: usize) -> (usize, usize) {
    let first = (base + from).next_multiple_of(PAGE) - base;
    let last = (base + to) / PAGE * PAGE;
    let last = last.saturating_sub(base);
    if first >= last {
        (from, from)
    } else {
        (first, last)
    }
}

/// Sorted, non-overlapping, non-touching runs of offsets.
pub(crate) type Runs = Vec<(usize, usize)>;

/// `runs` with `run` added, joined where they meet.
fn joined(runs: &[(usize, usize)], run: (usize, usize)) -> Runs {
    let mut out: Runs = Vec::with_capacity(runs.len() + 1);
    let mut run = run;
    let mut placed = false;
    for &r in runs {
        if r.1 < run.0 {
            out.push(r);
        } else if run.1 < r.0 {
            if !placed {
                out.push(run);
                placed = true;
            }
            out.push(r);
        } else {
            run = (run.0.min(r.0), run.1.max(r.1));
        }
    }
    if !placed {
        out.push(run);
    }
    out
}

/// The parts of `[from, to)` that no run of `runs` holds, in order.
fn outside(runs: &[(usize, usize)], from: usize, to: usize) -> Runs {
    let mut out = Vec::new();
    let mut at = from;
    for &(a, b) in runs {
        if b <= at {
            continue;
        }
        if a >= to {
            break;
        }
        if a > at {
            out.push((at, a));
        }
        at = at.max(b);
    }
    if at < to {
        out.push((at, to));
    }
    out
}

/// A snapshot taken on the card at the head of a writer's submission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Head {
    /// The slot it went into.
    pub(crate) slot: u8,
    /// The slot's generation once it went in: a later snapshot into the same
    /// slot raises it, and a read of the slot that began before that is
    /// worthless.
    pub(crate) generation: u64,
    /// Its number on the heads' fence: it is on the card once that fence has
    /// reached it.
    pub(crate) number: u64,
    /// The region it holds (offsets in the copy; each at its own offset in
    /// the slot).
    pub(crate) region: Runs,
}

/// A submission that declared the copy written while it was lazy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Writer {
    /// Its number among the submissions prepared (`crate::shadow::PREPARED`).
    pub(crate) flight: u64,
    /// The snapshot of what the writers before it left, taken at its head;
    /// `None` for the first writer.
    pub(crate) head: Option<Head>,
}

/// What a submission's declared range of the copy does
/// ([`Lazy::declare`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Declared {
    /// The copy is resting, or the range holds no whole page and lies outside
    /// the region: compared, fetched and landed as today.
    Eager,
    /// Left on the card, but for `eager`.
    Lazy {
        /// Offsets newly in the region, whose pages lose their access now
        /// (empty if none).
        protect: Runs,
        /// The parts of the range outside the region (in pages it shares with
        /// memory of something else): compared, fetched and landed as today.
        eager: Runs,
        /// The snapshot to take at the head of this submission, before its
        /// lists.
        snapshot: Option<Head>,
    },
}

/// Where a touch of the region gets what to bring back ([`Lazy::source`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// No writer has run on the card yet: title memory holds what the title
    /// would see on the console (the old bytes). The pages are given back
    /// now, and the region is brought back once `flight` has run.
    Early { flight: u64 },
    /// The last writer that ran is the last one: its bytes are on the card,
    /// in the copy.
    Card { flight: u64 },
    /// A later writer exists, and its head's snapshot of the region holds
    /// what the last writer that ran left: read that slot once the heads'
    /// fence has reached `head.number`.
    Slot { flight: u64, head: Head },
}

/// The lazy copy-back's state of one copy.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lazy {
    /// Offsets in the copy whose title pages are without access, whole pages
    /// (as the title's addresses go); empty if none.
    region: Runs,
    /// In the order of the queue.
    writers: Vec<Writer>,
    /// The copy is not made lazy before this frame.
    rest_until: u64,
    /// The rest it got the last time the title touched it (0: never).
    rest: u32,
    /// Each slot's generation.
    gens: [u64; SLOTS as usize],
    /// The slot the next snapshot goes into.
    next_slot: u8,
}

impl Lazy {
    /// Whether some of the copy's pages are without access now.
    pub(crate) fn lazy(&self) -> bool {
        !self.region.is_empty()
    }

    /// The offsets whose pages are without access.
    pub(crate) fn region(&self) -> &[(usize, usize)] {
        &self.region
    }

    /// The writers, in the order of the queue.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn writers(&self) -> &[Writer] {
        &self.writers
    }

    /// Whether the copy rests (is not made lazy) in `frame`.
    pub(crate) fn resting(&self, frame: u64) -> bool {
        frame < self.rest_until
    }

    /// Submission `flight` declares `[from, to)` of the copy written (offsets;
    /// `base` is the copy's title address), in `frame`. `head_number` gives
    /// the next number on the heads' fence, called only if a snapshot is
    /// taken.
    ///
    /// A copy lazy already stays so until it is touched, resting or not: its
    /// region must come back before anything else lands there, so a range
    /// that meets it joins it.
    pub(crate) fn declare(
        &mut self,
        base: usize,
        from: usize,
        to: usize,
        flight: u64,
        frame: u64,
        head_number: impl FnOnce() -> u64,
    ) -> Declared {
        if from >= to {
            return Declared::Eager;
        }
        let (a, b) = interior(base, from, to);
        let meets = self.region.iter().any(|&(r0, r1)| from < r1 && to > r0);
        if !self.lazy() {
            if a >= b || self.resting(frame) {
                return Declared::Eager;
            }
            self.region = vec![(a, b)];
            self.writers.clear();
            self.writers.push(Writer { flight, head: None });
            let eager = outside(&self.region, from, to);
            return Declared::Lazy {
                protect: vec![(a, b)],
                eager,
                snapshot: None,
            };
        }
        if a >= b && !meets {
            return Declared::Eager;
        }
        let protect = if a < b {
            outside(&self.region, a, b)
        } else {
            Vec::new()
        };
        if a < b {
            self.region = joined(&self.region, (a, b));
        }
        let eager = outside(&self.region, from, to);
        if self.writers.last().is_some_and(|w| w.flight == flight) {
            // The same submission again: its head's snapshot (if any) was of
            // the region as it was then; pages it adds held only title bytes
            // then, which title memory holds still.
            return Declared::Lazy {
                protect,
                eager,
                snapshot: None,
            };
        }
        let slot = self.next_slot;
        self.next_slot = (self.next_slot + 1) % SLOTS;
        self.gens[slot as usize] += 1;
        // Of the whole region: pages new to it hold on the card what title
        // memory holds (refreshed for this submission), so the snapshot is
        // what the writers before left over all of it.
        let head = Head {
            slot,
            generation: self.gens[slot as usize],
            number: head_number(),
            region: self.region.clone(),
        };
        self.writers.push(Writer {
            flight,
            head: Some(head.clone()),
        });
        Declared::Lazy {
            protect,
            eager,
            snapshot: Some(head),
        }
    }

    /// Submission `flight` writes the copy where the region could not grow
    /// (its new pages could not be protected): it joins the region as it is,
    /// as a writer, with a snapshot if it is a new one. `None` if the copy is
    /// not lazy.
    pub(crate) fn join_writer(&mut self, flight: u64, head_number: impl FnOnce() -> u64) -> Option<Option<Head>> {
        if !self.lazy() {
            return None;
        }
        if self.writers.last().is_some_and(|w| w.flight == flight) {
            return Some(None);
        }
        let slot = self.next_slot;
        self.next_slot = (self.next_slot + 1) % SLOTS;
        self.gens[slot as usize] += 1;
        let head = Head { slot, generation: self.gens[slot as usize], number: head_number(), region: self.region.clone() };
        self.writers.push(Writer { flight, head: Some(head.clone()) });
        Some(Some(head))
    }

    /// The parts of `[from, to)` outside the region.
    pub(crate) fn outside_region(&self, from: usize, to: usize) -> Runs {
        outside(&self.region, from, to)
    }

    /// The card has run every submission up to `completed`: writers before
    /// the last of those that ran are of no use any more.
    pub(crate) fn ran(&mut self, completed: u64) {
        let last_ran = self.writers.iter().rposition(|w| w.flight <= completed);
        if let Some(i) = last_ran
            && i > 0
        {
            self.writers.drain(..i);
        }
    }

    /// Where a touch of the region now gets what to bring back, with the card
    /// having run every submission up to `completed`. `None` if the copy is
    /// not lazy.
    pub(crate) fn source(&self, completed: u64) -> Option<Source> {
        if !self.lazy() {
            return None;
        }
        let first = self.writers.first()?;
        let Some(i) = self.writers.iter().rposition(|w| w.flight <= completed) else {
            return Some(Source::Early {
                flight: first.flight,
            });
        };
        let flight = self.writers[i].flight;
        match self.writers.get(i + 1) {
            None => Some(Source::Card { flight }),
            Some(next) => {
                let head = next
                    .head
                    .clone()
                    .expect("a writer after the first has its head's snapshot");
                Some(Source::Slot { flight, head })
            }
        }
    }

    /// Whether a read of slot `head.slot` that began with generation
    /// `head.generation` still holds that snapshot (no later one went in).
    pub(crate) fn slot_holds(&self, head: &Head) -> bool {
        self.gens[head.slot as usize] == head.generation
    }

    /// The region was brought back in `frame` (`by_title`: the title's code
    /// touched it, not a call of ours or the kernel's). Returns the offsets
    /// whose pages get their access back. A copy the title touched rests:
    /// twice as long as last time if it was touched again within twice its
    /// last rest after that ended, else 2 frames.
    pub(crate) fn returned(&mut self, frame: u64, by_title: bool) -> Runs {
        let region = std::mem::take(&mut self.region);
        self.writers.clear();
        if by_title {
            let ended = self.rest_until;
            let soon = self.rest != 0 && frame <= ended + 2 * u64::from(self.rest);
            self.rest = if soon {
                (self.rest * 2).min(MOST_REST)
            } else {
                2
            };
            self.rest_until = frame + u64::from(self.rest);
        }
        region
    }

    /// The title memory went away: nothing is brought back, and nothing is
    /// given back (the pages are gone).
    pub(crate) fn forget(&mut self) {
        self.region.clear();
        self.writers.clear();
    }

    /// The copy is not made lazy before `frame` (it was found not fit for
    /// it, for now).
    pub(crate) fn rest_until(&mut self, frame: u64) {
        self.rest_until = self.rest_until.max(frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: usize = 0x1_4000_0000;

    fn numbers() -> impl FnMut() -> u64 {
        let mut n = 0;
        move || {
            n += 1;
            n
        }
    }

    fn lazy(d: Declared) -> (Runs, Runs, Option<Head>) {
        match d {
            Declared::Lazy {
                protect,
                eager,
                snapshot,
            } => (protect, eager, snapshot),
            Declared::Eager => panic!("eager"),
        }
    }

    #[test]
    fn interior_keeps_whole_pages_only() {
        assert_eq!(interior(BASE, 0, 0x3000), (0, 0x3000));
        // Starting 16 bytes into a page: the first page is shared.
        assert_eq!(interior(BASE + 0x10, 0, 0x3000), (0xff0, 0x2ff0));
        // Less than a page, or one page held in part only.
        assert_eq!(interior(BASE, 0x100, 0xf00), (0x100, 0x100));
        assert_eq!(interior(BASE + 0x800, 0, 0x1000), (0, 0));
        // Ending inside a page.
        assert_eq!(interior(BASE, 0, 0x2800), (0, 0x2000));
    }

    #[test]
    fn runs_join_and_cut() {
        assert_eq!(
            joined(&[(0, 2), (6, 8)], (3, 4)),
            vec![(0, 2), (3, 4), (6, 8)]
        );
        assert_eq!(joined(&[(0, 2), (6, 8)], (2, 6)), vec![(0, 8)]);
        assert_eq!(joined(&[(0, 2), (6, 8)], (1, 7)), vec![(0, 8)]);
        assert_eq!(joined(&[], (1, 7)), vec![(1, 7)]);
        assert_eq!(joined(&[(4, 5)], (9, 10)), vec![(4, 5), (9, 10)]);
        assert_eq!(
            outside(&[(2, 4), (6, 8)], 0, 10),
            vec![(0, 2), (4, 6), (8, 10)]
        );
        assert_eq!(outside(&[(2, 4)], 2, 4), Vec::<(usize, usize)>::new());
        assert_eq!(outside(&[(2, 4)], 3, 9), vec![(4, 9)]);
    }

    #[test]
    fn first_declare_protects_its_pages_and_leaves_the_shared_ends_eager() {
        let mut l = Lazy::default();
        let (protect, eager, snapshot) = lazy(l.declare(BASE, 0x10, 0x5010, 7, 100, numbers()));
        assert_eq!(protect, vec![(0x1000, 0x5000)]);
        assert_eq!(eager, vec![(0x10, 0x1000), (0x5000, 0x5010)]);
        assert_eq!(snapshot, None);
        assert_eq!(l.region(), &[(0x1000, 0x5000)]);
        assert_eq!(
            l.writers(),
            &[Writer {
                flight: 7,
                head: None
            }]
        );
    }

    #[test]
    fn a_range_without_a_whole_page_is_eager_unless_it_meets_the_region() {
        let mut l = Lazy::default();
        let mut n = numbers();
        assert_eq!(l.declare(BASE, 0x10, 0xf00, 1, 0, &mut n), Declared::Eager);
        assert!(!l.lazy());
        lazy(l.declare(BASE, 0x1000, 0x3000, 2, 0, &mut n));
        // Elsewhere in the copy, in a shared page: eager.
        assert_eq!(
            l.declare(BASE, 0x3100, 0x3200, 2, 0, &mut n),
            Declared::Eager
        );
        // Inside the region: joins it, nothing eager.
        let (protect, eager, snapshot) = lazy(l.declare(BASE, 0x1100, 0x1200, 3, 0, &mut n));
        assert!(protect.is_empty() && eager.is_empty());
        assert!(snapshot.is_some());
    }

    #[test]
    fn the_same_submission_again_takes_no_snapshot_but_grows_the_region() {
        let mut l = Lazy::default();
        let mut n = numbers();
        lazy(l.declare(BASE, 0x2000, 0x4000, 3, 0, &mut n));
        let (protect, eager, snapshot) = lazy(l.declare(BASE, 0x1000, 0x6000, 3, 0, &mut n));
        assert_eq!(protect, vec![(0x1000, 0x2000), (0x4000, 0x6000)]);
        assert!(eager.is_empty() && snapshot.is_none());
        assert_eq!(l.region(), &[(0x1000, 0x6000)]);
        assert_eq!(l.writers().len(), 1);
        // A range apart from it: a run of its own, the gap left alone.
        let (protect, _, _) = lazy(l.declare(BASE, 0x9000, 0xa000, 3, 0, &mut n));
        assert_eq!(protect, vec![(0x9000, 0xa000)]);
        assert_eq!(l.region(), &[(0x1000, 0x6000), (0x9000, 0xa000)]);
    }

    #[test]
    fn a_later_writer_takes_a_snapshot_of_the_whole_region_by_turns_of_slots() {
        let mut l = Lazy::default();
        let mut n = numbers();
        lazy(l.declare(BASE, 0, 0x4000, 1, 0, &mut n));
        let (protect, _, h2) = lazy(l.declare(BASE, 0x2000, 0x8000, 2, 0, &mut n));
        let h2 = h2.unwrap();
        assert_eq!(protect, vec![(0x4000, 0x8000)]);
        assert_eq!(
            h2,
            Head {
                slot: 0,
                generation: 1,
                number: 1,
                region: vec![(0, 0x8000)]
            }
        );
        let h3 = lazy(l.declare(BASE, 0, 0x4000, 3, 0, &mut n)).2.unwrap();
        assert_eq!((h3.slot, h3.generation, h3.number), (1, 1, 2));
        let h4 = lazy(l.declare(BASE, 0, 0x4000, 4, 0, &mut n)).2.unwrap();
        assert_eq!((h4.slot, h4.generation, h4.number), (0, 2, 3));
        // Writer 2's head snapshot was overwritten by writer 4's.
        assert!(!l.slot_holds(&h2));
        assert!(l.slot_holds(&h3) && l.slot_holds(&h4));
    }

    #[test]
    fn source_follows_what_the_card_has_run() {
        let mut l = Lazy::default();
        let mut n = numbers();
        lazy(l.declare(BASE, 0, 0x4000, 10, 0, &mut n));
        // Nothing ran: the old bytes, given back now, the region later.
        assert_eq!(l.source(9), Some(Source::Early { flight: 10 }));
        // The only writer ran: the card.
        assert_eq!(l.source(10), Some(Source::Card { flight: 10 }));
        let h = lazy(l.declare(BASE, 0, 0x4000, 12, 0, &mut n)).2.unwrap();
        // Writer 10 ran, 12 did not: what 10 left, from 12's head.
        assert_eq!(
            l.source(11),
            Some(Source::Slot {
                flight: 10,
                head: h
            })
        );
        // Both ran: the card.
        assert_eq!(l.source(12), Some(Source::Card { flight: 12 }));
        assert_eq!(l.source(400), Some(Source::Card { flight: 12 }));
    }

    #[test]
    fn ran_drops_writers_before_the_last_that_ran() {
        let mut l = Lazy::default();
        let mut n = numbers();
        for f in [5, 6, 7, 8] {
            lazy(l.declare(BASE, 0, 0x2000, f, 0, &mut n));
        }
        l.ran(6);
        let flights: Vec<u64> = l.writers().iter().map(|w| w.flight).collect();
        assert_eq!(flights, vec![6, 7, 8]);
        // The first writer kept still answers: 6 ran, 7's head holds it.
        let Some(Source::Slot { flight: 6, head }) = l.source(6) else {
            panic!()
        };
        assert_eq!(Some(head), l.writers()[1].head.clone());
        l.ran(100);
        assert_eq!(l.writers().len(), 1);
        assert_eq!(l.source(100), Some(Source::Card { flight: 8 }));
    }

    #[test]
    fn a_touch_by_the_title_rests_the_copy_doubling() {
        let mut l = Lazy::default();
        let mut n = numbers();
        lazy(l.declare(BASE, 0, 0x2000, 1, 10, &mut n));
        assert_eq!(l.returned(10, true), vec![(0, 0x2000)]);
        assert!(!l.lazy() && l.writers().is_empty());
        // Rests 2 frames: 10 and 11 eager, 12 lazy again.
        assert_eq!(l.declare(BASE, 0, 0x2000, 2, 11, &mut n), Declared::Eager);
        lazy(l.declare(BASE, 0, 0x2000, 3, 12, &mut n));
        // Touched again soon after the rest: 4 frames.
        l.returned(13, true);
        assert!(l.resting(16) && !l.resting(17));
        let mut frame = 17;
        for f in 0..10 {
            lazy(l.declare(BASE, 0, 0x2000, 10 + f, frame, &mut n));
            l.returned(frame, true);
            frame = l.rest_until;
        }
        assert_eq!(l.rest, MOST_REST);
        // Long after, the rest starts over at 2.
        lazy(l.declare(BASE, 0, 0x2000, 99, 100_000, &mut n));
        l.returned(100_000, true);
        assert_eq!(l.rest, 2);
    }

    #[test]
    fn a_return_of_ours_does_not_rest_the_copy() {
        let mut l = Lazy::default();
        lazy(l.declare(BASE, 0, 0x2000, 1, 10, numbers()));
        l.returned(10, false);
        assert!(!l.resting(10));
        lazy(l.declare(BASE, 0, 0x2000, 2, 10, numbers()));
    }

    #[test]
    fn a_lazy_copy_stays_lazy_while_resting_until_touched() {
        let mut l = Lazy::default();
        let mut n = numbers();
        lazy(l.declare(BASE, 0, 0x2000, 1, 10, &mut n));
        l.rest_until(50);
        assert!(lazy(l.declare(BASE, 0, 0x2000, 2, 20, &mut n)).2.is_some());
        l.returned(21, false);
        assert_eq!(l.declare(BASE, 0, 0x2000, 3, 22, &mut n), Declared::Eager);
    }

    #[test]
    fn join_writer_keeps_the_region_and_takes_a_snapshot_once() {
        let mut l = Lazy::default();
        let mut n = numbers();
        assert_eq!(l.join_writer(1, &mut n), None);
        lazy(l.declare(BASE, 0x1000, 0x3000, 1, 0, &mut n));
        assert_eq!(l.join_writer(1, &mut n), Some(None));
        let h = l.join_writer(2, &mut n).unwrap().unwrap();
        assert_eq!(h.region, vec![(0x1000, 0x3000)]);
        assert_eq!(l.join_writer(2, &mut n), Some(None));
        assert_eq!(l.region(), &[(0x1000, 0x3000)]);
        assert_eq!(l.outside_region(0, 0x4000), vec![(0, 0x1000), (0x3000, 0x4000)]);
    }

    #[test]
    fn forget_drops_everything_without_a_rest() {
        let mut l = Lazy::default();
        lazy(l.declare(BASE, 0, 0x2000, 1, 10, numbers()));
        l.forget();
        assert!(!l.lazy() && l.writers().is_empty() && !l.resting(10));
        assert_eq!(l.source(5), None);
    }
}
