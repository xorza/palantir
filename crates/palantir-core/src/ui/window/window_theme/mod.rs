//! [`WindowTheme`]: a window's themes, the scheme it shows, and the blend while the shown one
//! moves.

use std::mem;
use std::rc::Rc;

use crate::theme::base_theme::BaseTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::loaded_theme::LoadedTheme;
use crate::theme::part_slot::PartSlot;
use crate::theme::theme_part::ThemePart;
use crate::theme::theme_set::ThemeSet;
use crate::ui::window::theme_pair::ThemePair;
use crate::ui::window::theme_transition::ThemeTransition;

/// Whether a change of the shown theme may run under the new theme's spec or lands at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motion {
    Animate,
    Snap,
}

/// A window's theme for each scheme, the scheme it shows, the blend while the shown theme moves,
/// and the epoch a recorded tree compares with. Every change of what [`Self::shown`] returns
/// moves the epoch, here and nowhere else, so a frame can tell its tree was recorded under another
/// theme (`RecordBaseline`).
///
/// A window learns a part as a widget first reads it, or with a theme that holds it, and from then
/// on every theme it holds has that part.
#[derive(Debug)]
pub struct WindowTheme {
    pair: ThemePair,
    /// Where a set theme is put together; it holds no part between two.
    spare: ThemeSet,
    transition: ThemeTransition,
    /// The scheme this frame shows, resolved once at its start so a frame never mixes two.
    scheme: ColorScheme,
    epoch: u32,
    /// Whether the pair is new since [`Self::take_replaced`] last handed it out: a set replaced
    /// either theme, or the window learned a part.
    replaced: bool,
}

impl WindowTheme {
    /// Each scheme's stock theme, showing `scheme`.
    pub(crate) fn new(scheme: ColorScheme) -> Self {
        Self {
            pair: ThemePair::stock(),
            spare: ThemeSet::new(BaseTheme::stock(scheme)),
            transition: ThemeTransition::default(),
            scheme,
            epoch: 0,
            replaced: true,
        }
    }

    /// The blend while a transition runs, else the shown scheme's theme.
    #[inline]
    pub fn shown(&self) -> &ThemeSet {
        match self.transition.shown() {
            Some(blend) => blend,
            None => self.target(),
        }
    }

    /// The theme shown at rest.
    const fn target(&self) -> &ThemeSet {
        self.get(self.scheme)
    }

    /// What the window shows of the theme of `scheme`.
    pub(crate) const fn get(&self, scheme: ColorScheme) -> &ThemeSet {
        &self.pair.get(scheme).set
    }

    /// The theme the window holds for `scheme`, as it was given.
    pub(crate) const fn given(&self, scheme: ColorScheme) -> &LoadedTheme {
        &self.pair.get(scheme).given
    }

    /// The shown theme's `T`, which the window learns on its first read.
    #[inline]
    pub(crate) fn part<T: ThemePart>(&mut self) -> Rc<T> {
        match self.shown().part() {
            Some(part) => part,
            None => self.learn_stock(),
        }
    }

    /// Learn `T` from its stock look. Apart from [`Self::part`], which each widget's record holds a
    /// copy of.
    #[cold]
    #[inline(never)]
    fn learn_stock<T: ThemePart>(&mut self) -> Rc<T> {
        self.learn(&PartSlot::new(T::stock(self.scheme)));
        self.shown().part().expect("a learned part is in every set")
    }

    /// Hold a part of the type `slot` does in every theme from now on.
    #[cold]
    fn learn(&mut self, slot: &PartSlot) {
        for scheme in ColorScheme::ALL {
            self.pair.get_mut(scheme).learn(slot);
        }
        let target = &self.pair.get(self.scheme).set;
        let slot = target.slot_like(slot).expect("just learned");
        self.transition.learn(slot);
        self.replaced = true;
    }

    pub(crate) const fn scheme(&self) -> ColorScheme {
        self.scheme
    }

    pub const fn epoch(&self) -> u32 {
        self.epoch
    }

    /// Whether a transition runs, which owes the next frame.
    pub fn is_moving(&self) -> bool {
        self.transition.shown().is_some()
    }

    /// Hold `theme` for `scheme`. Where it is the one shown, a transition starts or turns under
    /// [`Motion::Animate`] and a moving spec, else the theme lands. A theme equal to the held one is
    /// no change, as Flutter's `AnimatedTheme` compares `ThemeData` by value, so an app that loads
    /// its theme anew for each record still idles.
    /// Returns whether the shown target changed.
    pub(crate) fn set(&mut self, scheme: ColorScheme, theme: &LoadedTheme, motion: Motion) -> bool {
        if self.pair.get(scheme).given.is_same(theme) {
            return false;
        }
        for slot in theme.get().map_or(&[][..], ThemeSet::slots) {
            if self.target().slot_like(slot).is_none() {
                self.learn(slot);
            }
        }
        let held = self.pair.get_mut(scheme);
        held.resolve(theme, &mut self.spare);
        held.given = theme.clone();
        let changed = held.set != self.spare;
        if changed {
            mem::swap(&mut held.set, &mut self.spare);
            self.replaced = true;
            if scheme == self.scheme {
                let (old, new) = (&self.spare, &held.set);
                if follow(&mut self.transition, old, new, motion) {
                    self.bump();
                }
            }
        }
        self.spare.release();
        changed && scheme == self.scheme
    }

    /// Both themes, once after a set replaced either or the window learned a part: what the frame
    /// wants the press and material effects of ([`WindowSettings`](crate::WindowSettings)).
    /// A theme the app replaces in its first frame is never handed out, so its effects build
    /// nothing.
    pub(crate) fn take_replaced(&mut self) -> Option<[&ThemeSet; 2]> {
        if !mem::take(&mut self.replaced) {
            return None;
        }
        Some(ColorScheme::ALL.map(|scheme| self.get(scheme)))
    }

    /// At a frame's start, after its clock: move a transition `dt` seconds on, or land it under
    /// [`Motion::Snap`].
    pub(crate) fn advance(&mut self, dt: f32, motion: Motion) {
        let moved = match motion {
            Motion::Snap => self.transition.snap(),
            Motion::Animate => self.transition.advance(dt, &self.pair.get(self.scheme).set),
        };
        if moved {
            self.bump();
        }
    }

    /// Show `scheme` from here on. A change starts its transition at the theme shown, so the frame
    /// that adopts it shows no step yet; two schemes that hold equal themes change nothing shown.
    pub(crate) fn adopt(&mut self, scheme: ColorScheme, motion: Motion) {
        if scheme == self.scheme {
            return;
        }
        let (old, new) = (&self.pair.get(self.scheme).set, &self.pair.get(scheme).set);
        self.scheme = scheme;
        if old != new && follow(&mut self.transition, old, new, motion) {
            self.bump();
        }
    }

    const fn bump(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
}

/// The shown target moved from `old` to `new`: start or turn `transition`, which shows `old` this
/// frame, or land the new theme, as it does under an instant spec. Returns whether it landed.
fn follow(
    transition: &mut ThemeTransition,
    old: &ThemeSet,
    new: &ThemeSet,
    motion: Motion,
) -> bool {
    if motion == Motion::Animate && !new.base().transition.is_instant() {
        transition.follow(old, new);
        return false;
    }
    transition.snap();
    true
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::theme::loaded_theme::LoadedTheme;
    use crate::theme::theme_part::ThemePart;
    use crate::theme::theme_set::ThemeSet;
    use crate::ui::window::window_theme::WindowTheme;

    impl WindowTheme {
        /// The shown scheme's theme, for an in-place edit, ending any transition. Copy-on-write,
        /// so a part a widget holds keeps its values. The window counts as given it, so the next
        /// theme set, the stock one among them, ends the edit.
        pub(crate) fn edit(&mut self) -> &mut ThemeSet {
            self.transition.snap();
            self.bump();
            self.replaced = true;
            let held = self.pair.get_mut(self.scheme);
            held.given = LoadedTheme::new(held.set.clone());
            &mut held.set
        }

        /// The shown theme's `T`, as [`Self::edit`].
        pub(crate) fn edit_part<T: ThemePart>(&mut self) -> &mut T {
            self.part::<T>();
            self.edit().part_mut()
        }
    }
}

#[cfg(test)]
mod tests;
