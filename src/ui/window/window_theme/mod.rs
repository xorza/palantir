//! [`WindowTheme`]: a window's themes, the scheme it shows, and the blend while the shown one
//! moves.

use std::mem;
use std::rc::Rc;

use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::loaded_theme::LoadedTheme;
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
#[derive(Debug)]
pub(crate) struct WindowTheme {
    /// Refcounted so a widget can hold the theme across the `&mut Recorder` its `show` takes; cloning
    /// the bundle per widget per frame would be a large copy.
    pair: ThemePair,
    /// What a [`LoadedTheme`] that holds no theme of its own stands for.
    stock: ThemePair,
    transition: ThemeTransition,
    /// The scheme this frame shows, resolved once at its start so a frame never mixes two.
    scheme: ColorScheme,
    epoch: u32,
    /// Whether the pair is new since [`Self::take_replaced`] last handed it out: the stock pair at
    /// the start, whose floats wear the stock frost, or a set that replaced either theme.
    replaced: bool,
}

impl WindowTheme {
    /// Each scheme's stock theme, showing `scheme`.
    pub(crate) fn new(scheme: ColorScheme) -> Self {
        let stock = ThemePair::stock();
        Self {
            pair: stock.clone(),
            stock,
            transition: ThemeTransition::default(),
            scheme,
            epoch: 0,
            replaced: true,
        }
    }

    /// The blend while a transition runs, else the shown scheme's theme.
    pub(crate) const fn shown(&self) -> &Rc<Theme> {
        match self.transition.shown() {
            Some(blend) => blend,
            None => self.pair.get(self.scheme),
        }
    }

    pub(crate) const fn get(&self, scheme: ColorScheme) -> &Rc<Theme> {
        self.pair.get(scheme)
    }

    pub(crate) const fn scheme(&self) -> ColorScheme {
        self.scheme
    }

    pub(crate) const fn epoch(&self) -> u32 {
        self.epoch
    }

    /// Whether a transition runs, which owes the next frame.
    pub(crate) const fn is_moving(&self) -> bool {
        self.transition.shown().is_some()
    }

    /// Hold `theme` for `scheme`. Where it is the one shown, a transition starts or turns under
    /// [`Motion::Animate`] and a moving spec, else the theme lands. A theme equal to the held one is
    /// no change, as Flutter's `AnimatedTheme` compares `ThemeData` by value, so an app that loads
    /// its theme anew for each record still idles.
    /// Returns whether the shown target changed.
    pub(crate) fn set(&mut self, scheme: ColorScheme, theme: &LoadedTheme, motion: Motion) -> bool {
        let theme = theme.get().unwrap_or_else(|| self.stock.get(scheme));
        let slot = self.pair.get_mut(scheme);
        if Rc::ptr_eq(slot, theme) {
            return false;
        }
        let equal = **slot == **theme;
        let old = mem::replace(slot, Rc::clone(theme));
        if equal {
            return false;
        }
        self.replaced = true;
        let shown = scheme == self.scheme;
        if shown {
            self.follow(old, motion);
        }
        shown
    }

    /// Both themes, once at the start and once after a set replaced either: what the frame
    /// wants the press and material effects of ([`WindowSettings`](crate::WindowSettings)).
    /// A theme the app replaces in its first frame is never handed out, so its effects build
    /// nothing.
    pub(crate) fn take_replaced(&mut self) -> Option<[&Rc<Theme>; 2]> {
        if !mem::take(&mut self.replaced) {
            return None;
        }
        Some([
            self.pair.get(ColorScheme::Light),
            self.pair.get(ColorScheme::Dark),
        ])
    }

    /// At a frame's start, after its clock: move a transition `dt` seconds on, or land it under
    /// [`Motion::Snap`].
    pub(crate) fn advance(&mut self, dt: f32, motion: Motion) {
        let moved = match motion {
            Motion::Snap => self.transition.snap(),
            Motion::Animate => self.transition.advance(dt, self.pair.get(self.scheme)),
        };
        if moved {
            self.bump();
        }
    }

    /// Show `scheme` from here on. A change starts its transition at the theme shown, so the frame
    /// that adopts it shows no step yet; two schemes that hold one theme change nothing shown.
    pub(crate) fn adopt(&mut self, scheme: ColorScheme, motion: Motion) {
        if scheme == self.scheme {
            return;
        }
        let old = Rc::clone(self.pair.get(self.scheme));
        self.scheme = scheme;
        if !Rc::ptr_eq(&old, self.pair.get(scheme)) {
            self.follow(old, motion);
        }
    }

    /// The shown target moved from `old` to the shown scheme's theme: start or turn a transition,
    /// which shows `old` this frame, or land the new theme, as it does under an instant spec.
    fn follow(&mut self, old: Rc<Theme>, motion: Motion) {
        let new = self.pair.get(self.scheme);
        if motion == Motion::Animate && !new.transition.is_instant() {
            self.transition.follow(old, new);
        } else {
            self.transition.snap();
            self.bump();
        }
    }

    const fn bump(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::theme::Theme;
    use crate::ui::window::window_theme::WindowTheme;
    use std::rc::Rc;

    impl WindowTheme {
        /// The shown scheme's theme, for an in-place edit, ending any transition. Copy-on-write,
        /// so a handle from [`Self::shown`] keeps its values.
        pub(crate) fn edit(&mut self) -> &mut Theme {
            self.transition.snap();
            self.bump();
            self.replaced = true;
            Rc::make_mut(self.pair.get_mut(self.scheme))
        }
    }
}

#[cfg(test)]
mod tests;
