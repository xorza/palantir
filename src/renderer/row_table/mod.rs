//! The gradient row table, its CPU half. Bakes stop sequences into LUT rows shared across linear,
//! radial and conic gradients; the shader derives `t` per fragment. See [`bake::row`] and
//! [`RowTable::register`].
//!
//! Each row is 256 [`RgbaF16`] texels (2048 bytes), **premultiplied linear-RGB**, uploaded to an
//! `Rgba16Float` texture with no auto-decode. Premultiplied so the sampler blends the way the
//! stops do (see [`crate::primitives::brush`]); the shader makes the sample straight before
//! multiplying by the fill color.
//!
//! f16, not u8: a dark stop linearizes tiny (`#1a1a2e`'s red ≈ 3/255), so an 8-bit linear row
//! would band `#1a1a2e → #4c5cdb` into ~16 steps. See `dark_gradient_row_has_no_banding`.
//!
//! Stops are sRGB bytes; `bake::row` decodes each to linear once per row.
//!
//! - [`Interpolation::Linear`](crate::primitives::brush::gradient::Interpolation::Linear):
//!   physically linear blend; dips at the midpoint of saturated complementary pairs.
//! - [`Interpolation::Oklab`](crate::primitives::brush::gradient::Interpolation::Oklab):
//!   stops converted to Oklab once. Perceptually uniform; the CSS Color 4 default.

use crate::common::clock_sweep::{
    AGE_EVICTIONS_MAX, AGE_SCAN_MAX, ClockSweep, GRACE_FRAMES, Verdict,
};
use crate::common::counters::BenchOnly;
use crate::common::expiry_window::EXPIRY_FRAMES;
use crate::common::hash::Hasher;
use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::renderer::row_table::bake::LutRowTexels;
use crate::renderer::row_table::counters::RowTableCounts;
use crate::renderer::row_table::dirty_rows::DirtyRows;
use crate::renderer::row_table::lut_row::LutRow;
use hashbrown::HashTable;
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;

pub(crate) mod bake;
#[cfg(feature = "internals")]
pub(crate) mod bench;
mod counters;
mod dirty_rows;
pub(crate) mod lut_row;

/// Rows a table starts with and the smallest rung a shrink lands on: 32 KiB, room for the
/// fallback and 15 ramps.
const FIRST_ROWS: u32 = 16;

/// Rows a table grows to before it evicts, and under which it never ages, as a page list evicts
/// past its soft budget.
pub(crate) const SOFT_ROWS: u32 = 256;

/// Growth ceiling of a table no device holds: wgpu's downlevel `max_texture_dimension_2d` floor.
const DEFAULT_MAX_ROWS: u32 = 2048;

/// Policy ceiling on rows, below the device's `max_texture_dimension_2d`: one pathological frame
/// takes the texture to 8 MiB (4096 rows × 2 KiB). Past it [`LutRow::FALLBACK`] paints magenta.
const MAX_ROWS: u32 = 4096;

/// Clean rows a flush folds into the run around them rather than start another copy. A folded row
/// is baked again and staged, 0.9 to 12.7 µs on the bench hosts, against a copy's 4.6 to 45 µs, so
/// folding pays up to a gap of 0.9 to 7.2 rows by host and interpolation. 3 holds the worst a gap
/// loses on any host lowest, about 20 µs
/// (`docs/research/2026-11-12-atlas-pool-measurements.md`, "The gradient flush").
const MERGE_GAP_ROWS: u32 = 3;

/// What a table is made with: the rows it starts at and shrinks by, the rows it grows to before it
/// evicts, and the rows it never passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowTableConfig {
    pub(crate) first_rows: u32,
    pub(crate) soft_rows: u32,
    pub(crate) max_rows: u32,
}

impl RowTableConfig {
    /// A device's config for largest texture edge `device_edge` (one LUT row per texture row): the
    /// ceiling is the edge clamped to [`MAX_ROWS`] and raised to the soft rows.
    pub(crate) fn of_device(device_edge: u32) -> Self {
        Self {
            first_rows: FIRST_ROWS,
            soft_rows: SOFT_ROWS,
            max_rows: device_edge.clamp(SOFT_ROWS, MAX_ROWS),
        }
    }

    /// The smallest rung `first_rows << k` that holds twice `rows` rows, so a shrink lands at half
    /// full or under, as a `Vec` halves.
    const fn rung(self, rows: u32) -> u32 {
        let mut rung = self.first_rows;
        while rung < 2 * rows {
            rung *= 2;
        }
        rung
    }
}

/// A row a ramp holds: its ramp, its hash (so the index rehashes with no second hash of the
/// ramp), and the display frame a build last registered it in.
#[derive(Clone, Copy, Debug)]
struct Row {
    ramp: ColorRamp,
    hash: u64,
    last_use: u64,
}

/// The pool's row table (`src/gpu/AGENTS.md`, Atlases): a ramp to row-id map, whose rows the
/// backend's texture bakes at each flush. Every window's build registers in the one table the
/// device's pool owns. No CPU mirror of the texture: a flush bakes each row of its runs again
/// from its ramp, which the bake's determinism makes the same bytes.
///
/// Row 0 is the magenta fallback and never evicted; the held rows are `1..=len`. A registration
/// takes, in order: its row where the ramp holds one; a free row; under the soft rows, a doubled
/// table's; the row of a ramp no frame drew in the grace, as the page lists' clock finds it; a
/// doubled table's up to the ceiling; else [`LutRow::FALLBACK`]. Above the soft rows, each display
/// frame's [decay](Self::decay) takes rows idle past an expiry window and drops the capacity once
/// a quarter or less is held.
///
/// The index is separate from the rows because an open-addressed table can't survive eviction: a
/// victim is chosen by age, so keys land away from their home slot and a miss turns O(capacity).
#[derive(Debug)]
pub(crate) struct RowTable {
    /// The rows that hold a ramp, found by the ramp each [`Row`] holds, stored once. Refused: a
    /// map from ramp to row beside the rows, which held each resident ramp twice, about 42 B each.
    index: HashTable<u32>,
    /// Row `id`'s at `id - 1`: the held rows, a prefix of the table.
    rows: Vec<Row>,
    /// Rows the table holds, row 0 among them: the height the backend's texture matches.
    capacity: u32,
    config: RowTableConfig,
    /// The display frame the builds register in; only moves on.
    frame: u64,
    /// Where the clock resumes, over [`Self::rows`].
    hand: u32,
    /// Where the decay's age-out resumes, over [`Self::rows`].
    age_hand: u32,
    /// The display frame a whole turn of the clock found nothing evictable in: within a frame no
    /// row turns evictable.
    dry_frame: Option<u64>,
    /// How each registration resolved; zero-sized in a shipping build.
    counters: BenchOnly<RowTableCounts>,
    /// Rows changed since the last `flush`, uploaded as runs that fold in a gap up to
    /// [`MERGE_GAP_ROWS`].
    dirty: DirtyRows,
}

/// What a flush owes the backend's texture: its height, and the dirty rows as sorted runs, one copy
/// each, baked from the table's ramps as they are staged.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FlushedRows<'a> {
    runs: &'a [Range<u32>],
    rows: &'a [Row],
    /// The table's row count. The backend remakes its texture where it differs, copying the rows
    /// both hold on the GPU, as held rows keep their ids.
    pub(crate) capacity: u32,
}

impl FlushedRows<'_> {
    /// The dirty runs, sorted, each folding in a gap up to [`MERGE_GAP_ROWS`].
    pub(crate) const fn runs(&self) -> &[Range<u32>] {
        self.runs
    }

    /// Bake row `id`, one of [`Self::runs`]', into `out`: row 0 bright magenta (sRGB `#ff00ff`),
    /// any other its ramp. A run's rows are held, as a run folds in only rows between dirty ones.
    pub(crate) fn bake(&self, id: u32, out: &mut LutRowTexels) {
        if id == 0 {
            // Linear (1, 0, 1, 1); the sRGB framebuffer encodes it to `#ff00ff`.
            out.fill(RgbaF16::new(1.0, 0.0, 1.0, 1.0));
        } else {
            bake::row(&self.rows[row_idx(id)].ramp, out);
        }
    }
}

/// A table no device holds, capped at [`DEFAULT_MAX_ROWS`].
impl Default for RowTable {
    fn default() -> Self {
        Self::new(RowTableConfig::of_device(DEFAULT_MAX_ROWS))
    }
}

impl RowTable {
    /// An empty table `config` sets, at display frame 0.
    ///
    /// # Panics
    ///
    /// If `config` starts below two rows (row 0 and one a ramp can hold) or its rows do not rise
    /// from the first through the soft to the ceiling.
    pub(crate) fn new(config: RowTableConfig) -> Self {
        assert!(config.first_rows >= 2, "a table holds a row past row 0");
        assert!(config.first_rows <= config.soft_rows);
        assert!(config.soft_rows <= config.max_rows);
        let mut table = Self {
            index: HashTable::new(),
            rows: Vec::new(),
            capacity: 0,
            config,
            frame: 0,
            hand: 0,
            age_hand: 0,
            dry_frame: None,
            counters: BenchOnly::default(),
            dirty: DirtyRows::default(),
        };
        table.resize(config.first_rows);
        // Other rows start zero on the GPU, so uploading only row 0 is exact.
        table.dirty.mark(0);
        table
    }

    pub(crate) const fn capacity(&self) -> u32 {
        self.capacity
    }

    pub(crate) const fn frame(&self) -> u64 {
        self.frame
    }

    /// Register from display frame `frame` on, or stay where a build moved the table ahead: a build
    /// whose submit was dropped leaves the table a frame ahead, which only holds rows longer.
    pub(crate) fn advance_to(&mut self, frame: u64) {
        self.frame = self.frame.max(frame);
    }

    /// The row for `ramp` in this display frame, baked by the next flush where new; gradients with
    /// the same ramp share a row. [`LutRow::FALLBACK`] where every row was drawn within the grace
    /// and the table is at its ceiling.
    pub(crate) fn register(&mut self, ramp: &ColorRamp) -> LutRow {
        self.counters.edit(|counts| counts.registrations += 1);
        let hash = ramp_hash(ramp);
        let rows = &self.rows;
        if let Some(&id) = self.index.find(hash, |&id| rows[row_idx(id)].ramp == *ramp) {
            self.counters.edit(|counts| counts.hits += 1);
            self.rows[row_idx(id)].last_use = self.frame;
            return LutRow(id);
        }
        let row = Row {
            ramp: *ramp,
            hash,
            last_use: self.frame,
        };
        loop {
            if self.held() + 1 < self.capacity {
                self.rows.push(row);
                return self.claim(self.held());
            }
            if self.capacity < self.config.soft_rows && self.grow(self.config.soft_rows) {
                continue;
            }
            if let Some(id) = self.victim() {
                let evicted = std::mem::replace(&mut self.rows[row_idx(id)], row);
                self.index
                    .find_entry(evicted.hash, |&held| held == id)
                    .expect("an evicted row is indexed")
                    .remove();
                self.counters.edit(|counts| counts.evictions += 1);
                return self.claim(id);
            }
            if self.grow(self.config.max_rows) {
                continue;
            }
            self.counters.edit(|counts| counts.fallbacks += 1);
            return LutRow::FALLBACK;
        }
    }

    /// The rows that hold a ramp.
    fn held(&self) -> u32 {
        u32::try_from(self.rows.len()).expect("a table's rows are counted in u32")
    }

    /// Index row `id`, which now holds its ramp, and mark it for the next flush.
    fn claim(&mut self, id: u32) -> LutRow {
        debug_assert_ne!(id, 0, "row 0 is the permanent magenta fallback");
        self.counters.edit(|counts| counts.bakes += 1);
        let hash = self.rows[row_idx(id)].hash;
        self.index.insert_unique(hash, id, row_hash(&self.rows));
        self.dirty.mark(id);
        LutRow(id)
    }

    /// The row of a ramp no frame drew in the grace, by the clock from where it last stopped;
    /// `None`, latched for the frame, where every row was drawn in it.
    fn victim(&mut self) -> Option<u32> {
        if self.dry_frame == Some(self.frame) {
            return None;
        }
        let (rows, frame) = (&self.rows, self.frame);
        let sweep = ClockSweep::over(rows.len(), self.hand, |idx| {
            if rows[idx].last_use + GRACE_FRAMES < frame {
                Verdict::Take
            } else {
                Verdict::Skip
            }
        });
        self.hand = sweep.hand;
        if sweep.victim.is_none() {
            self.dry_frame = Some(frame);
        }
        sweep.victim.map(|idx| idx + 1)
    }

    /// Double the rows, up to `limit`, reporting whether the table grew. Resident rows keep their
    /// ids and the backend copies them into its taller texture, so growth uploads nothing.
    fn grow(&mut self, limit: u32) -> bool {
        let grown = self.capacity.saturating_mul(2).min(limit);
        if grown <= self.capacity {
            return false;
        }
        self.resize(grown);
        self.counters.edit(|counts| counts.growths += 1);
        true
    }

    /// Hold `to` rows, every held row among them; the index's room and the dirty rows follow.
    fn resize(&mut self, to: u32) {
        debug_assert!(self.held() < to, "a table holds its rows and row 0");
        self.capacity = to;
        // Room for two entries a row, so the index never grows inside a registration: at half
        // full or under, hashbrown rehashes in place when tombstones fill it, with no allocation.
        let room = 2 * to as usize;
        let hasher = row_hash(&self.rows);
        if room > self.index.capacity() {
            self.index.reserve(room - self.index.len(), hasher);
        } else {
            self.index.shrink_to(room, hasher);
        }
        self.dirty.resize(to);
    }

    /// Return what the table holds past its need, at the end of the display frame's first submit,
    /// as the page lists decay. Above the soft rows, rows no frame drew in an expiry window leave
    /// (at most [`AGE_EVICTIONS_MAX`] moves, [`AGE_SCAN_MAX`] walked), and with a quarter or less
    /// held the capacity drops to the smallest rung that holds twice the rows. Refused: a halving
    /// that renumbered every live row and baked them all in one frame, up to 1023 bakes and 2 MiB
    /// staged.
    pub(crate) fn decay(&mut self) {
        if self.capacity <= self.config.soft_rows {
            return;
        }
        let mut moves = 0;
        let mut walked = 0;
        let walk = self.rows.len().min(AGE_SCAN_MAX);
        while walked < walk && moves < AGE_EVICTIONS_MAX && !self.rows.is_empty() {
            walked += 1;
            let idx = self.age_hand as usize % self.rows.len();
            if self.rows[idx].last_use + EXPIRY_FRAMES < self.frame {
                // The hand stays, on the row moved into the place.
                moves += u32::from(self.expire(idx));
            } else {
                self.age_hand = u32::try_from(idx + 1).expect("a table's rows are counted in u32");
            }
        }
        if 4 * (self.held() + 1) <= self.capacity {
            self.shrink();
        }
    }

    /// Give back all the table can at once, as the system runs short of memory: every row this
    /// display frame did not draw leaves with no bound on moves, and the capacity and the rows'
    /// and index's memory shrink to their need.
    pub(crate) fn purge(&mut self) {
        let mut idx = 0;
        while idx < self.rows.len() {
            if self.rows[idx].last_use < self.frame {
                self.expire(idx);
            } else {
                idx += 1;
            }
        }
        self.shrink();
        self.rows.shrink_to_fit();
        self.dirty.shrink_to_fit();
    }

    /// Take row `idx + 1` out, the last row moving into its place, dirty there; its old place goes
    /// clean. Whether a row moved.
    fn expire(&mut self, idx: usize) -> bool {
        let id = u32::try_from(idx + 1).expect("a table's rows are counted in u32");
        let gone = self.rows.swap_remove(idx);
        self.index
            .find_entry(gone.hash, |&held| held == id)
            .expect("a held row is indexed")
            .remove();
        self.counters.edit(|counts| counts.expiries += 1);
        let last = self.held() + 1;
        self.dirty.clear(last);
        let Some(moved) = self.rows.get(idx) else {
            return false;
        };
        *self
            .index
            .find_mut(moved.hash, |&held| held == last)
            .expect("a held row is indexed") = id;
        self.dirty.mark(id);
        self.counters.edit(|counts| counts.moves += 1);
        true
    }

    /// Drop the capacity to the smallest rung that holds twice the rows, where that is smaller.
    fn shrink(&mut self) {
        let rung = self.config.rung(self.held() + 1);
        if rung < self.capacity {
            self.resize(rung);
            self.counters.edit(|counts| counts.shrinks += 1);
        }
    }

    /// The rows the backend's texture owes, which clears them: its height and the dirty runs.
    pub(crate) fn flush(&mut self) -> FlushedRows<'_> {
        let Self {
            dirty,
            counters,
            rows,
            capacity,
            ..
        } = self;
        let runs = dirty.take_runs(MERGE_GAP_ROWS);
        let uploaded: u32 = runs.iter().map(|run| run.end - run.start).sum();
        counters.edit(|counts| counts.rows_uploaded += uploaded);
        FlushedRows {
            runs,
            rows,
            capacity: *capacity,
        }
    }
}

/// Where row `id`'s [`Row`] sits in [`RowTable::rows`].
const fn row_idx(id: u32) -> usize {
    id as usize - 1
}

/// The index's hash of `ramp`.
fn ramp_hash(ramp: &ColorRamp) -> u64 {
    let mut hasher = Hasher::new();
    ramp.hash(&mut hasher);
    hasher.finish()
}

/// The hash of an indexed row, which `rows` holds for it, as the table rehashes.
fn row_hash(rows: &[Row]) -> impl Fn(&u32) -> u64 {
    |&id| rows[row_idx(id)].hash
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::renderer::row_table::RowTable;

    impl RowTable {
        /// The rows that hold a ramp, row 0's fallback among them.
        pub(crate) fn live_rows(&self) -> u32 {
            self.held() + 1
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::brush::gradient::Gradient;
    use crate::primitives::brush::gradient::color_ramp::ColorRamp;
    use crate::primitives::color::RgbaF32;
    use crate::primitives::color::rgba_f16::RgbaF16;
    use crate::primitives::color::srgba_u8::SrgbaU8;
    use crate::renderer::row_table::bake::{self, LutRowTexels};
    use crate::renderer::row_table::{RowTable, RowTableConfig};

    impl RowTable {
        pub(crate) const fn max_rows(&self) -> u32 {
            self.config.max_rows
        }

        /// `register` calls so far, accumulated for the table's life; read a delta.
        pub(crate) fn registrations(&self) -> u32 {
            self.counters.get().registrations
        }
    }

    /// Row 0's texel: linear (1, 0, 1, 1), which the sRGB framebuffer encodes to `#ff00ff`.
    pub(crate) fn magenta() -> RgbaF16 {
        RgbaF16::new(1.0, 0.0, 1.0, 1.0)
    }

    /// A gradient whose stops are distinct for every `i` below 2^24 (`i`'s three low bytes are the
    /// first stop's color). Only the ramp keys a row, so varying geometry would silently reuse one.
    pub(crate) fn distinct_gradient(i: u32) -> Gradient {
        assert!(i < 1 << 24, "{i} does not fit three color bytes");
        let [r, g, b, _] = i.to_le_bytes();
        Gradient::horizontal([
            SrgbaU8::rgb(r, g, b).into(),
            RgbaF32::new(0.0, 1.0, 0.0, 1.0),
        ])
    }

    /// [`distinct_gradient`]'s ramp.
    pub(crate) fn ramp(i: u32) -> ColorRamp {
        distinct_gradient(i).ramp
    }

    /// `ramp`'s row, as a flush bakes it.
    pub(crate) fn baked(ramp: &ColorRamp) -> LutRowTexels {
        let mut row = [RgbaF16::TRANSPARENT; bake::LUT_ROW_TEXELS];
        bake::row(ramp, &mut row);
        row
    }

    pub(crate) fn table(first: u32, soft: u32, max: u32) -> RowTable {
        RowTable::new(RowTableConfig {
            first_rows: first,
            soft_rows: soft,
            max_rows: max,
        })
    }
}

#[cfg(test)]
mod tests;
