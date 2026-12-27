//! [`EffectPaint`]: an effect of either kind over a rect, a circle or a triangle. Lowers to
//! a `ShapeRecord::Closed` of `ClosedPaint::Effect`.

use std::fmt;

use crate::effect::MAX_IMAGE_SLOTS;
use crate::image_registry::image_handle::ImageHandle;
use crate::primitives::brush::Brush;
use crate::primitives::effect::backdrop_fallback::BackdropFallback;
use crate::primitives::effect::effect_kind::{BackdropEffect, ColorEffect, EffectKind, ErasedRead};
use crate::primitives::effect::effect_name::{CheckedEffectName, EffectName};
use crate::primitives::effect::effect_params::EffectParams;
use crate::primitives::math::domain;
use crate::shape::PaintedBy;
use crate::shape::circle::CircleShape;
use crate::shape::closed_shape::ClosedShape;
use crate::shape::draw::{ClosedPaintRef, Draw};
use crate::shape::rect::RectShape;
use crate::shape::sealed;
use crate::shape::triangle::TriangleShape;

/// An app-written effect over a [`RectShape`], a [`CircleShape`] or a [`TriangleShape`]
/// ([`Recorder::add_shape`](crate::widget::Recorder::add_shape)), with one instance of its parameters: a color effect
/// ([`Self::new`] of a color effect's name), or a backdrop effect, which also reads what is
/// painted under it. Paints in record order over its shape, or around it alone as its halo
/// ([`Self::outside`]); clipping ancestors clip it. A [`Material`](crate::Material) is the theme
/// form of a backdrop effect. Refused: a `Brush` variant, which every brush family would have to
/// draw, and which a theme file saves where no parameters fit.
///
/// A backdrop effect copies what is painted under it out of the frame at its place in paint order,
/// blurred by its [σ](Self::backdrop_blur), and keeps it across frames until something under its
/// reads changes, as a material's is; how far past its shape it reads is its source's
/// [reach](crate::EffectSource::reach) over these parameters.
///
/// Its time comes from a [`PaintAnimation`](crate::PaintAnimation) through
/// [`AddedShape::animate`](crate::AddedShape::animate), [`PaintAnimation::clock`] when only the
/// time moves; a turn turns it about its owner's center. While motion or power use is reduced it
/// paints the alternative its source names ([`ReducedEffect`](crate::ReducedEffect)); while
/// transparency is reduced, a backdrop effect paints its [fallback](Self::fallback) in its place,
/// the theme's by default, as a [`Material`](crate::Material) does.
///
/// [`PaintAnimation::clock`]: crate::PaintAnimation::clock
#[must_use]
pub struct EffectPaint<U: EffectParams, K: EffectKind = ColorEffect> {
    name: EffectName<U, K>,
    params: U,
    /// What it reads besides its inputs, by its kind.
    read: K::Read,
    /// The images bound, in slot order, each slot past the last `None`.
    images: [Option<ImageHandle>; MAX_IMAGE_SLOTS as usize],
}

impl<U: EffectParams, K: EffectKind> EffectPaint<U, K> {
    /// The effect `name` with `params`, its kind the name's.
    pub const fn new(name: EffectName<U, K>, params: U) -> Self {
        Self {
            name,
            params,
            read: K::READ,
            images: [const { None }; MAX_IMAGE_SLOTS as usize],
        }
    }

    /// Binds `images` to the effect's slots, in order: as many as its source declares
    /// ([`EffectSource::image_slots`](crate::EffectSource::image_slots)), at most
    /// [`EffectSource::MAX_IMAGE_SLOTS`](crate::EffectSource::MAX_IMAGE_SLOTS). The effect reads
    /// them as `effect_image0` and on. An image not on the device paints nothing, as an
    /// [`ImagePaint`](crate::ImagePaint) does.
    ///
    /// # Panics
    ///
    /// Here never: [`Recorder::add_shape`](crate::widget::Recorder::add_shape) panics when the effect declares another
    /// number of slots. More than the most does not compile.
    pub fn images<const N: usize>(mut self, images: [ImageHandle; N]) -> Self {
        const {
            assert!(
                N <= MAX_IMAGE_SLOTS as usize,
                "an effect binds at most 4 images"
            );
        }
        self.images = [const { None }; MAX_IMAGE_SLOTS as usize];
        for (slot, image) in self.images.iter_mut().zip(images) {
            *slot = Some(image);
        }
        self
    }
}

impl<U: EffectParams> EffectPaint<U, ColorEffect> {
    /// Paints outside the shape alone, out to `reach` past its edge: a halo, as a glow around a
    /// card. The effect still reads the shape's own rect and corners, so `EffectInput::pos` lies
    /// outside `0..size`; it should fade to nothing by `reach`, past which the halo stops.
    /// Palantir cuts the shape's edge, antialiased, whatever the effect returns there, as CSS draws
    /// an outset `box-shadow`. A rect or a circle; a triangle's halo panics, as its effect reads no
    /// corners.
    ///
    /// # Panics
    ///
    /// Panics unless `reach` is a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub const fn outside(mut self, reach: f32) -> Self {
        self.read.outside = Some(domain::length(reach));
        self
    }
}

impl<U: EffectParams> EffectPaint<U, BackdropEffect> {
    /// Blurs what the effect reads by a Gaussian of σ `sigma`; 0, the default, reads it sharp.
    ///
    /// # Panics
    ///
    /// Panics unless `sigma` is a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub const fn backdrop_blur(mut self, sigma: f32) -> Self {
        self.read.blur = domain::length(sigma);
        self
    }

    /// Paints `fallback` in the effect's place while transparency is reduced, instead of the
    /// theme's, as [`Material::with_fallback`](crate::Material::with_fallback) does;
    /// [`Brush::TRANSPARENT`] paints nothing then.
    ///
    /// # Panics
    ///
    /// Unless `fallback` holds its kinds, as a [`Paint`](crate::Paint)'s fill does.
    #[track_caller]
    pub fn fallback(mut self, fallback: impl Into<Brush>) -> Self {
        let fallback = fallback.into();
        fallback.validate();
        self.read.fallback = BackdropFallback::Brush(fallback);
        self
    }
}

/// By hand, as a derive would bound `U` and `K` themselves, not what the paint holds of them.
impl<U: EffectParams, K: EffectKind> Clone for EffectPaint<U, K> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            params: self.params,
            read: self.read.clone(),
            images: self.images.clone(),
        }
    }
}

impl<U: EffectParams, K: EffectKind> fmt::Debug for EffectPaint<U, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EffectPaint")
            .field("name", &self.name)
            .field("read", &self.read)
            .field("images", &self.images)
            .finish_non_exhaustive()
    }
}

impl<S: ClosedShape, U: EffectParams, K: EffectKind> sealed::DrawWith<EffectPaint<U, K>> for S {
    type Prepared = EffectPaint<U, K>;

    fn prepare(paint: EffectPaint<U, K>) -> EffectPaint<U, K> {
        paint
    }

    #[track_caller]
    fn check(&self, paint: &EffectPaint<U, K>) {
        self.check_effect(K::erase(&paint.read));
    }

    fn draw<'a>(&'a self, paint: &'a EffectPaint<U, K>) -> Draw<'a> {
        Draw::Closed {
            geometry: self.closed_geometry(),
            paint: ClosedPaintRef::Effect(paint.erased()),
        }
    }
}

/// An effect over a rect, which bounds it by its corners.
impl<U: EffectParams, K: EffectKind> PaintedBy<EffectPaint<U, K>> for RectShape {}

/// An effect over a circle: its `EffectInput` holds the circle's square, its corners each half its
/// side.
impl<U: EffectParams, K: EffectKind> PaintedBy<EffectPaint<U, K>> for CircleShape {}

/// An effect over a triangle: its `EffectInput` holds the triangle's covering rect, with no corners,
/// and palantir clips the effect to the triangle. [`Recorder::add_shape`](crate::widget::Recorder::add_shape) panics
/// on one that paints past the triangle: its halo would need corners the effect reads none of.
impl<U: EffectParams, K: EffectKind> PaintedBy<EffectPaint<U, K>> for TriangleShape {}

impl<U: EffectParams, K: EffectKind> EffectPaint<U, K> {
    fn erased(&self) -> ErasedEffectPaint<'_> {
        let Self {
            name,
            params,
            read,
            images,
        } = self;
        ErasedEffectPaint {
            name: name.checked(),
            params: bytemuck::bytes_of(params),
            read: K::erase(read),
            images,
        }
    }
}

/// An [`EffectPaint`] with its parameter type and kind erased, as a [`Draw`] holds it, so its
/// lowering compiles once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ErasedEffectPaint<'a> {
    pub(crate) name: CheckedEffectName,
    pub(crate) params: &'a [u8],
    pub(crate) read: ErasedRead<'a>,
    pub(crate) images: &'a [Option<ImageHandle>; MAX_IMAGE_SLOTS as usize],
}
