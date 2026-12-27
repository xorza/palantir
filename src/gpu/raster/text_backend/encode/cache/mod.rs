//! Where an encoded run is kept between frames, the arena its glyphs are packed into, and the hit
//! path that replays one.
//!
//! A replay must re-check every glyph's recorded pool handle: eviction hands its rectangle to
//! another raster, and a template with the old uv would draw that raster. A replay packs each `uv`
//! from where the pool holds the raster now, so a grow or a move needs no re-encode.

use crate::common::block_arena::BlockArena;
use crate::common::counters::TestOnly;
use crate::common::expiry_wheel::{ExpiryWheel, TicketSeq};
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;

use crate::common::span::Span;
use crate::gpu::atlas::AtlasPool;
use crate::gpu::atlas::atlas_handle::AtlasHandle;
use crate::gpu::pipeline::raster_pipeline::raster_quad::RasterQuad;
use crate::gpu::raster::raster_atlas;
use crate::gpu::raster::raster_pass::RasterPass;
use crate::gpu::raster::text_backend::encode::{EncodedKey, EncodedRunKey};
use crate::gpu::raster::text_backend::encoded_counters::EncodedCounts;
use crate::text::placed_glyph::GlyphRasterKey;
use crate::text::{RENDERED_RUN_KEEP_FRAMES, RENDERED_RUN_KEEP_SPREAD_MASK};
use glam::IVec2;

#[derive(Clone, Copy, Debug)]
struct EncodedEntry {
    span: Span,
    /// The run's source text, in [`EncodedCache::texts`], so a hit replays only for its own
    /// text: the key carries a hash of it, which two texts can share.
    text: Span,
    text_len: u32,
    last_use: u64,
    /// The row's ticket in [`EncodedCache::expiry`]: a row dropped as stale leaves its own behind,
    /// which fires under the key of the row encoded in its place and must not re-file.
    ticket_seq: TicketSeq,
}

/// Bytes of source text one [`TextChunk`] holds.
const CHUNK_BYTES: usize = 8;

/// Eight bytes of a cached run's source text, the slot its text is stored in.
#[derive(Clone, Copy, Debug)]
struct TextChunk([u8; CHUNK_BYTES]);

/// 64-byte blocks: most labels fit one.
type TextBlocks = BlockArena<TextChunk, 8>;

/// One glyph of a run's template, 20 bytes: where its quad sits from the run's pixel origin, and
/// its raster, from whose placement and list a replay builds the quad as a miss does, in the run's
/// color, the key's. Refused: the whole quad, 48 bytes, of which the placement's size, a clip that
/// is always none and the key's color are derived and the texel origin rewritten at every replay.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EncodedGlyph {
    pub(crate) offset: IVec2,
    /// The glyph's raster in the pool, whose generation an eviction moves, so a replay finds a
    /// stale template and where a live one sits now.
    pub(crate) handle: AtlasHandle,
}

/// Four slots of slack lets a run whose glyph count shifts by one land in the class its predecessor
/// freed; exact fit would mint a class per count.
type GlyphBlocks = BlockArena<EncodedGlyph, 4>;

/// Age-bounded cache of encoded runs over a [`BlockArena`]. Alloc-free after warmup. Why blocks
/// rather than compaction: [the arena's question](crate::common::block_arena).
#[derive(Debug)]
pub(crate) struct EncodedCache {
    map: FxHashMap<EncodedKey, EncodedEntry>,
    arena: GlyphBlocks,
    texts: TextBlocks,
    /// Where [`Self::settle`] chunks a run's text before storing it.
    text_scratch: Vec<TextChunk>,
    /// Where [`Self::stage`] accumulates a row's glyphs before its length is known, apart from the
    /// arena tail so the block is sized from the finished row (`block_class(span.len)` recovers
    /// capacity without storing it).
    pending: Vec<EncodedGlyph>,
    /// Which rows come due on which frame, so [`Self::sweep`] costs what expires ([`ExpiryWheel`]).
    expiry: ExpiryWheel<EncodedKey>,
    counters: TestOnly<EncodedCounts>,
}

impl Default for EncodedCache {
    fn default() -> Self {
        Self {
            map: FxHashMap::default(),
            arena: BlockArena::default(),
            texts: BlockArena::default(),
            text_scratch: Vec::new(),
            pending: Vec::new(),
            expiry: ExpiryWheel::with_keep(
                ENCODED_CACHE_KEEP_FRAMES + RENDERED_RUN_KEEP_SPREAD_MASK,
            ),
            counters: TestOnly::default(),
        }
    }
}

impl EncodedCache {
    /// Replay `run_key`'s template of `text` into `pass`, shifted to its origin, the row used at
    /// the shaper's `frame`. [`Replay::Missed`] means no live template of `text` and the caller owes a
    /// full encode, whose settle replaces a row another text left under the key. Each glyph stamps
    /// its raster in the pool, which keeps every raster this frame draws from eviction.
    pub(super) fn emit_cached(
        &mut self,
        pool: &mut AtlasPool,
        pass: &mut RasterPass<GlyphRasterKey>,
        run_key: &EncodedRunKey,
        text: &str,
        frame: u64,
    ) -> Replay {
        let Some(entry) = self.map.get_mut(&run_key.key) else {
            return Replay::Missed;
        };
        if !holds(&self.texts, entry, text) {
            return Replay::Missed;
        }
        let glyphs = &self.arena.slots[entry.span.range()];
        let color = run_key.color();
        // Each quad goes out as its raster is checked and stamped, where the raster sits now, not
        // where the run was encoded; a stale handle takes back the run's quads, and a stamp on a
        // raster of a run that turns out stale only keeps it a frame longer.
        let start = pass.instance_count();
        pass.reserve(glyphs.len());
        let mut stale = false;
        for glyph in glyphs {
            let Some(placement) = pool.stamp(glyph.handle) else {
                pass.truncate(start);
                stale = true;
                break;
            };
            pass.push(RasterQuad::placed(
                glyph.offset + run_key.pixel,
                placement,
                raster_atlas::content_of(glyph.handle.format),
                color,
            ));
        }
        if stale {
            self.drop_stale(&run_key.key);
            return Replay::Missed;
        }
        let resumed = entry.last_use + 1 < frame;
        entry.last_use = frame;
        if resumed {
            Replay::Resumed
        } else {
            Replay::Replayed
        }
    }

    /// Drop `key`'s row, one of whose rasters the pool evicted, so its template is dead: now, or a
    /// y-culled run would pay the failed lookup every frame. Its ticket stays in the wheel and
    /// fires on no row, or on a row of another ticket.
    fn drop_stale(&mut self, key: &EncodedKey) {
        if let Some(dead) = self.map.remove(key) {
            self.arena.release(dead.span);
            self.texts.release(dead.text);
        }
    }

    pub(super) fn start_row(&mut self) {
        debug_assert!(
            self.pending.is_empty(),
            "settle clears the pending row, so every encode starts empty",
        );
        self.counters.edit(|counts| counts.encodes += 1);
    }

    pub(super) fn stage(&mut self, glyph: EncodedGlyph) {
        self.pending.push(glyph);
    }

    /// Drop entries untouched for [`ENCODED_CACHE_KEEP_FRAMES`] frames and their key's spread,
    /// returning each block to its size class. The window is the constant, not an argument:
    /// [`Self::settle`] files tickets against it. Runs every frame for uniform cost; a `retain`
    /// would scale with the working set (~11 µs for 24k rows), while draining [`Self::expiry`] pays
    /// only for what came due.
    pub(super) fn sweep(&mut self, cur_frame: u64) {
        let map = &mut self.map;
        let arena = &mut self.arena;
        let texts = &mut self.texts;
        let probe = &mut self.counters;
        self.expiry.retire(cur_frame, |key, seq| {
            // Gone already: `emit_cached` drops a row whose slot was reused, leaving its ticket,
            // which fires on no row, or on the row encoded in its place, whose own ticket keeps it.
            // `get`, not `entry`, which reserves on a vacant key and could rehash the map on a
            // frame that encodes nothing.
            let row = map.get(&key).filter(|row| row.ticket_seq == seq)?;
            // A hit files no ticket; re-read the real `last_use` and re-file a live row.
            let dies_at = dies_at(&key, row.last_use);
            if dies_at > cur_frame {
                probe.edit(|counts| counts.refiles += 1);
                return Some(dies_at);
            }
            probe.edit(|counts| counts.expiries += 1);
            let dead = map.remove(&key).expect("read above");
            arena.release(dead.span);
            texts.release(dead.text);
            None
        });
    }

    /// Drop every encoded row. Owed by a font load: templates point at slots rasterized from the
    /// face resolved at encode time. The atlas needs no sweep; its keys carry cosmic's `font_id`,
    /// which fontdb never reuses.
    pub(super) fn clear(&mut self) {
        self.map.clear();
        self.arena.clear();
        self.texts.clear();
        self.expiry.clear();
    }

    /// Publish the glyphs [`Self::stage`] accumulated as `key`'s template when the encode was
    /// [`EncodeCoverage::Complete`], else drop them. `EncodedKey` carries neither bounds nor atlas
    /// occupancy, so a template with a hole would replay it forever; incomplete cases are transient
    /// (y-culled lines return; a full atlas clears). An incomplete encode leaves any existing row
    /// intact.
    pub(super) fn settle(
        &mut self,
        key: EncodedKey,
        text: &str,
        frame: u64,
        coverage: EncodeCoverage,
    ) {
        // Destructured so the row is held through `map.entry` while the arena is written.
        let Self {
            map,
            arena,
            texts,
            text_scratch,
            pending,
            expiry,
            ..
        } = self;
        if coverage == EncodeCoverage::Partial {
            pending.clear();
            return;
        }
        text_scratch.clear();
        text_scratch.extend(text.as_bytes().chunks(CHUNK_BYTES).map(|bytes| {
            let mut chunk = [0; CHUNK_BYTES];
            chunk[..bytes.len()].copy_from_slice(bytes);
            TextChunk(chunk)
        }));
        let text_len =
            u32::try_from(text.len()).expect("a run's text spans at most u32::MAX bytes");
        match map.entry(key) {
            // Release before allocating so a re-encode reclaims its own block, keeping a steady
            // gesture (a zoom or width drag re-encodes the same glyph count) from growing the
            // arena. `pending` is separate, so this aliases nothing. The outstanding ticket
            // re-files off the refreshed `last_use`.
            Entry::Occupied(mut row) => {
                arena.release(row.get().span);
                texts.release(row.get().text);
                let ticket_seq = row.get().ticket_seq;
                row.insert(EncodedEntry {
                    span: arena.store(pending),
                    text: texts.store(text_scratch),
                    text_len,
                    last_use: frame,
                    ticket_seq,
                });
            }
            // A new row owes the wheel its first ticket; this is the only place one is filed.
            Entry::Vacant(slot) => {
                slot.insert(EncodedEntry {
                    span: arena.store(pending),
                    text: texts.store(text_scratch),
                    text_len,
                    last_use: frame,
                    ticket_seq: expiry.schedule(key, dies_at(&key, frame)),
                });
            }
        }
        pending.clear();
    }
}

/// Whether `entry` was encoded from `text`, by its bytes.
fn holds(texts: &TextBlocks, entry: &EncodedEntry, text: &str) -> bool {
    entry.text_len as usize == text.len()
        && texts.slots[entry.text.range()]
            .iter()
            .zip(text.as_bytes().chunks(CHUNK_BYTES))
            .all(|(chunk, bytes)| chunk.0[..bytes.len()] == *bytes)
}

/// What [`EncodedCache::emit_cached`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Replay {
    /// No live template: the run is to be encoded.
    Missed,
    Replayed,
    /// Replayed, and not used in the frame before this one: a gap in which the run's shaped buffer
    /// may have been filed anew, which nothing has marked painted.
    Resumed,
}

/// Whether an encode placed every glyph of its run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EncodeCoverage {
    Complete,
    /// A y-culled line or a full atlas left a hole.
    Partial,
}

/// Frames an unused [`EncodedCache`] entry survives, and its key's
/// [spread](RENDERED_RUN_KEEP_SPREAD_MASK) more, before
/// [`TextEncoder::end_frame`](super::encoder::TextEncoder::end_frame) sweeps it.
///
/// # Why this is below [`crate::text::RENDERED_RUN_KEEP_FRAMES`]
///
/// `EncodedKey` folds `scale_q`, and its text key the wrap width, so a zoom or width drag mints a
/// never-reused key per run per frame, each living the full span: `runs × (KEEP + 1)` entries
/// (~27 MB at the shaped-buffer ceiling's 120) on an arena that never shrinks. 30 frames is half a
/// second at 60 Hz; the cost is a shaper walk (the buffer is still resident) for a run untouched
/// 0.5–2 s that returns, the gain a 4x smaller population. A demotion signal would be better; this
/// is the cheap lever.
pub(crate) const ENCODED_CACHE_KEEP_FRAMES: u64 = 30;

/// The frame after `last_use` on which `key`'s row is first dead: past the window and the share
/// of the spread its buffer has too, as runs first shown on one frame would come due together
/// every window for as long as they show.
const fn dies_at(key: &EncodedKey, last_use: u64) -> u64 {
    last_use + ENCODED_CACHE_KEEP_FRAMES + key.text.keep_spread() + 1
}

/// A buffer no widget shows any more must outlive the encoded entry that asks for it; crossing the
/// constants silently costs a reshape per miss. A run on screen needs no window, as its reuse row
/// holds the buffer. Both windows add one key's spread, so the floors decide.
const _: () = assert!(
    ENCODED_CACHE_KEEP_FRAMES <= RENDERED_RUN_KEEP_FRAMES,
    "the shaped-buffer window must cover the encoded-run window",
);

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use super::*;
    use crate::common::generational_slab::SlabKey;
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::text::key::TextShapeKey;

    /// Churn harness: `runs` rows re-keyed every frame, as a zoom (fresh `scale_q`) or resize drag
    /// (fresh `max_w_q`) does. Not modeled on `x_bin`: a pan cycles its 4 values and re-hits.
    #[derive(Debug, Default)]
    pub(crate) struct ChurnBench {
        pub(super) cache: EncodedCache,
        frame: u64,
        runs: u32,
        glyphs_per_row: u32,
    }

    impl ChurnBench {
        pub(crate) fn new(runs: u32, glyphs_per_row: u32) -> Self {
            Self {
                cache: EncodedCache::default(),
                frame: 0,
                runs,
                glyphs_per_row,
            }
        }

        /// One gesture frame: every run mints a never-reused key and encodes; the sweep runs.
        /// Returns the resident row count.
        pub(crate) fn churn_frame(&mut self) -> usize {
            self.frame += 1;
            for run in 0..self.runs {
                for glyph in 0..self.glyphs_per_row {
                    self.cache.stage(EncodedGlyph {
                        offset: IVec2::new(glyph as i32, run as i32),
                        handle: AtlasHandle {
                            format: AtlasFormat::R8,
                            key: SlabKey {
                                idx: glyph,
                                generation: 1,
                            },
                        },
                    });
                }
                // A rung of its own for each run of each frame: a key never reused.
                let key = EncodedKey {
                    text: TextShapeKey::fixture(),
                    scale_q: self.frame as u32 * self.runs + run,
                    x_bin: 0,
                };
                self.cache
                    .settle(key, BENCH_TEXT, self.frame, EncodeCoverage::Complete);
            }
            self.cache.sweep(self.frame);
            self.cache.map.len()
        }

        pub(crate) const fn arena_len(&self) -> usize {
            self.cache.arena.slots.len()
        }
    }

    /// The text every bench row was encoded from: one label's worth, one text block.
    const BENCH_TEXT: &str = "Encoded label";

    /// Sweep harness for the `encoded_cache_sweep` benchmark: `rows` live rows of
    /// `glyphs_per_row`.
    #[derive(Debug, Default)]
    pub(crate) struct SweepBench {
        cache: EncodedCache,
        frame: u64,
    }

    impl SweepBench {
        /// Build one row per frame so expiry tickets land on distinct buckets.
        pub(crate) fn new(rows: u32, glyphs_per_row: u32) -> Self {
            let mut cache = EncodedCache::default();
            let mut frame = 0;
            for row in 0..rows {
                frame += 1;
                for glyph in 0..glyphs_per_row {
                    cache.stage(EncodedGlyph {
                        offset: IVec2::new(glyph as i32, row as i32),
                        handle: AtlasHandle {
                            format: AtlasFormat::R8,
                            key: SlabKey {
                                idx: glyph,
                                generation: 1,
                            },
                        },
                    });
                }
                // Through `settle`: it files the ticket and reserves the block.
                let key = EncodedKey {
                    text: TextShapeKey::fixture(),
                    scale_q: row,
                    x_bin: 0,
                };
                cache.settle(key, BENCH_TEXT, frame, EncodeCoverage::Complete);
                // Park `last_use` beyond any frame the bench reaches: rows never expire and every
                // fired ticket re-files, the steady-state load.
                cache
                    .map
                    .get_mut(&key)
                    .expect("settle just inserted this row")
                    .last_use = u64::MAX / 2;
                // Keep the wheel's clock in step with the inserts, or far tickets clamp together.
                cache.sweep(frame);
            }
            Self { cache, frame }
        }

        /// One steady-state `end_frame` sweep: the clock advances, a few tickets re-file, nothing
        /// expires. The frame must advance per call; a repeat is a no-op under a deadline wheel.
        /// Returns the surviving row count.
        pub(crate) fn sweep_steady(&mut self) -> usize {
            self.frame += 1;
            self.cache.sweep(self.frame);
            self.cache.map.len()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use super::*;

    /// What a unit test outside this module may ask a live cache.
    impl EncodedCache {
        pub(crate) fn rows(&self) -> usize {
            self.map.len()
        }

        pub(crate) fn arena_len(&self) -> usize {
            self.arena.slots.len()
        }

        pub(crate) fn resident_rows(&self) -> impl Iterator<Item = (EncodedKey, Span)> + '_ {
            self.map.iter().map(|(&key, entry)| (key, entry.span))
        }

        pub(crate) fn span_of(&self, key: &EncodedKey) -> Option<Span> {
            self.map.get(key).map(|entry| entry.span)
        }

        pub(crate) fn templates(&self, span: Span) -> &[EncodedGlyph] {
            &self.arena.slots[span.range()]
        }
    }
}

#[cfg(test)]
mod tests;
