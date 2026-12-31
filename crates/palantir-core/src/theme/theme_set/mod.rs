//! [`ThemeSet`]: a whole theme, a base and the parts beside it.

use crate::effect::effect_registry::{EffectRegistry, MaterialFit};
use crate::primitives::effect::effect_kind::ColorEffect;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::effect_types::EffectTypes;
use crate::primitives::effect::press_params::PressParams;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::paint::material::material_effect::MaterialEffect;
use crate::theme::base_theme::BaseTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::error::ThemeError;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::theme::theme_part::{ErasedPart, ThemePart};
use crate::theme::theme_slots::{ThemeSlot, ThemeSlots as _, ThemeText};
use std::any::{Any, TypeId};
use std::rc::Rc;

/// A whole theme: a [`BaseTheme`], and one [`ThemePart`] of each type whose look the app sets. A
/// part a widget reads and the set lacks shows its [`ThemePart::stock`].
///
/// [`Assets::load_theme`](crate::Assets::load_theme) checks one for a window to show. Two sets are
/// equal when they hold equal parts, in any order.
///
/// # Blending
///
/// A window blends two themes part by part, as Flutter's `ThemeData.lerp` does: colors, lengths,
/// spacings, radii and font sizes blend, and a value with no blend switches at `t = 0.5`. A text
/// axis one end leaves to the ambient style blends from what that end shows.
#[derive(Clone, Debug)]
pub struct ThemeSet {
    base: BaseTheme,
    parts: Vec<PartSlot>,
}

/// One part, with its type to find it by. Shared, as a widget holds its part across the
/// `&mut Recorder` it records with, and a copy per widget would be a large one.
#[derive(Clone, Debug)]
pub(crate) struct PartSlot {
    id: TypeId,
    part: Rc<dyn ErasedPart>,
}

const TEXT_SCALE_ERROR: &str = "text scale factor must be finite and positive";
const SCALED_TEXT_METRICS_ERROR: &str = "text scale would make font size or line height invalid";

impl PartSlot {
    pub(crate) fn new<T: ThemePart>(part: T) -> Self {
        Self {
            id: TypeId::of::<T>(),
            part: Rc::new(part),
        }
    }

    /// The part to write, as a copy of its own where something else holds it.
    fn writable(&mut self) -> &mut dyn ErasedPart {
        if Rc::get_mut(&mut self.part).is_none() {
            self.part = self.part.copy();
        }
        Rc::get_mut(&mut self.part).expect("a part of its own")
    }

    /// Hold the values of `from`, in this slot's own buffers where nothing else holds them.
    fn fill(&mut self, from: &Self) {
        match Rc::get_mut(&mut self.part) {
            Some(part) if self.id == from.id => part.copy_from(&*from.part),
            _ => *self = from.copied(),
        }
    }

    fn copied(&self) -> Self {
        Self {
            id: self.id,
            part: self.part.copy(),
        }
    }

    /// The stock part of the same type.
    pub(crate) fn stock_of(&self, scheme: ColorScheme) -> Self {
        Self {
            id: self.id,
            part: self.part.stock_of(scheme),
        }
    }
}

impl PartialEq for PartSlot {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && (Rc::ptr_eq(&self.part, &other.part) || self.part.equals(&*other.part))
    }
}

impl PartialEq for ThemeSet {
    fn eq(&self, other: &Self) -> bool {
        self.base == other.base
            && self.parts.len() == other.parts.len()
            && self
                .parts
                .iter()
                .all(|slot| other.slot_like(slot) == Some(slot))
    }
}

impl ThemeSet {
    /// `base` alone, so each part shows its stock look.
    pub const fn new(base: BaseTheme) -> Self {
        Self {
            base,
            parts: Vec::new(),
        }
    }

    /// Hold `part`, in place of the one of its type the set holds.
    #[must_use]
    pub fn with<T: ThemePart>(mut self, part: T) -> Self {
        let slot = PartSlot::new(part);
        match self.parts.iter_mut().find(|held| held.id == slot.id) {
            Some(held) => *held = slot,
            None => self.parts.push(slot),
        }
        self
    }

    /// Multiply every font size of the base and of each part by `factor`. Relative and composing;
    /// colors, spacing and chrome are untouched. A part the set lacks shows its stock sizes.
    ///
    /// # Panics
    ///
    /// Panics if `factor` is not finite and positive, or would push a font size or line height
    /// outside what the shaper accepts. Checked before the first write.
    #[track_caller]
    pub fn scale_text(&mut self, factor: f32) {
        assert!(factor.is_finite() && factor > 0.0, "{TEXT_SCALE_ERROR}");
        assert!(
            self.refused_face(factor).is_none(),
            "{SCALED_TEXT_METRICS_ERROR}"
        );
        let scale = |px: f32| px * factor;
        self.each_text_mut(&mut |text| match text {
            ThemeText::Style(style) => style.font_size = scale(style.font_size),
            ThemeText::Overrides(o) => o.font_size = o.font_size.map(scale),
            ThemeText::Size(size) => *size = scale(*size),
        });
    }

    /// What the set shows whichever widgets are in a window.
    pub const fn base(&self) -> &BaseTheme {
        &self.base
    }

    pub(crate) fn slots(&self) -> &[PartSlot] {
        &self.parts
    }

    /// The slot that holds a part of the type `slot` does.
    pub(crate) fn slot_like(&self, slot: &PartSlot) -> Option<&PartSlot> {
        self.slot(slot.id)
    }

    /// The set's `T`, `None` where it holds none, so a window shows its [`ThemePart::stock`].
    #[inline]
    pub fn part<T: ThemePart>(&self) -> Option<Rc<T>> {
        let part: Rc<dyn Any> = Rc::<dyn ErasedPart>::clone(&self.slot(TypeId::of::<T>())?.part);
        Some(part.downcast().expect("a slot is found by its part's type"))
    }

    #[inline]
    fn slot(&self, id: TypeId) -> Option<&PartSlot> {
        self.parts.iter().find(|slot| slot.id == id)
    }

    /// Hold `base` and no part, the list's capacity kept.
    pub(crate) fn restart(&mut self, base: &BaseTheme) {
        self.base.clone_from(base);
        self.parts.clear();
    }

    /// Let go of each part, the list's capacity kept.
    pub(crate) fn release(&mut self) {
        self.parts.clear();
    }

    /// Hold `slot` after the others. The set holds no part of its type.
    pub(crate) fn push(&mut self, slot: PartSlot) {
        debug_assert!(self.slot_like(&slot).is_none(), "one part of each type");
        self.parts.push(slot);
    }

    /// Hold a copy of `slot` of its own, after the others.
    pub(crate) fn push_copy(&mut self, slot: &PartSlot) {
        self.push(slot.copied());
    }

    /// Hold the parts of `from`, shared with it.
    pub(crate) fn share(&mut self, from: &Self) {
        self.base.clone_from(&from.base);
        self.parts.clone_from(&from.parts);
    }

    /// Hold the values of `from`, each part in a buffer of its own, kept where nothing else holds it.
    pub(crate) fn fill(&mut self, from: &Self) {
        self.base.clone_from(&from.base);
        self.parts.truncate(from.parts.len());
        for (at, slot) in from.parts.iter().enumerate() {
            match self.parts.get_mut(at) {
                Some(held) => held.fill(slot),
                None => self.parts.push(slot.copied()),
            }
        }
    }

    /// Become the blend of `from` and `to` at `t`, whose text axes are shared
    /// ([`Self::share_text_axes`]). All three hold the same parts in the same order.
    pub(crate) fn blend(&mut self, from: &Self, to: &Self, t: f32) {
        BaseTheme::lerp_into(&from.base, &to.base, t, &mut self.base);
        for ((slot, from), to) in self.parts.iter_mut().zip(&from.parts).zip(&to.parts) {
            slot.writable().blend(&*from.part, &*to.part, t);
        }
    }

    /// Give each end of a blend the text axes only the other end's overrides name, from its own
    /// [`BaseTheme::text`], so the blend runs from what each end shows. What either end shows is
    /// unchanged. Both hold the same parts in the same order; `scratch` holds nothing between calls.
    pub(crate) fn share_text_axes(
        from: &mut Self,
        to: &mut Self,
        scratch: &mut Vec<TextStyleOverrides>,
    ) {
        let (ambient_from, ambient_to) = (from.base.text, to.base.text);
        scratch.clear();
        from.each_slot(&mut |slot| {
            if let ThemeSlot::Overrides(o) = slot {
                scratch.push(*o);
            }
        });
        let mut shared = scratch.iter_mut();
        to.each_text_mut(&mut |text| {
            if let ThemeText::Overrides(to) = text {
                shared
                    .next()
                    .expect("every value of a part has as many text slots")
                    .share_axes(&ambient_from, to, &ambient_to);
            }
        });
        let mut shared = scratch.iter();
        from.each_text_mut(&mut |text| {
            if let ThemeText::Overrides(from) = text {
                *from = *shared.next().expect("as many as were read");
            }
        });
    }

    /// Whether the shaper takes each face of the theme, and `effects` paints every effect it names.
    /// The first slot that fails names the error.
    pub(crate) fn check(&self, effects: &EffectRegistry) -> Result<(), ThemeError> {
        if let Some(face) = self.refused_face(1.0) {
            return Err(ThemeError::Face {
                font_size: face.font_size,
                line_height_factor: face.line_height_factor,
            });
        }
        let mut checked = Ok(());
        self.each_slot(&mut |slot| {
            if checked.is_ok() {
                checked = match slot {
                    ThemeSlot::Press(press) => check_press(press.effect, effects),
                    ThemeSlot::Material(material) => check_material(material.effect, effects),
                    ThemeSlot::Style(_) | ThemeSlot::Overrides(_) | ThemeSlot::Size(_) => Ok(()),
                };
            }
        });
        checked
    }

    /// The first text slot, its font sizes scaled by `factor`, that makes a face the shaper refuses.
    /// An override valid alone can make one, as a leading factor of 1e-6 over a 14 px ambient makes
    /// a 1.4e-5 px line.
    fn refused_face(&self, factor: f32) -> Option<TextStyle> {
        let scale = |px: f32| px * factor;
        let ambient = self
            .base
            .text
            .with_font_size(scale(self.base.text.font_size));
        let mut refused = None;
        self.each_slot(&mut |slot| {
            let face = match slot {
                ThemeSlot::Style(style) => style.with_font_size(scale(style.font_size)),
                ThemeSlot::Overrides(o) => TextStyleOverrides {
                    font_size: o.font_size.map(scale),
                    ..*o
                }
                .apply(&ambient),
                ThemeSlot::Size(size) => ambient.with_font_size(scale(size)),
                ThemeSlot::Press(_) | ThemeSlot::Material(_) => return,
            };
            if refused.is_none() && !face.metrics_valid() {
                refused = Some(face);
            }
        });
        refused
    }

    /// Visits each slot of the base and then of each part.
    pub(crate) fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        self.base.each_slot(visit);
        for slot in &self.parts {
            slot.part.each_slot(visit);
        }
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        self.base.each_text_mut(visit);
        for slot in &mut self.parts {
            slot.writable().each_text_mut(visit);
        }
    }
}

fn check_press(name: EffectName<PressParams>, effects: &EffectRegistry) -> Result<(), ThemeError> {
    match effects.types_of(name.erased()) {
        None => Err(ThemeError::UnloadedPress(name)),
        Some(types) if types != EffectTypes::of::<PressParams, ColorEffect>() => {
            Err(ThemeError::NotPress(name))
        }
        Some(_) => Ok(()),
    }
}

fn check_material(effect: MaterialEffect, effects: &EffectRegistry) -> Result<(), ThemeError> {
    let got = effect.count();
    match effects.material_fit(effect) {
        MaterialFit::Unloaded => Err(ThemeError::UnloadedMaterial(effect)),
        MaterialFit::NotMaterial => Err(ThemeError::NotMaterial(effect)),
        MaterialFit::Lanes(want) if want != got => {
            Err(ThemeError::MaterialParams { effect, want, got })
        }
        MaterialFit::Lanes(_) => Ok(()),
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::theme::base_theme::BaseTheme;
    use crate::theme::theme_part::ThemePart;
    use crate::theme::theme_set::{PartSlot, ThemeSet};
    use std::any::{Any, TypeId};

    impl ThemeSet {
        pub(crate) const fn base_mut(&mut self) -> &mut BaseTheme {
            &mut self.base
        }

        /// The set's `T` to write.
        pub(crate) fn part_mut<T: ThemePart>(&mut self) -> &mut T {
            let slot = self
                .parts
                .iter_mut()
                .find(|slot| slot.id == TypeId::of::<T>())
                .expect("a part the window knows");
            let part: &mut dyn Any = PartSlot::writable(slot);
            part.downcast_mut().expect("a slot is found by its type")
        }

        /// The blend a window shows at `t` on its way from `from` to `to`, which hold the same parts
        /// in the same order.
        #[must_use]
        pub fn blend_of(from: &Self, to: &Self, t: f32) -> Self {
            let (mut shared_from, mut shared_to) = (from.clone(), to.clone());
            Self::share_text_axes(&mut shared_from, &mut shared_to, &mut Vec::new());
            let mut blend = from.clone();
            blend.blend(&shared_from, &shared_to, t);
            blend
        }
    }
}

#[cfg(test)]
mod tests;
