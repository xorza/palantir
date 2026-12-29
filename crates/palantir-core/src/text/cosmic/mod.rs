//! Real text shaping via [`cosmic_text`]. Caches one shaped `Buffer` per [`TextShapeKey`], so
//! steady-state measurement is a lookup with no reshape or allocation; residency belongs to
//! [`shaped_buffer_cache`]. Render code never sees cosmic types:
//! [`CosmicMeasure::extract_glyphs`] and [`CosmicMeasure::rasterize_glyph`] return
//! palantir-native placements and bitmaps.

use crate::primitives::math::libm_ext::Libm as _;
use crate::primitives::math::num::F32Px;
use crate::primitives::paint::raster_image::RasterOutcome;
use crate::text::cosmic::cache_entry::{CachedExtent, Measured};
use crate::text::cosmic::cluster_glyph::ClusterGlyph;
use crate::text::cosmic::ellipsis_memo::EllipsisMemo;
use crate::text::cosmic::geometry::{SegmentScratch, ShapedGeometry, first_line_right};
use crate::text::cosmic::glyph_face::GlyphFace;
use crate::text::cosmic::glyph_ink::GlyphInk;
use crate::text::cosmic::glyph_raster::{GlyphRaster, GlyphRequest};
use crate::text::cosmic::recycled::Recycled;
use crate::text::cosmic::shaped_buffer_cache::{ShapedBufferCache, ShapedRun};
use crate::text::cosmic::stem_darkening::StemDarkening;
use crate::text::cosmic::text_cut::{CutSuffix, TextCut};
use crate::text::error::FontLoadError;
use crate::text::extent::TextExtent;
use crate::text::family_keys::{FamilyKey, FamilyKeys};
use crate::text::font_family::FontFamily;
use crate::text::font_scope::FontScope;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::hard_lines::{hard_lines, is_hard_break};
use crate::text::key::{LineAlign, TextShapeKey};
use crate::text::placed_glyph::{GlyphRasterKey, PlacedGlyph};
use crate::text::raster_edge_max::RasterEdgeMax;
use crate::text::request::TextShapeRequest;
use crate::text::root::TextRoot;
use crate::text::run_placement::RunPlacement;
use crate::text::subpixel_origin::SubpixelOrigin;
use crate::text::wrap::{LineFit, WrapFloor};
use cosmic_text::{
    Align as CosmicAlign, Attrs, AttrsList, Buffer, BufferLine, CacheKeyFlags, Family, FontSystem,
    LineEnding, Metrics, Scroll, Shaping, Style, Weight, Wrap, fontdb,
};
use glam::{IVec2, Vec2};
use skrifa::GlyphId;
use std::borrow::Cow;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;
use tinyvec::ArrayVec;

mod axis_range;
mod bitmap_raster;
mod cache_entry;
pub(super) mod cluster_glyph;
pub(super) mod counters;
mod coverage_raster;
mod ellipsis_memo;
mod geometry;
mod glyph_face;
mod glyph_ink;
mod glyph_outline;
mod glyph_raster;
mod recycled;
mod shape_store;
pub(super) mod shaped_buffer_cache;
mod stem_darkening;
pub(crate) mod text_cut;

const ELLIPSIS_MEMO_SLOTS: usize = 4;

/// The cosmic face one key shapes at; inverts [`TextShapeKey::unbounded`]'s fold in one place.
const fn metrics_of(key: TextShapeKey) -> Metrics {
    Metrics::new(key.font_size(), key.line_height())
}

/// The attributes a resolved family shapes under, shared by startup warm-up and the per-shape
/// path. Fake italic is cosmic's (`override_fake_italic` sets `CacheKeyFlags::FAKE_ITALIC`,
/// part of the glyph cache key, so the atlas keeps slanted rasters apart).
const fn attrs_named(name: &str, weight: FontWeight, style: FontSlant) -> Attrs<'_> {
    // Skip TrueType hinting: skrifa's hint VM dominated zoom-frame CPU time and the difference is
    // imperceptible.
    let base = Attrs::new()
        .cache_key_flags(CacheKeyFlags::DISABLE_HINTING)
        .family(Family::Name(name))
        .weight(Weight(weight.get()));
    match style {
        FontSlant::Normal => base,
        FontSlant::Italic => base.style(Style::Italic),
    }
}

/// Whether any face in `db` answers to `name`; a scan, since `Database::query` allocates. The
/// caller memoizes.
fn family_present(db: &fontdb::Database, name: &str) -> bool {
    db.faces()
        .any(|face| face.families.iter().any(|(known, _)| known == name))
}

/// Lays out again, breaking at any glyph, each line cosmic lost text of. Its word wrap drops the
/// start of a word wider than the wrap that runs against its paragraph, where another word of that
/// direction is on the row before it, and leaves a row without glyphs in its place (0.19.0,
/// `ShapeLine::layout_to_buffer`: the incongruent branch ends the word's range at `i`, not
/// `i + 1`). A break inside another word of such a line is the price of showing all of it.
fn rewrap_lost_text(buffer: &mut Buffer, font_system: &mut FontSystem) {
    let font_size = buffer.metrics().font_size;
    let (width, _) = buffer.size();
    let (ellipsize, mono_width) = (buffer.ellipsize(), buffer.monospace_width());
    let (tab_width, hinting) = (buffer.tab_width(), buffer.hinting());
    for line in &mut buffer.lines {
        let lost = !line.text().is_empty()
            && line
                .layout_opt()
                .is_some_and(|rows| rows.iter().any(|row| row.glyphs.is_empty()));
        if lost {
            line.reset_layout();
            line.layout(
                font_system,
                font_size,
                width,
                Wrap::Glyph,
                ellipsize,
                mono_width,
                tab_width,
                hinting,
            );
        }
    }
}

/// Builds the match keys for `families` at the weights and styles themes ask for; cosmic
/// otherwise pays O(faces) on the frame that first draws a face (see [`FontScope::build`]).
/// Takes families, not the interned table, which holds every name on the machine. The default
/// attributes are those cosmic shapes the ellipsis of every line in.
pub(crate) fn warm_matches(font_system: &mut FontSystem, families: &[FontFamily]) {
    font_system.get_font_matches(&Attrs::new());
    for &family in families {
        let present = family_present(font_system.db(), family.name());
        let face = shaping_family(family, present);
        for weight in [FontWeight::REGULAR, FontWeight::BOLD] {
            for style in [FontSlant::Normal, FontSlant::Italic] {
                font_system.get_font_matches(&attrs_named(face.name(), weight, style));
            }
        }
    }
}

/// Whether a face answers to a family. Three states, not `Option<bool>`: the third is "not asked
/// yet".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FamilyResolution {
    #[default]
    Unasked,
    Present,
    Missing,
}

/// The family a request shapes in: itself if a face answers, else [`FontFamily::SANS`]. Never
/// cosmic's platform fallback, which would make a missing family look like whatever is installed.
const fn shaping_family(family: FontFamily, present: bool) -> FontFamily {
    if present { family } else { FontFamily::SANS }
}

/// Map a stored align to cosmic's per-line align. `Auto` maps to `None`; `Justified` and `End` are
/// not surfaced.
const fn cosmic_align(align: LineAlign) -> Option<CosmicAlign> {
    match align {
        LineAlign::Auto => None,
        LineAlign::Left => Some(CosmicAlign::Left),
        LineAlign::Center => Some(CosmicAlign::Center),
        LineAlign::Right => Some(CosmicAlign::Right),
    }
}

/// How far a line drawn past the clip may be off its exact ink, in physical px: half a pixel each
/// for the baseline, the origin and a mark's offset rounded to a row, and under one for the raster
/// rounded outward, 2.5 in all, up to a whole pixel.
const CULL_SLACK_PX: f32 = 3.0;

/// The angle a synthetic italic leans by, rasterized and measured alike; cosmic's own.
const FAKE_ITALIC_SKEW_DEGREES: f32 = 14.0;

/// Real-shaping text measurer: owns a [`FontSystem`] per [`FontScope`] and the shaped-buffer cache.
pub(super) struct CosmicMeasure {
    font_system: FontSystem,
    /// The families this measurer's keys name, shared with every record store.
    families: FamilyKeys,
    /// Whether a face answers to each family, filled on demand (see [`Self::has_key`]).
    /// [`shaping_family`] derives the shaping face from it so they cannot disagree.
    resolved: Vec<FamilyResolution>,
    glyph_raster: GlyphRaster,
    /// Which buffers are resident and for how long; also owns the shared frame clock.
    cache: ShapedBufferCache,
    /// Trailing advance of "…" for the last few faces, newest first. Fixed slots, not a map: one
    /// slot misses on every truncation when record order interleaves two faces
    /// (`text_shape/ellipsis_width_churn`).
    ellipsis: ArrayVec<[EllipsisMemo; ELLIPSIS_MEMO_SLOTS]>,
    /// Scratch for the truncated string built on a miss; misses are hot during a width drag.
    truncate_scratch: String,
    break_scratch: SegmentScratch,
    glyph_ink: GlyphInk,
    /// The truncation probe's first layout run in visual order, copied once per miss so back-off
    /// rounds hold no cache borrow.
    cut_glyphs: Vec<ClusterGlyph>,
}

impl CosmicMeasure {
    pub(super) fn new(scope: FontScope) -> Self {
        Self::over(scope.build())
    }

    /// The measurer around a database built elsewhere, as [`FontScope::build`] ran on another
    /// thread ([`FontScan`](crate::text::font_scan::FontScan)).
    pub(super) fn over(font_system: FontSystem) -> Self {
        Self {
            font_system,
            families: FamilyKeys::default(),
            resolved: Vec::new(),
            glyph_raster: GlyphRaster::default(),
            cache: ShapedBufferCache::default(),
            ellipsis: ArrayVec::new(),
            truncate_scratch: String::new(),
            break_scratch: SegmentScratch::default(),
            glyph_ink: GlyphInk::default(),
            cut_glyphs: Vec::new(),
        }
    }

    /// Registers every face in `bytes` and returns the family of the first. No unload: the
    /// atlas keys on cosmic's `font_id`, which fontdb never reuses.
    ///
    /// # Errors
    ///
    /// [`FontLoadError::NoFaces`] when the bytes hold no parsable face,
    /// [`FontLoadError::FamilyNameTooLong`] when every family it names is longer than a
    /// [`FontFamily`] holds.
    pub(super) fn load_font(
        &mut self,
        bytes: Cow<'static, [u8]>,
    ) -> Result<FontFamily, FontLoadError> {
        self.load_font_as(bytes, FontFamily::named)
    }

    /// [`Self::load_font`] with the families `named` admits. A load that names no family leaves
    /// the database as it was: its faces come out again, so nothing shapes in a face no
    /// [`FontFamily`] can ask for, and no cache holds an answer the load made stale.
    fn load_font_as(
        &mut self,
        bytes: Cow<'static, [u8]>,
        named: impl Fn(&str) -> Option<FontFamily>,
    ) -> Result<FontFamily, FontLoadError> {
        // The families already resolved are the ones on screen, warmed again as either outcome
        // drops the match keys.
        let mut warm: Vec<FontFamily> = (0u16..)
            .zip(&self.resolved)
            .filter(|(_, answer)| **answer != FamilyResolution::Unasked)
            .map(|(key, _)| self.families.family(FamilyKey::from_raw(key)))
            .collect();
        let source = fontdb::Source::Binary(Arc::new(bytes));
        let ids = self.font_system.db_mut().load_font_source(source);
        let mut names: Vec<String> = Vec::new();
        for id in &ids {
            let Some(face) = self.font_system.db().face(*id) else {
                continue;
            };
            names.extend(face.families.iter().map(|(name, _)| name.clone()));
        }
        let loaded = match first_family(&names, named) {
            Ok(loaded) => loaded,
            Err(refused) => {
                for id in ids {
                    self.font_system.db_mut().remove_face(id);
                }
                warm_matches(&mut self.font_system, &warm);
                return Err(refused);
            }
        };

        // Everything downstream of the database is stale: a family that resolved to SANS
        // may answer now.
        if !warm.contains(&loaded) {
            warm.push(loaded);
        }
        self.resolved.clear();
        self.drop_all_buffers();
        self.ellipsis.clear();
        warm_matches(&mut self.font_system, &warm);
        Ok(loaded)
    }

    pub(super) fn has_font(&mut self, family: FontFamily) -> bool {
        let key = self.families.key(family);
        self.has_key(key)
    }

    /// Whether a face answers to the family `key` names; memoized, and shared with the shaping
    /// path.
    fn has_key(&mut self, key: FamilyKey) -> bool {
        let idx = usize::from(key.get());
        match self.resolved.get(idx).copied().unwrap_or_default() {
            FamilyResolution::Present => return true,
            FamilyResolution::Missing => return false,
            FamilyResolution::Unasked => {}
        }
        let family = self.families.family(key);
        let present = family_present(self.font_system.db(), family.name());
        if !present {
            log::warn!(
                "no face answers to the font family {}; it resolves to {}",
                family.name(),
                FontFamily::SANS.name(),
            );
        }
        if self.resolved.len() <= idx {
            self.resolved.resize(idx + 1, FamilyResolution::Unasked);
        }
        self.resolved[idx] = if present {
            FamilyResolution::Present
        } else {
            FamilyResolution::Missing
        };
        present
    }

    /// Every family the database knows whose name a [`FontFamily`] holds. A `Vec` because the
    /// database sits behind the shaper's `RefCell`. Cold.
    pub(super) fn font_families(&self) -> Vec<FontFamily> {
        let mut names: Vec<&str> = self
            .font_system
            .db()
            .faces()
            .flat_map(|face| face.families.iter().map(|(name, _)| name.as_str()))
            .collect();
        names.sort_unstable();
        names.dedup();
        names.into_iter().filter_map(FontFamily::named).collect()
    }

    pub(super) fn drop_all_buffers(&mut self) {
        self.cache.drop_all();
    }

    pub(super) const fn families(&self) -> &FamilyKeys {
        &self.families
    }

    /// The family `key` shapes in: its own where a face answers, else [`FontFamily::SANS`].
    fn family_of(&mut self, key: TextShapeKey) -> FontFamily {
        let present = self.has_key(key.family());
        shaping_family(self.families.family(key.family()), present)
    }

    /// The run under `key`, which the caller just shaped or found through a checked lookup.
    pub(super) fn probed_run(&self, key: TextShapeKey) -> ShapedRun<'_> {
        self.cache.resident(key).run()
    }

    /// The run's unbounded shape, the root every wrap policy reasons from. `floor`
    /// opts into the segment scan behind [`TextRoot::intrinsic_min`]; it takes no width
    /// because the floor belongs to the unbounded root.
    pub(super) fn root(&mut self, request: TextShapeRequest<'_>, floor: WrapFloor) -> TextRoot {
        let key = request.key;
        debug_assert!(
            key.max_width().is_none(),
            "a committed width has no unbounded root to answer with",
        );
        // One lookup for the whole hit path: a resident entry shaped without the floor still owes
        // it to a policy that wants it. The resize-drag path.
        let breaks = &mut self.break_scratch;
        if let Some(entry) = self.cache.hit(key, request.text) {
            let root = entry.measured.extent.root_mut();
            if floor == WrapFloor::Scan && root.intrinsic_min.is_none() {
                root.intrinsic_min = Some(breaks.intrinsic_min_width(&entry.shaped.buffer));
            }
            return *root;
        }
        self.shape_wrapped(request, floor).root()
    }

    /// The extent this run resolves to at its key's committed width, routed by the key's fit.
    /// Extent and ink only.
    pub(super) fn resolve(&mut self, request: TextShapeRequest<'_>) -> TextExtent {
        let key = request.key;
        debug_assert!(
            key.max_width().is_some(),
            "an unbounded request commits no width to resolve against",
        );
        if let Some(entry) = self.cache.hit(key, request.text) {
            return entry.measured.extent.extent();
        }
        match key.fit() {
            LineFit::Clip | LineFit::Ellipsis | LineFit::EllipsisMiddle => {
                self.shape_truncated(request)
            }
            LineFit::Wrap => self.shape_wrapped(request, WrapFloor::Skip).extent(),
        }
    }

    /// Shape `request` into a fresh buffer and file it under its key. The one wrapping shape path.
    fn shape_wrapped(&mut self, request: TextShapeRequest<'_>, floor: WrapFloor) -> CachedExtent {
        let key = request.key;
        let mut recycled = self.acquire(metrics_of(key), key.max_width());
        let buffer = recycled.buffer_mut();
        // Per-line alignment goes through `set_text`'s `alignment` slot (setting it afterwards
        // tends to no-op). It needs a finite wrap target, else we pass `None`.
        let alignment = key.max_width().and_then(|_| cosmic_align(key.line_align()));
        if let Some(lines) = self.cache.donor_lines(key, request.text) {
            // The metrics `acquire` set mark the buffer for a layout, which would lay the copied
            // lines out a second time: it settles on no lines first.
            buffer.lines.clear();
            buffer.shape_until_scroll(&mut self.font_system, false);
            buffer.lines.extend_from_slice(lines);
            for line in &mut buffer.lines {
                line.set_align(alignment);
                line.reset_layout();
            }
            buffer.set_scroll(Scroll::default());
            for line in 0..buffer.lines.len() {
                buffer.line_layout(&mut self.font_system, line);
            }
            self.cache.counters.edit(|counts| counts.relayouts += 1);
        } else {
            let family = self.family_of(key);
            let attrs = attrs_named(family.name(), key.weight(), key.slant());
            buffer.set_text(request.text, &attrs, Shaping::Advanced, alignment);
            // The texts cosmic splits elsewhere than `hard_lines`.
            let cosmic_misses = |c| is_hard_break(c) && !matches!(c, '\n' | '\r');
            if request.text.contains("\n\r") || request.text.contains(cosmic_misses) {
                buffer.lines.clear();
                buffer.lines.extend(hard_lines(request.text).map(|text| {
                    let attrs = AttrsList::new(&attrs);
                    let mut line =
                        BufferLine::new(text, LineEnding::None, attrs, Shaping::Advanced);
                    line.set_align(alignment);
                    line
                }));
            }
        }
        buffer.shape_until_scroll(&mut self.font_system, false);
        rewrap_lost_text(buffer, &mut self.font_system);

        let geometry = ShapedGeometry::of(buffer, floor, &mut self.break_scratch);
        let ink = self.glyph_ink.ink(buffer, &mut self.font_system, &geometry);
        let extent = match key.max_width() {
            None => CachedExtent::Root(geometry.root(ink.block)),
            Some(_) => CachedExtent::Bounded(geometry.extent(ink.block)),
        };
        let measured = Measured {
            extent,
            left: geometry.left,
            line_overhang: ink.line,
            cut: None,
        };
        self.cache.insert(key, recycled.whole(), measured);
        extent
    }

    /// The shaped buffer an encoder paints `request` from, restored from the retained source text
    /// and `key`'s parameters where it is missing; truncated runs restore their unbounded probe
    /// first.
    pub(super) fn ensure_buffer(&mut self, request: TextShapeRequest<'_>) -> ShapedRun<'_> {
        match request.key.max_width() {
            Some(_) => {
                self.resolve(request);
            }
            None => {
                self.root(request, WrapFloor::Skip);
            }
        }
        self.cache
            .paint(request.key)
            .expect("restored text buffer did not land under its own TextShapeKey")
    }

    /// Mark the buffer under `key` painted, where one is resident.
    pub(super) fn keep(&mut self, key: TextShapeKey) {
        let _ = self.cache.paint(key);
    }

    /// A buffer at `metrics` and `width`, recycled from the pool.
    fn acquire(&mut self, metrics: Metrics, width: Option<f32>) -> Recycled {
        let mut recycled = self
            .cache
            .take_recycled()
            .unwrap_or_else(|| Recycled::new(Buffer::new(&mut self.font_system, metrics)));
        recycled
            .buffer_mut()
            .set_metrics_and_size(metrics, width, None);
        recycled
    }

    pub(super) fn hold(&mut self, key: TextShapeKey) {
        self.cache.hold(key);
    }

    pub(super) fn supersede(&mut self, key: TextShapeKey) {
        self.cache.supersede(key);
    }

    pub(super) fn release(&mut self, key: TextShapeKey) {
        self.cache.release(key);
    }

    pub(super) const fn frame(&self) -> u64 {
        self.cache.frame()
    }

    pub(super) fn tick_frame(&mut self) {
        self.cache.tick_frame();
    }

    /// Resolves `request` to palantir-native glyph placements, restoring an evicted buffer and
    /// y-culling whole lines against `placement.bounds`, each by its box and the most any line's
    /// ink passes one, so no scroll position cuts a descender. Returns whether any line was culled;
    /// such partial extractions must not become renderer cache templates, since the encoded key
    /// carries no bounds.
    pub(super) fn extract_glyphs(
        &mut self,
        request: TextShapeRequest<'_>,
        placement: RunPlacement,
        out: &mut Vec<PlacedGlyph>,
    ) -> bool {
        let ShapedRun {
            buffer,
            left,
            line_overhang,
            ..
        } = self.ensure_buffer(request);

        out.clear();
        let RunPlacement {
            origin,
            scale,
            bounds,
        } = placement;
        // `origin` positions the measured block whose left edge is `left`; folding the pull-back
        // into the origin keeps subpixel binning consistent.
        let origin_x = origin.x - left * scale;
        let origin_row = SubpixelOrigin::of(origin).pixel.y;
        let cull = bounds.map(|b| (b.min.y as f32, b.max().y as f32));
        let mut culled = false;
        for run in buffer.layout_runs() {
            if let Some((bounds_top, bounds_bottom)) = cull {
                let ink_top = (run.line_top - line_overhang.above) * scale + origin.y;
                let ink_bottom =
                    (run.line_top + run.line_height + line_overhang.below) * scale + origin.y;
                if ink_bottom + CULL_SLACK_PX < bounds_top {
                    culled = true;
                    continue;
                }
                if ink_top - CULL_SLACK_PX > bounds_bottom {
                    culled = true;
                    break;
                }
            }
            let line_row = origin_row + (run.line_y * scale).fast_round() as i32;
            for glyph in run.glyphs {
                // The renderer replays an encoded run in one color, the run's, valid only while
                // cosmic produces no per-glyph override ([`attrs_named`] sets no per-span color).
                debug_assert!(
                    glyph.color_opt.is_none(),
                    "a per-glyph color would need a color in each encoded template",
                );
                let physical = glyph.physical((origin_x, 0.0), scale);
                // A mark's offset from its line rounds alone, so no origin moves a mark against
                // its letter; cosmic's row rounds toward zero.
                let raise = (glyph.y - glyph.font_size * glyph.y_offset) * scale;
                out.push(PlacedGlyph {
                    raster_key: GlyphRasterKey(physical.cache_key),
                    physical_pos: IVec2::new(physical.x, line_row + raise.fast_round() as i32),
                });
            }
        }
        culled
    }

    /// Rasterizes one glyph, uncached here (the renderer's atlas is the cache), unless it is past
    /// `edge_max`. The pixels stay in [`Self::glyph_raster`] until the next call.
    /// Unhinted, as every run shapes with `DISABLE_HINTING` (`attrs_named`).
    pub(super) fn rasterize_glyph(
        &mut self,
        key: GlyphRasterKey,
        edge_max: RasterEdgeMax,
    ) -> RasterOutcome<'_> {
        let cache_key = key.0;
        debug_assert!(
            cache_key.flags.contains(CacheKeyFlags::DISABLE_HINTING),
            "every run shapes through `attrs_named`, which turns hinting off"
        );
        let weight = cache_key.font_weight;
        let Some(font) = self.font_system.get_font(cache_key.font_id, weight) else {
            return RasterOutcome::Nothing;
        };
        let info = self.font_system.db().face(cache_key.font_id);
        let Some(face) = info.and_then(|info| GlyphFace::new(font.data(), info.index, weight))
        else {
            return RasterOutcome::Nothing;
        };
        let ppem = f32::from_bits(cache_key.font_size_bits);
        let skew = cache_key
            .flags
            .contains(CacheKeyFlags::FAKE_ITALIC)
            .then(|| FAKE_ITALIC_SKEW_DEGREES.to_radians().libm_tan());
        self.glyph_raster.render(
            &face,
            GlyphRequest {
                glyph: GlyphId::from(cache_key.glyph_id),
                ppem,
                darkening: StemDarkening::at_ppem(ppem),
                skew,
                // Whole rows alone: cosmic bins no fraction of y.
                offset: Vec2::new(cache_key.x_bin.as_float(), 0.0),
                edge_max,
            },
        )
    }

    /// Shapes `text` as a single line truncated to fit `w`. The cached unbounded shape gives
    /// per-glyph advances, [`cluster_glyph::fitting_prefix`] cuts after the last fully paid-for
    /// cluster, and the prefix is shaped on one natural line with no per-line align (the encoder
    /// positions it, so the extent is the glyph width, not `w`). `LineFit::Ellipsis` reserves
    /// room for a trailing `…`; `LineFit::Clip` cuts flush. `LineFit::EllipsisMiddle` gives the
    /// prefix half the budget and [`cluster_glyph::fitting_suffix`] the rest, then shapes
    /// `prefix…suffix` as Pango's `ELLIPSIZE_MIDDLE` places the ellipsis.
    ///
    /// The shaped cut is verified against `w` and retires a further cluster until it fits, since
    /// reshaping changes the shaping context.
    ///
    /// # Why not `Buffer::set_ellipsize`
    ///
    /// Measured and reverted: about 4.9x slower on `text_shape/resize_drag/frame`, since cosmic
    /// must see the whole string to cut and reshapes all of it at every new width. Here a drag
    /// pays the full-string shape once and reshapes only the short prefix.
    fn shape_truncated(&mut self, request: TextShapeRequest<'_>) -> TextExtent {
        let key = request.key;
        let fit = key.fit();
        let width = key
            .max_width()
            .expect("a truncating fit resolves against a committed width");
        let unbounded = request.unbounded_version();
        // Residency and the measure from one lookup; this is the resize-drag path.
        let root = self.root(unbounded, WrapFloor::Skip);
        let family = self.family_of(key);
        let attrs = attrs_named(family.name(), key.weight(), key.slant());
        // Reserve the ellipsis width only when one will be appended; resolved before borrowing the
        // probe, since shaping "…" needs `&mut self`.
        let mut append_ellipsis = false;
        let avail = if matches!(fit, LineFit::Ellipsis | LineFit::EllipsisMiddle) {
            let ellipsis_w = self.ellipsis_advance(key);
            append_ellipsis = ellipsis_w <= width;
            (width - ellipsis_w).max(0.0)
        } else {
            width
        };
        let probe_key = unbounded.key;
        debug_assert!(
            !fit.resolves_to_unbounded(&root, width),
            "a run that fits whole keeps its unbounded shape, as `TextWrap::commit` decides"
        );
        // The cut spends advances from the whole run's shaping, but the prefix reshapes
        // in its own context (a joining script's last letter takes a wider final form). So
        // verify and retire one more cluster while it overruns; `max_end` guarantees
        // termination.
        self.cut_glyphs.clear();
        if let Some(run) = self
            .cache
            .resident(probe_key)
            .shaped
            .buffer
            .layout_runs()
            .next()
        {
            self.cut_glyphs.reserve(run.glyphs.len());
            self.cut_glyphs
                .extend(run.glyphs.iter().map(|g| ClusterGlyph {
                    start: g.start,
                    end: g.end,
                    advance: g.w,
                }));
        }
        // Without room for the marker a middle cut has nothing to join its ends with, so it
        // clips flush like the trailing one.
        let middle = append_ellipsis && matches!(fit, LineFit::EllipsisMiddle);
        // The probe's first run is the line a truncating fit keeps, so a middle cut's suffix
        // ends where that line does, not at the end of the text.
        let line_end = self.cut_glyphs.iter().map(|g| g.end).max().unwrap_or(0);
        let mut max_end = usize::MAX;
        let mut min_start = 0;
        // Taken once a cut has to be shaped.
        let mut recycled = None;
        let (shaped, measured) = loop {
            let glyphs = &mut self.cut_glyphs;
            let (cut, tail) = if middle {
                let cut = cluster_glyph::fitting_prefix(glyphs, avail * 0.5, max_end);
                let head_w = cluster_glyph::span_advance(glyphs, 0..cut);
                let tail =
                    cluster_glyph::fitting_suffix(glyphs, avail - head_w, min_start.max(cut));
                // The two ends meet, so the line lost nothing and the mark stands for the lines
                // after it.
                if tail == Some(cut) && line_end < max_end {
                    (line_end, None)
                } else {
                    (cut, tail)
                }
            } else {
                (cluster_glyph::fitting_prefix(glyphs, avail, max_end), None)
            };
            self.truncate_scratch.clear();
            let prefix = request.text[..cut].trim_end();
            self.truncate_scratch.push_str(prefix);
            if append_ellipsis {
                self.truncate_scratch.push('…');
            }
            let kept = tail.map_or("", |tail| request.text[tail..line_end].trim_start());
            let suffix = (!kept.is_empty()).then(|| CutSuffix {
                buf_start: self.truncate_scratch.len(),
                src_start: line_end - kept.len(),
                len: kept.len(),
            });
            self.truncate_scratch.push_str(kept);
            let text_cut = TextCut {
                prefix_end: prefix.len(),
                suffix,
            };
            let is_last = cut == 0 && tail.is_none();
            // A neighboring width usually cuts at the same place.
            if let Some(last) = self.cache.last_cut(probe_key)
                && last.is_cut(request.text, text_cut, &self.truncate_scratch)
                && (is_last || last.measured.extent.extent().size.w <= width)
            {
                break (Rc::clone(&last.shaped), last.measured);
            }
            let mut fresh = match recycled.take() {
                Some(fresh) => fresh,
                None => self.acquire(metrics_of(key), None),
            };
            let buffer = fresh.buffer_mut();
            buffer.set_text(
                self.truncate_scratch.as_str(),
                &attrs,
                Shaping::Advanced,
                None,
            );
            buffer.shape_until_scroll(&mut self.font_system, false);
            let geometry = ShapedGeometry::of(buffer, WrapFloor::Skip, &mut self.break_scratch);
            if is_last || geometry.size.w <= width {
                let ink = self.glyph_ink.ink(buffer, &mut self.font_system, &geometry);
                let measured = Measured {
                    extent: CachedExtent::Bounded(geometry.extent(ink.block)),
                    left: geometry.left,
                    line_overhang: ink.line,
                    cut: Some(text_cut),
                };
                break (fresh.cut_from(request.text), measured);
            }
            recycled = Some(fresh);
            let glyphs = &self.cut_glyphs;
            match tail {
                Some(tail)
                    if cut == 0
                        || cluster_glyph::span_advance(glyphs, tail..line_end)
                            >= cluster_glyph::span_advance(glyphs, 0..cut) =>
                {
                    min_start = tail + 1;
                }
                _ => max_end = cut,
            }
        };

        // A shape a neighbor held was found on a later round.
        if let Some(recycled) = recycled {
            self.cache.recycle(recycled);
        }
        let extent = measured.extent.extent();
        self.cache.insert_cut(probe_key, key, shaped, measured);
        extent
    }

    /// Memoized trailing advance of "…". Only the opening budget: [`Self::shape_truncated`]
    /// verifies the result, so an imprecise value costs retries, never correctness.
    fn ellipsis_advance(&mut self, key: TextShapeKey) -> f32 {
        let face = key.face();
        if let Some(advance) = self.ellipsis.iter().find_map(|memo| memo.advance_for(face)) {
            return advance;
        }
        let family = self.family_of(key);
        let attrs = attrs_named(family.name(), key.weight(), key.slant());
        let mut recycled = self.acquire(metrics_of(key), None);
        let buffer = recycled.buffer_mut();
        buffer.set_text("…", &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);
        let advance = first_line_right(buffer);
        self.cache.recycle(recycled);
        self.cache
            .counters
            .edit(|counts| counts.ellipsis_misses += 1);
        if self.ellipsis.len() == ELLIPSIS_MEMO_SLOTS {
            self.ellipsis.pop();
        }
        self.ellipsis.insert(0, EllipsisMemo { face, advance });
        advance
    }
}

// Manual: cosmic's `FontSystem` isn't `Debug`, and the caches print as their sizes.
impl fmt::Debug for CosmicMeasure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CosmicMeasure")
            .field("cache", &self.cache.len())
            .field("frame", &self.cache.frame())
            .finish_non_exhaustive()
    }
}

/// The first of a loaded file's family `names` that `named` admits, skipping names that do not
/// fit. No names is [`FontLoadError::NoFaces`]; none fitting is
/// [`FontLoadError::FamilyNameTooLong`].
pub(super) fn first_family(
    names: &[String],
    named: impl Fn(&str) -> Option<FontFamily>,
) -> Result<FontFamily, FontLoadError> {
    if names.is_empty() {
        return Err(FontLoadError::NoFaces);
    }
    names
        .iter()
        .find_map(|name| named(name))
        .ok_or(FontLoadError::FamilyNameTooLong)
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use super::*;

    impl Default for CosmicMeasure {
        fn default() -> Self {
            Self::new(FontScope::Bundled)
        }
    }

    impl CosmicMeasure {
        pub(crate) fn cache_len(&self) -> usize {
            self.cache.len()
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use super::*;
    use crate::text::cosmic::counters::CacheCounts;

    impl CosmicMeasure {
        /// The run resident under `key`, whatever text it holds, for a test that watches
        /// residency.
        pub fn resident_run(&self, key: TextShapeKey) -> Option<ShapedRun<'_>> {
            self.cache.resident_run(key)
        }

        pub fn cached_extent(&self, key: TextShapeKey) -> Option<TextExtent> {
            self.cache.extent(key)
        }

        /// A measurer over an empty database, so a case can watch a family go from unresolvable to
        /// resolved.
        pub fn with_no_fonts() -> Self {
            Self::over(FontSystem::new_with_locale_and_db(
                "en-US".to_owned(),
                fontdb::Database::new(),
            ))
        }

        pub fn kept_len(&self) -> usize {
            self.cache.kept_len()
        }

        pub const fn cache_counts(&self) -> CacheCounts {
            self.cache.counts()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use super::*;

    use crate::text::glyph_font::GlyphFont;
    use crate::text::request::suite_internals::TestShape;
    use crate::text::root::suite_internals::TestMeasure;
    use crate::text::shaping_font::ShapingFont;
    use crate::text::wrap::{TextWrap, WrapCommit};

    #[derive(Debug)]
    pub struct Truncated {
        pub fitted: TestMeasure,
        pub unbounded: TestMeasure,
    }

    impl CosmicMeasure {
        /// The resident shaped run of `request`, or `None` when none holds its text.
        pub fn shaped_run(&self, request: TextShapeRequest<'_>) -> Option<ShapedRun<'_>> {
            self.cache.shaped_run(request.key, request.text)
        }

        /// A load whose every family name `named` refuses, as a font whose names are all too
        /// long loads.
        pub fn load_font_unnamed(&mut self, bytes: Cow<'static, [u8]>) -> FontLoadError {
            self.load_font_as(bytes, |_| None)
                .expect_err("no name is admitted")
        }

        pub fn face_count(&self) -> usize {
            self.font_system.db().len()
        }

        pub fn measure(&mut self, text: &str, shape: TestShape) -> TestMeasure {
            let request = shape.request_in(&self.families, text, LineFit::Wrap);
            self.measure_with_fit_key(request)
        }

        fn measure_with_fit_key(&mut self, request: TextShapeRequest<'_>) -> TestMeasure {
            let key = request.key;
            match key.max_width() {
                Some(_) => TestMeasure {
                    size: self.resolve(request).size,
                    key: Some(key),
                    intrinsic_min: None,
                },
                None => TestMeasure::new(self.root(request, WrapFloor::Scan), key),
            }
        }

        /// `text` under `fit`, bound to the shape's width through `TextWrap::commit` as
        /// production binds it, so a run that fits whole keeps its unbounded shape; the unbounded
        /// probe it cuts from must be resident.
        pub fn measure_with_fit(
            &mut self,
            text: &str,
            shape: TestShape,
            fit: LineFit,
        ) -> TestMeasure {
            let unbounded = shape.unbounded_request_in(&self.families, text);
            debug_assert!(
                self.shaped_run(unbounded).is_some(),
                "measure the unbounded probe first",
            );
            let Some(width) = shape.max_width else {
                return self.measure_with_fit_key(unbounded);
            };
            let wrap = match fit {
                LineFit::Clip => TextWrap::Truncate,
                LineFit::Ellipsis => TextWrap::Ellipsis,
                LineFit::EllipsisMiddle => TextWrap::EllipsisMiddle,
                LineFit::Wrap => TextWrap::Wrap,
            };
            match wrap.commit(Some(width), shape.halign, || {
                self.root(unbounded, WrapFloor::Skip)
            }) {
                WrapCommit::Root { .. } => self.measure_with_fit_key(unbounded),
                WrapCommit::Bound(bound) => self.measure_with_fit_key(unbounded.with_bound(bound)),
            }
        }

        /// `text` under `fit`, after the unbounded probe it cuts from.
        pub fn truncate(&mut self, text: &str, shape: TestShape, fit: LineFit) -> Truncated {
            let unbounded = self.measure(text, shape.unbounded());
            let fitted = self.measure_with_fit(text, shape, fit);
            Truncated { fitted, unbounded }
        }

        /// [`Self::truncate`]'s fitted measure alone.
        pub fn measure_truncated(
            &mut self,
            text: &str,
            shape: TestShape,
            fit: LineFit,
        ) -> TestMeasure {
            self.truncate(text, shape, fit).fitted
        }

        pub fn pending_tickets(&self) -> usize {
            self.cache.pending_tickets()
        }

        pub fn recycle_pool_len(&self) -> usize {
            self.cache.recycle_pool_len()
        }

        pub fn entries_capacity(&self) -> usize {
            self.cache.entries_capacity()
        }

        pub fn kept_capacity(&self) -> usize {
            self.cache.kept_capacity()
        }

        pub fn recycle_pool_capacity(&self) -> usize {
            self.cache.recycle_pool_capacity()
        }

        /// The face cosmic-text shaped `text` with, as its database id; widths can't prove a font
        /// mapping since two faces can share an advance.
        fn shaped_face(&mut self, text: &str, face: GlyphFont) -> Option<fontdb::ID> {
            let face = ShapingFont::new(face, &self.families);
            let key = TextShapeKey::for_text(text, face).expect("a fixture face is usable");
            let family = self.family_of(key);
            let attrs = attrs_named(family.name(), key.weight(), key.slant());
            let mut buf = Buffer::new(&mut self.font_system, Metrics::new(16.0, 19.2));
            buf.set_text(text, &attrs, Shaping::Advanced, None);
            buf.shape_until_scroll(&mut self.font_system, false);
            Some(buf.layout_runs().next()?.glyphs.first()?.font_id)
        }

        pub fn resolved_family(&mut self, text: &str, face: GlyphFont) -> Option<String> {
            let id = self.shaped_face(text, face)?;
            self.font_system
                .db()
                .face(id)
                .map(|f| f.families[0].0.clone())
        }

        /// The PostScript name of [`Self::shaped_face`]: which file won.
        pub fn resolved_post_script_name(&mut self, text: &str, face: GlyphFont) -> Option<String> {
            let id = self.shaped_face(text, face)?;
            self.font_system
                .db()
                .face(id)
                .map(|f| f.post_script_name.clone())
        }
    }
}

#[cfg(test)]
mod tests;
