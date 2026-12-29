//! The app-global shaping coordinator every window measures through.

use std::borrow::Cow;
use std::cell::{Cell, RefCell, RefMut};
use std::rc::Rc;

use crate::primitives::geometry::size::Size;
use crate::text::cosmic::CosmicMeasure;
use crate::text::error::FontLoadError;
use crate::text::family_keys::FamilyKeys;
use crate::text::font_family::FontFamily;
use crate::text::font_scope::FontScope;
use crate::text::glyphs::TextGlyphs;
use crate::text::key::{TextShapeKey, WrapBound};
use crate::text::probe::{ProbedShape, TextProbe};
use crate::text::request::TextShapeRequest;
use crate::text::resolved_shape::ResolvedShape;
use crate::text::root::TextRoot;
use crate::text::run::TextRun;
use crate::text::wrap::{WrapCommit, WrapFloor};

/// Shared, cloneable text shaper: the measurer every window shapes through. Single-threaded
/// (`Rc` inside); the `RefCell` only guards against re-entry.
///
/// Construct with [`Self::new`] / `Default` (bundled fonts only) or [`Self::with_fonts`].
#[derive(Clone, Debug)]
pub struct TextShaper {
    shared: Rc<Shared>,
}

/// What every clone fronts. The font epoch sits beside the `RefCell` because the encoded-run
/// cache checks it before every batch and an all-hit frame must never crack the borrow.
#[derive(Debug)]
struct Shared {
    inner: RefCell<ShaperInner>,
    font_epoch: Cell<u32>,
}

#[derive(Debug)]
pub(super) struct ShaperInner {
    /// The measurer and owner of the shared frame clock ([`CosmicMeasure::frame`]); held
    /// outright, as a shaper always has a font system, mono included.
    cosmic: CosmicMeasure,
    /// Measure through the deterministic mono metric ([`crate::text::mono`]); only
    /// [`TextShaper::test_mono`] sets it. [`Self::root`] and [`Self::resolve`] mint no buffer.
    #[cfg(feature = "internals")]
    mono: bool,
    /// Total dispatches: `TextSystem` reuse misses plus every bypass [`TextShaper::layout`] call
    /// (the cosmic cache may still hit). Test builds only.
    #[cfg(feature = "internals")]
    measure_calls: u64,
}

impl ShaperInner {
    const fn new(cosmic: CosmicMeasure) -> Self {
        Self {
            cosmic,
            #[cfg(feature = "internals")]
            mono: false,
            #[cfg(feature = "internals")]
            measure_calls: 0,
        }
    }

    pub(super) const fn cosmic(&self) -> &CosmicMeasure {
        &self.cosmic
    }

    pub(super) const fn is_mono(&self) -> bool {
        #[cfg(feature = "internals")]
        {
            self.mono
        }
        #[cfg(not(feature = "internals"))]
        {
            false
        }
    }

    pub(super) fn root(&mut self, request: TextShapeRequest<'_>, floor: WrapFloor) -> TextRoot {
        self.tally_dispatch();
        #[cfg(feature = "internals")]
        #[expect(
            clippy::absolute_paths,
            reason = "a gated statement names the path inline instead of a cfg'd import"
        )]
        if self.mono {
            return crate::text::mono::root(request, floor);
        }
        self.cosmic.root(request, floor)
    }

    pub(super) fn resolve(
        &mut self,
        request: TextShapeRequest<'_>,
        bound: WrapBound,
    ) -> ResolvedShape {
        self.tally_dispatch();
        #[cfg(feature = "internals")]
        #[expect(
            clippy::absolute_paths,
            reason = "a gated statement names the path inline instead of a cfg'd import"
        )]
        if self.mono {
            return ResolvedShape {
                key: request.key,
                extent: crate::text::mono::resolve(request, bound),
            };
        }
        self.cosmic.resolve(request, bound)
    }

    /// Runs `body` where measuring shapes buffers.
    fn shaping(&mut self, body: impl FnOnce(&mut CosmicMeasure)) {
        if !self.is_mono() {
            body(&mut self.cosmic);
        }
    }

    #[inline]
    #[cfg_attr(
        not(feature = "internals"),
        expect(
            clippy::needless_pass_by_ref_mut,
            reason = "the count it bumps exists only under `internals`"
        )
    )]
    const fn tally_dispatch(&mut self) {
        #[cfg(feature = "internals")]
        {
            self.measure_calls += 1;
        }
    }
}

impl Default for TextShaper {
    fn default() -> Self {
        Self::new()
    }
}

impl TextShaper {
    /// Cosmic-backed shaper over the bundled faces alone: deterministic metrics, no font
    /// directory walk. A window chooses otherwise through
    /// `WinitHostBuilder::fonts`.
    pub fn new() -> Self {
        Self::with_fonts(FontScope::Bundled)
    }

    /// Cosmic-backed shaper over the faces `scope` names.
    pub fn with_fonts(scope: FontScope) -> Self {
        Self::over(CosmicMeasure::new(scope))
    }

    /// The shaper around a measurer built elsewhere (`FontScan::join`).
    pub(super) fn over(measure: CosmicMeasure) -> Self {
        Self {
            shared: Rc::new(Shared {
                inner: RefCell::new(ShaperInner::new(measure)),
                font_epoch: Cell::new(0),
            }),
        }
    }

    /// Registers every face in `bytes` and returns the family of the first; see
    /// [`Assets::load_font`](crate::Assets::load_font).
    ///
    /// # Errors
    ///
    /// [`FontLoadError::NoFaces`] for bytes with no face, [`FontLoadError::FamilyNameTooLong`]
    /// for a font whose every family name is too long.
    pub fn load_font(
        &self,
        bytes: impl Into<Cow<'static, [u8]>>,
    ) -> Result<FontFamily, FontLoadError> {
        let loaded = self
            .shared
            .inner
            .borrow_mut()
            .cosmic
            .load_font(bytes.into())?;
        self.shared.font_epoch.set(self.shared.font_epoch.get() + 1);
        Ok(loaded)
    }

    #[doc(hidden)]
    pub fn family_keys(&self) -> FamilyKeys {
        self.shared.inner.borrow().cosmic.families().clone()
    }

    /// Whether a face answers to `family`.
    pub fn has_font(&self, family: FontFamily) -> bool {
        self.shared.inner.borrow_mut().cosmic.has_font(family)
    }

    /// Every family the database knows, system fonts included.
    pub fn font_families(&self) -> Vec<FontFamily> {
        self.shared.inner.borrow().cosmic.font_families()
    }

    /// How many times [`Self::load_font`] has changed the database. Every cache keyed on a
    /// resolved face owes this a comparison, as a load changes which face a family resolves to
    /// but a [`TextShapeKey`] carries only the family's key. Read by the encoded-run cache and
    /// `TextSystem::sync_fonts`; shaped buffers are dropped by [`CosmicMeasure::load_font`].
    #[doc(hidden)]
    pub fn font_epoch(&self) -> u32 {
        self.shared.font_epoch.get()
    }

    /// Shapes `run` once and leases its measurement and geometry queries; the probe holds the
    /// exclusive borrow until dropped. The width is resolved here, as `TextSystem::measure` does,
    /// because both steps need the unbounded root; elsewhere it would mint a key layout never
    /// shaped and the caret would answer against a buffer wrapped at another width.
    #[doc(hidden)]
    pub fn layout<'a>(&'a self, run: &TextRun<'a>) -> TextProbe<'a> {
        let mut inner = self.shared.inner.borrow_mut();
        let halign = run.align.halign();
        let keys = inner.cosmic.families().clone();
        let Some(unbounded) = run.unbounded_request(&keys) else {
            // Nothing to shape (no bytes, or a face with no usable size): the block is empty
            // at its own origin.
            let shape = ProbedShape {
                size: Size::ZERO,
                key: run.unbounded_key(&keys),
            };
            return TextProbe::new(run, shape, inner);
        };
        let floor = run.wrap.floor_scan();
        let commit = run
            .wrap
            .commit(run.wrap_width(), halign, || inner.root(unbounded, floor));
        let shape = match commit {
            WrapCommit::Root { extent } => ProbedShape {
                size: extent.size,
                key: Some(unbounded.key),
            },
            WrapCommit::Bound(bound) => {
                let ResolvedShape { key, extent } = inner.resolve(unbounded, bound);
                ProbedShape {
                    size: extent.size,
                    key: Some(key),
                }
            }
        };
        TextProbe::new(run, shape, inner)
    }

    /// The run's unbounded shape; `TextSystem` calls this on a reuse-slot miss. `floor` opts
    /// into the segment scan behind [`TextRoot::intrinsic_min`] (only `WrapWithOverflow` reads
    /// it; it dominates shape cost). [`WrapFloor::Scan`] on a root shaped without one backfills
    /// from the resident buffer.
    #[doc(hidden)]
    pub fn root(&self, request: TextShapeRequest<'_>, floor: WrapFloor) -> TextRoot {
        self.shared.inner.borrow_mut().root(request, floor)
    }

    /// The unbounded `request`'s shape at `bound`, the bounded half of [`Self::root`].
    #[doc(hidden)]
    pub fn resolve(&self, request: TextShapeRequest<'_>, bound: WrapBound) -> ResolvedShape {
        self.shared.inner.borrow_mut().resolve(request, bound)
    }

    /// A reuse row begins to answer through `key`, which pairs with one [`Self::supersede`] or
    /// [`Self::release`]. All three do nothing under mono, which shapes no buffer.
    pub(super) fn hold(&self, key: TextShapeKey) {
        self.shared
            .inner
            .borrow_mut()
            .shaping(|cosmic| cosmic.hold(key));
    }

    /// A reuse row moved from `key` to another run or width, so where no other row holds it its
    /// buffer ages on the short window.
    pub(super) fn supersede(&self, key: TextShapeKey) {
        self.shared
            .inner
            .borrow_mut()
            .shaping(|cosmic| cosmic.supersede(key));
    }

    /// The widget of a reuse row that answered through `key` left, so where no other row holds it
    /// its buffer ages as a rendered run does.
    pub(super) fn release(&self, key: TextShapeKey) {
        self.shared
            .inner
            .borrow_mut()
            .shaping(|cosmic| cosmic.release(key));
    }

    pub(crate) fn shapes_buffers(&self) -> bool {
        !self.shared.inner.borrow().is_mono()
    }

    /// Advances the shared frame clock and ages out the shaped-buffer cache (see
    /// [`CosmicMeasure::tick_frame`]). Every host frame owes this exactly once, even one that
    /// records nothing (`Engines::open_frame`): a stalled clock leaves a full glyph
    /// atlas unable to evict, so glyphs go missing.
    #[doc(hidden)]
    pub fn tick_frame(&self) {
        self.shared.inner.borrow_mut().cosmic.tick_frame();
    }

    /// The shared frame clock ([`CosmicMeasure::frame`]); the glyph atlas and
    /// encoded-run cache expire against it.
    #[doc(hidden)]
    pub fn frame(&self) -> u64 {
        self.shared.inner.borrow().cosmic.frame()
    }

    /// Lays glyphs out and rasterizes them directly: the exclusive render-side lease, in
    /// [`PlacedGlyph`](crate::PlacedGlyph) and [`RasterImage`](crate::RasterImage) terms. Real
    /// glyphs under mono too.
    ///
    /// Palantir's text backend and a caller drawing its own text (a
    /// `GpuView` labeling a 3D scene) take this one lease. Take it inside the
    /// view's paint and drop it there.
    ///
    /// # Panics
    ///
    /// While another lease lives. While this one does, every other call on this shaper or a clone
    /// of it panics, and so does all on [`Ui`](crate::Ui) that measures text.
    pub fn glyphs(&self) -> TextGlyphs<'_> {
        TextGlyphs::new(RefMut::map(self.shared.inner.borrow_mut(), |inner| {
            &mut inner.cosmic
        }))
    }
}

#[doc(hidden)]
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use super::*;

    impl TextShaper {
        pub fn measure_calls(&self) -> u64 {
            self.shared.inner.borrow().measure_calls
        }

        /// Deterministic mono shaper for tests and headless tools: every glyph is
        /// `font_size * 0.5` wide. Only measurement is mono; font loading, family resolution and
        /// [`Self::glyphs`] are real.
        pub fn test_mono() -> Self {
            let shaper = Self::new();
            shaper.shared.inner.borrow_mut().mono = true;
            shaper
        }

        pub fn cosmic_cache_len(&self) -> usize {
            self.shared.inner.borrow().cosmic.cache_len()
        }

        /// The lookup `TextEncoder::encode_run` performs on an encoded-cache miss: restore an
        /// aged-out buffer, promote a resident one. Needed to model a rendered frame; layout only
        /// inserts (`PROBATION_KEEP_FRAMES`).
        pub fn render_ensure(&self, request: TextShapeRequest<'_>) {
            self.shared.inner.borrow_mut().cosmic.ensure_buffer(request);
        }
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use super::*;
    use crate::primitives::layout::align::Align;
    use crate::text::cosmic::counters::CacheCounts;
    use crate::text::extent::TextExtent;
    use crate::text::probe::Caret;
    use crate::text::request::suite_internals::TestShape;
    use crate::text::shaped_text::ShapedText;
    use crate::text::text_pos::TextPos;
    use crate::text::wrap::TextWrap;
    use glam::Vec2;
    use std::cell::Ref;

    impl TextShaper {
        /// The extent and the key of the buffer a layout probe shaped under ([`ShapedText`]); not
        /// a `TestMeasure`, which would invent two
        /// of the probe's fields.
        pub fn measure(&self, text: &str, shape: TestShape) -> ShapedText {
            let mut shaped = self.probe_layout(text, shape, |probe| ShapedText {
                extent: TextExtent::inked_within(probe.size()),
                key: probe.shaped_key(),
            });
            if let Some(key) = shaped.key {
                shaped.extent.ink = self
                    .shared
                    .inner
                    .borrow()
                    .cosmic
                    .cached_extent(key)
                    .expect("a probe's shaped key names a resident buffer")
                    .ink;
            }
            shaped
        }

        /// Describes the fixture as a [`TextRun`] so width binding goes through `layout`.
        pub fn probe_layout<R>(
            &self,
            text: &str,
            shape: TestShape,
            body: impl FnOnce(TextProbe<'_>) -> R,
        ) -> R {
            body(self.layout(&TextRun {
                text,
                font: shape.font,
                wrap: TextWrap::Wrap,
                align: Align::from(shape.halign),
                max_width: shape.max_width,
            }))
        }

        pub fn cursor_xy(&self, text: &str, byte_offset: usize, shape: TestShape) -> Caret {
            self.probe_layout(text, shape, |probe| {
                probe.caret(TextPos::downstream(byte_offset))
            })
        }

        pub fn byte_at_xy(&self, text: &str, x: f32, y: f32, shape: TestShape) -> usize {
            self.probe_layout(text, shape, |probe| probe.hit(Vec2::new(x, y)).byte)
        }

        /// Holds a shared borrow for the caller's scope, proving an encoded-cache hit never
        /// shapes or rasterizes, each of which takes the exclusive one; a clock read passes.
        pub fn hold_borrow(&self) -> ShaperLease<'_> {
            ShaperLease {
                _inner: self.shared.inner.borrow(),
            }
        }

        pub fn cache_counts(&self) -> CacheCounts {
            self.shared.inner.borrow().cosmic.cache_counts()
        }

        pub fn has_cosmic_buffer(&self, key: TextShapeKey) -> bool {
            self.shared
                .inner
                .borrow()
                .cosmic
                .resident_run(key)
                .is_some()
        }

        pub fn cosmic_kept_len(&self) -> usize {
            self.shared.inner.borrow().cosmic.kept_len()
        }

        pub fn drop_cosmic_buffers(&self) {
            self.shared.inner.borrow_mut().cosmic.drop_all_buffers();
        }

        /// A shaper over an empty font database, so a case can watch a family arrive.
        pub fn with_no_fonts() -> Self {
            Self::over(CosmicMeasure::with_no_fonts())
        }
    }

    #[derive(Debug)]
    pub struct ShaperLease<'a> {
        _inner: Ref<'a, ShaperInner>,
    }
}
