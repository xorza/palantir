//! The shaped-buffer cache: which buffers are resident, how long each stays, and the pool an
//! evicted one is recycled through.
//!
//! Bounded by age, not capacity: a count budget below the working set thrashes (redraw is
//! cyclic, LRU's worst case) and above it fills with widths a resize drag never revisits.
//! [`ShapedBufferCache::insert`] files a probationary ticket, [`ShapedBufferCache::hit`],
//! [`ShapedBufferCache::paint`] and [`ShapedBufferCache::release`] move the deadline out,
//! [`ShapedBufferCache::supersede`] demotes, and [`ShapedBufferCache::tick_frame`] settles what
//! came due; the [`ExpiryWheel`] contract ([`crate::common::expiry_wheel`]) holds only if all agree.
//!
//! A buffer that painted stays for as long as a widget's reuse row answers through it
//! ([`ShapedBufferCache::hold`]): a calm frame replays its encoded run and reads no shape, so by
//! age alone the next whole repaint would shape every run on screen at once. The ages serve what
//! no row holds. The price is the buffers of what is on screen, about 4 KB for a short label.
//! Refused: a renewal at each replay, which loses every run outside the damage; a longer window,
//! which moves the frame it fails on; a count of encoded entries ([`PROBATION_KEEP_FRAMES`]).
//!
//! A shape outlives its size. Shaping runs unhinted, so glyphs are in em units and a
//! [`TextShapeKey`] of another size, leading or width shapes the same text alike:
//! [`ShapedBufferCache::donor_lines`] hands a miss the shaped lines of a resident buffer of its
//! identity, or of an expired one a [`ShapeStore`] keeps, to lay out at its own metrics, as
//! cosmic-text's `Buffer::set_metrics` does. A theme transition moves every font size on most
//! frames, so an expired buffer leaves its lines for as long as a rendered run is kept. Refused:
//! cosmic-text's `shape-run-cache`, which builds a `String` key for every run it looks up and
//! trims by walking its whole map each frame.

use crate::common::counters::TestOnly;
use crate::common::expiry_wheel::ExpiryWheel;
use crate::text::cosmic::cache_entry::{CacheEntry, Measured, ShapedBuffer};
use crate::text::cosmic::counters::CacheCounts;
use crate::text::cosmic::glyph_ink::LineOverhang;
use crate::text::cosmic::recycled::Recycled;
use crate::text::cosmic::shape_store::ShapeStore;
use crate::text::cosmic::text_cut::TextCut;
use crate::text::key::TextShapeKey;
use crate::text::{PROBATION_KEEP_FRAMES, RENDERED_RUN_KEEP_FRAMES, RENDERED_RUN_KEEP_SPREAD_MASK};
use cosmic_text::{Buffer, BufferLine};
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;
use std::rc::Rc;
use std::thread;

/// Frames a pooled buffer must sit untouched before the pool lets it go: long against the pauses
/// in a resize drag, short against a session.
pub(crate) const POOL_TRIM_PERIOD_FRAMES: u64 = 600;

/// The longest a rendered run waits to be retired: its keep plus the stagger.
pub(crate) const KEEP_FRAMES: u64 = RENDERED_RUN_KEEP_FRAMES + RENDERED_RUN_KEEP_SPREAD_MASK;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapedRun<'a> {
    pub(crate) buffer: &'a Buffer,
    pub(crate) left: f32,
    pub(crate) line_overhang: LineOverhang,
    pub(crate) cut: Option<TextCut>,
}

/// One shaped `Buffer` per [`TextShapeKey`], on a two-tier age window: protected is
/// [`RENDERED_RUN_KEEP_FRAMES`] plus the entry's share of
/// [`RENDERED_RUN_KEEP_SPREAD_MASK`]; probation is [`PROBATION_KEEP_FRAMES`]. The
/// tier is the entry's `dies_at`.
#[derive(Debug)]
pub(super) struct ShapedBufferCache {
    entries: FxHashMap<TextShapeKey, CacheEntry>,
    /// Where a miss finds a shape of its text at other metrics.
    shapes: ShapeStore,
    /// The frame clock every text cache in the crate ages against, advanced by
    /// [`Self::tick_frame`]. Downstream caches read it through
    /// [`TextShaper::frame`](crate::text::shaper::TextShaper) instead of counting, so
    /// [`RENDERED_RUN_KEEP_FRAMES`] can state an ordering against them.
    ///
    /// It can jump or stall, as record advances it while the backend sweeps on submit: fine for
    /// an age comparison, never a `frame % INTERVAL == 0` gate. It counts host frames: N windows
    /// painting together tick it once per round (`Engines::open_frame`).
    frame: u64,
    /// Which keys come due on which frame. A wheel, not an earliest-`keep_until` gate: a key
    /// changing every frame would re-pin that minimum and walk the whole map each frame.
    expiry: ExpiryWheel<TextShapeKey>,
    recycle_pool: RecyclePool,
    /// How many reuse rows answer through each key, over every window's. No key is here at zero.
    held: FxHashMap<TextShapeKey, u32>,
    pub(super) counters: TestOnly<CacheCounts>,
}

impl Drop for ShapedBufferCache {
    fn drop(&mut self) {
        debug_assert!(
            self.held.is_empty() || thread::panicking(),
            "every reuse row gave its keys up before the last `TextSystem` went"
        );
    }
}

impl Default for ShapedBufferCache {
    fn default() -> Self {
        Self {
            entries: FxHashMap::default(),
            shapes: ShapeStore::default(),
            frame: 0,
            expiry: ExpiryWheel::with_keep(KEEP_FRAMES),
            recycle_pool: RecyclePool::default(),
            held: FxHashMap::default(),
            counters: TestOnly::default(),
        }
    }
}

impl ShapedBufferCache {
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) const fn frame(&self) -> u64 {
        self.frame
    }

    /// The resident entry of `text` under `key`, its deadline pushed to the protected window.
    /// Being asked for is the evidence of reuse over scan traffic. An entry shaped from other
    /// text under the same key is evicted, so the caller's miss files its own.
    pub(super) fn hit(&mut self, key: TextShapeKey, text: &str) -> Option<&mut CacheEntry> {
        let Entry::Occupied(slot) = self.entries.entry(key) else {
            return None;
        };
        if !slot.get().holds(text) {
            self.counters.edit(|counts| counts.collisions += 1);
            let entry = slot.remove();
            if entry.measured.cut.is_none() {
                self.shapes.left(key);
            }
            if let Some(recycled) = Recycled::of(entry.shaped) {
                self.recycle_pool.push(recycled);
            }
            return None;
        }
        let entry = slot.into_mut();
        entry.touch(key, self.frame);
        self.counters.edit(|counts| counts.hits += 1);
        Some(entry)
    }

    /// The resident run under `key`, its deadline moved as a [`Self::hit`] moves it: an encoder
    /// paints it, whether it was resident or was shaped for that just now, so a row holds it from
    /// here on.
    pub(super) fn paint(&mut self, key: TextShapeKey) -> Option<ShapedRun<'_>> {
        let entry = self.entries.get_mut(&key)?;
        entry.touch(key, self.frame);
        entry.painted = true;
        Some(entry.run())
    }

    /// A reuse row begins to answer through `key`.
    pub(super) fn hold(&mut self, key: TextShapeKey) {
        *self.held.entry(key).or_insert(0) += 1;
    }

    /// One row fewer answers through `key`; whether none does now.
    fn let_go(&mut self, key: TextShapeKey) -> bool {
        let Entry::Occupied(mut rows) = self.held.entry(key) else {
            panic!("a row gives up only a key it held");
        };
        *rows.get_mut() -= 1;
        let last = *rows.get() == 0;
        if last {
            rows.remove();
        }
        last
    }

    /// The widget of a row that answered through `key` left the tree. A buffer that painted, once
    /// no row holds it, stays its protected window from now, as the widget may return.
    pub(super) fn release(&mut self, key: TextShapeKey) {
        if self.let_go(key)
            && let Some(entry) = self.entries.get_mut(&key)
            && entry.painted
        {
            entry.touch(key, self.frame);
        }
    }

    /// The entry under `key` of a caller that just shaped or found its text there; does not
    /// promote.
    pub(super) fn resident(&self, key: TextShapeKey) -> &CacheEntry {
        self.entries
            .get(&key)
            .expect("the shape was looked up under this key just now")
    }

    /// The lines of a buffer that shaped `text` whole under `key`'s identity, to be laid out
    /// again: a resident one of another size or leading, else the one an expired entry left. A
    /// shape at `key`'s metrics and another width answers `None`, as a resize drag shapes into a
    /// recycled buffer's allocations, where a copy of the lines allocates each of them.
    pub(super) fn donor_lines(&mut self, key: TextShapeKey, text: &str) -> Option<&[BufferLine]> {
        if let Some(donor) = self.shapes.donor(key)
            && let Some(entry) = self.entries.get(&donor)
            && entry.measured.cut.is_none()
            && entry.holds(text)
        {
            return (!donor.shares_metrics(key)).then_some(entry.shaped.buffer.lines.as_slice());
        }
        self.shapes.kept_lines(key, text, self.frame)
    }

    /// The shape the whole text resident under `root` was last cut to, while that is resident.
    pub(super) fn last_cut(&self, root: TextShapeKey) -> Option<&CacheEntry> {
        self.entries.get(&self.resident(root).last_cut?)
    }

    /// [`Self::insert`] a cut of the whole text resident under `root`, for [`Self::last_cut`].
    pub(super) fn insert_cut(
        &mut self,
        root: TextShapeKey,
        key: TextShapeKey,
        shaped: Rc<ShapedBuffer>,
        measured: Measured,
    ) {
        self.insert(key, shaped, measured);
        self.entries
            .get_mut(&root)
            .expect("a cut is made from the resident whole text")
            .last_cut = Some(key);
    }

    /// File `shaped` under `key`, probationary until a [`Self::hit`] promotes it.
    pub(super) fn insert(
        &mut self,
        key: TextShapeKey,
        shaped: Rc<ShapedBuffer>,
        measured: Measured,
    ) {
        // Counted here, not per `shape_until_scroll`: one cached run is one tally even if the
        // truncation back-off reshapes. The ellipsis probe isn't counted.
        let shared = Rc::strong_count(&shaped) > 1;
        self.counters.edit(|counts| {
            if shared {
                counts.shared_cuts += 1;
            } else {
                counts.shapes += 1;
            }
        });
        let dies_at = self.probation_dies_at();
        let ticket_seq = self.expiry.schedule(key, dies_at);
        if measured.cut.is_none() {
            self.shapes.filed(key);
        }
        let displaced = self.entries.insert(
            key,
            CacheEntry {
                shaped,
                measured,
                last_cut: None,
                dies_at,
                ticket_seq,
                painted: false,
            },
        );
        debug_assert!(
            displaced.is_none(),
            "every caller checks residency first, so a key is inserted once",
        );
        self.reserve_for_expiry();
    }

    /// Room for every resident buffer to expire into the store and on to the pool, charged to a
    /// frame that shapes, as an expiry comes on a later frame that need not.
    fn reserve_for_expiry(&mut self) {
        let resident = self.entries.len();
        self.shapes.reserve_kept(resident);
        self.recycle_pool
            .reserve_for(resident + self.shapes.kept_len());
    }

    const fn probation_dies_at(&self) -> u64 {
        self.frame + PROBATION_KEEP_FRAMES + 1
    }

    /// A reuse row that answered through `key` now answers another key: where no row holds it any
    /// more, demotes it to the probation window. Only shortens a deadline, filing a second ticket
    /// for the earlier frame. Silent on a non-resident key.
    pub(super) fn supersede(&mut self, key: TextShapeKey) {
        if !self.let_go(key) {
            return;
        }
        let dies_at = self.probation_dies_at();
        let Some(entry) = self.entries.get_mut(&key) else {
            return;
        };
        self.counters.edit(|counts| counts.supersedes += 1);
        // Never extends a life: an entry already closer to expiry keeps its deadline.
        if entry.dies_at > dies_at {
            entry.dies_at = dies_at;
            // The new ticket is earlier, so it decides this entry's fate; stamping it retires
            // the supplanted ticket when it fires.
            entry.ticket_seq = self.expiry.schedule(key, dies_at);
        }
    }

    /// Advances the shared frame clock one frame, the one place it moves, and drops every buffer
    /// whose deadline has passed, but one that painted and that a row holds. A ticket is a hint:
    /// [`Self::hit`] pushes a deadline out and files nothing, so the real `dies_at` is re-read and
    /// a live entry re-filed.
    pub(super) fn tick_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        let entries = &mut self.entries;
        let shapes = &mut self.shapes;
        let recycle_pool = &mut self.recycle_pool;
        let counters = &mut self.counters;
        let held = &self.held;
        self.expiry.retire(frame, |key, seq| {
            // Retired already: a demote leaves two tickets outstanding, and the first may have
            // evicted this entry. `get`, not `entry`, which reserves on a vacant key and could
            // rehash the map on a frame that shapes nothing.
            let entry = entries.get_mut(&key)?;
            // Supplanted by a later `supersede`: the live ticket is still outstanding, so
            // this one dies. Re-filing it would grow the ticket count for as long as the entry
            // lived.
            if seq != entry.ticket_seq {
                return None;
            }
            if entry.dies_at <= frame && entry.painted && held.contains_key(&key) {
                entry.touch(key, frame);
            }
            if entry.dies_at > frame {
                // Re-filed under the same serial, so the entry's stamp still names it.
                return Some(entry.dies_at);
            }
            counters.edit(|counts| counts.expiries += 1);
            let entry = entries.remove(&key).expect("read above");
            let whole = entry.measured.cut.is_none();
            if whole {
                shapes.left(key);
            }
            let recycled = Recycled::of(entry.shaped)?;
            let surplus = if whole {
                shapes.keep(key, recycled, frame)
            } else {
                Some(recycled)
            };
            if let Some(recycled) = surplus {
                recycle_pool.push(recycled);
            }
            None
        });
        let recycle_pool = &mut self.recycle_pool;
        self.shapes
            .tick(frame, |recycled| recycle_pool.push(recycled));
        self.recycle_pool.tick(frame);
    }

    /// Drops every shaped buffer, recycling each; owed by `CosmicMeasure::load_font`.
    pub(super) fn drop_all(&mut self) {
        let recycle_pool = &mut self.recycle_pool;
        #[expect(
            clippy::iter_over_hash_type,
            reason = "each buffer returns to the pool alone, so the order changes nothing"
        )]
        for (_, entry) in self.entries.drain() {
            if let Some(recycled) = Recycled::of(entry.shaped) {
                recycle_pool.push(recycled);
            }
        }
        self.shapes.drain(|recycled| recycle_pool.push(recycled));
        self.expiry.clear();
    }

    pub(super) fn take_recycled(&mut self) -> Option<Recycled> {
        self.recycle_pool.pop()
    }

    /// Takes back allocations that never became an entry (the ellipsis probe's).
    pub(super) fn recycle(&mut self, recycled: Recycled) {
        self.recycle_pool.reserve_for(1);
        self.recycle_pool.push(recycled);
        self.reserve_for_expiry();
    }
}

/// LIFO pool fed by eviction; `Buffer::set_text` reuses its allocations.
///
/// Uncapped, as a buffer is built only when the pool is empty, so it never holds more than the
/// cache's peak; a lower cap would drop buffers the next drag frame builds again. It trims what
/// goes cold instead, as Go's `sync.Pool` drops a victim generation: buffers the pool never dipped
/// into over a [`POOL_TRIM_PERIOD_FRAMES`] period are surplus and go one per frame over the next,
/// so no frame frees a heap.
#[derive(Debug, Default)]
struct RecyclePool {
    buffers: Vec<Recycled>,
    /// The fewest buffers the pool held this period: that many sat untouched through it.
    low_water: usize,
    /// Surplus from the last period, not yet dropped.
    surplus: usize,
    period_ends: u64,
}

impl RecyclePool {
    /// Pool `recycled` in the room [`Self::reserve_for`] made, so an expiry allocates nothing.
    fn push(&mut self, recycled: Recycled) {
        debug_assert!(
            self.buffers.len() < self.buffers.capacity(),
            "the frame that shaped this buffer reserved its room in the pool",
        );
        self.buffers.push(recycled);
    }

    fn reserve_for(&mut self, count: usize) {
        self.buffers.reserve(count);
    }

    fn pop(&mut self) -> Option<Recycled> {
        let buffer = self.buffers.pop();
        self.low_water = self.low_water.min(self.buffers.len());
        buffer
    }

    /// Close the period once `frame` reaches its end, then drop one surplus buffer. Compared, not
    /// counted, as the frame clock can jump.
    fn tick(&mut self, frame: u64) {
        if frame >= self.period_ends {
            self.surplus = self.low_water;
            self.low_water = self.buffers.len();
            self.period_ends = frame + POOL_TRIM_PERIOD_FRAMES;
        }
        if self.surplus > 0 && self.pop().is_some() {
            self.surplus -= 1;
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use super::*;
    use crate::text::extent::TextExtent;

    impl ShapedBufferCache {
        pub fn kept_len(&self) -> usize {
            self.shapes.kept_len()
        }

        /// The run resident under `key`, whatever text it holds, for a test that watches
        /// residency.
        pub fn resident_run(&self, key: TextShapeKey) -> Option<ShapedRun<'_>> {
            self.entries.get(&key).map(|entry| entry.run())
        }

        pub const fn counts(&self) -> CacheCounts {
            *self.counters.get()
        }

        pub fn extent(&self, key: TextShapeKey) -> Option<TextExtent> {
            self.entries
                .get(&key)
                .map(|entry| entry.measured.extent.extent())
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use super::*;

    impl ShapedBufferCache {
        /// The shaped run of `text` under `key`, `None` when none is resident. Does not promote,
        /// unlike [`Self::hit`].
        pub fn shaped_run(&self, key: TextShapeKey, text: &str) -> Option<ShapedRun<'_>> {
            self.entries
                .get(&key)
                .filter(|entry| entry.holds(text))
                .map(CacheEntry::run)
        }

        pub fn entries_capacity(&self) -> usize {
            self.entries.capacity()
        }

        pub fn kept_capacity(&self) -> usize {
            self.shapes.kept_capacity()
        }

        pub fn recycle_pool_capacity(&self) -> usize {
            self.recycle_pool.buffers.capacity()
        }

        /// Outstanding expiry tickets. Grows by one per demote if a supplanted ticket
        /// re-files itself.
        pub fn pending_tickets(&self) -> usize {
            self.expiry.pending()
        }

        pub fn recycle_pool_len(&self) -> usize {
            self.recycle_pool.buffers.len()
        }
    }
}
