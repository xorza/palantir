//! [`WindowLook`]: what the last record said of its window, and what follows from it.

use std::mem;

use crate::animation::motion_role::MotionRole;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::host_facts::HostFacts;
use crate::ui::resolved_preferences::ResolvedPreferences;
use crate::ui::window::window_clock::WindowClock;
use crate::ui::window::window_theme::{Motion, WindowTheme};
use crate::ui::window_settings::WindowSettings;

/// The one home of a window's look: the settings its record said, the preferences they and the
/// host's facts come to, and the theme it shows. Each write goes through [`Self::set`] or
/// [`Self::follow`], so no part falls behind another.
#[derive(Debug)]
pub struct WindowLook {
    /// What the last record said of its window. What it shows of the themes is [`Self::theme`]'s.
    pub(crate) settings: WindowSettings,
    /// The preferences the frame runs under, resolved as it opens and as its record says its
    /// settings.
    pub preferences: ResolvedPreferences,
    /// This window's theme for each scheme, the scheme it shows and the transition between them.
    pub theme: WindowTheme,
}

impl WindowLook {
    pub(crate) fn new(facts: &HostFacts) -> Self {
        let settings = WindowSettings::default();
        let preferences = facts.resolve(settings.preferences);
        Self {
            settings,
            preferences,
            theme: WindowTheme::new(preferences.scheme),
        }
    }

    /// Follow `settings`, as the record of the frame `clock` runs says them. Whether what the window
    /// shows moved.
    pub(crate) fn set(
        &mut self,
        settings: WindowSettings,
        facts: &HostFacts,
        clock: &WindowClock,
    ) -> bool {
        let preferences = facts.resolve(settings.preferences);
        let held = mem::replace(&mut self.preferences, preferences);
        let motion = self.theme_motion(clock.render_frame_idx(), clock);
        let mut moved = held != preferences
            || settings.user_scale != self.settings.user_scale
            || settings.debug_overlay != self.settings.debug_overlay;
        for (scheme, held, theme) in [
            (ColorScheme::Light, &self.settings.light, &settings.light),
            (ColorScheme::Dark, &self.settings.dark, &settings.dark),
        ] {
            if !held.is_same(theme) {
                moved |= self.theme.set(scheme, theme, motion);
            }
        }
        self.theme.adopt(preferences.scheme, motion);
        self.settings = settings;
        moved
    }

    /// Take up what the system answers now, under the preferences the last record said, and move the
    /// theme on by the time of the frame `clock` opened.
    pub(crate) fn follow(&mut self, facts: &HostFacts, clock: &WindowClock) {
        self.preferences = facts.resolve(self.settings.preferences);
        // The system answered after the frame before started.
        let motion = self.theme_motion(clock.render_frame_idx() - 1, clock);
        self.theme.advance(clock.dt(), motion);
        self.theme.adopt(self.preferences.scheme, motion);
    }

    /// Whether a change of the shown theme made in render frame `changed_in`, or after it and before
    /// the next, may animate. Not before the window's second frame: a change before or during the
    /// first lands on a window that showed nothing, and one right after it is the system's first
    /// answer (`SystemFollow::start`'s timeout).
    const fn theme_motion(&self, changed_in: u64, clock: &WindowClock) -> Motion {
        if !self.motion_snaps(MotionRole::Decorative, clock) && changed_in > 1 {
            Motion::Animate
        } else {
            Motion::Snap
        }
    }

    /// Whether a value transition of `role` lands on its end this frame: a decorative one while
    /// motion is reduced, or power is and the motion preference follows the system
    /// ([`ResolvedPreferences::transitions`]); any one when the window shows again after a hidden
    /// span, where a motion that ran unseen would finish late.
    #[inline]
    pub(crate) const fn motion_snaps(&self, role: MotionRole, clock: &WindowClock) -> bool {
        clock.is_shown_again()
            || (matches!(role, MotionRole::Decorative) && self.preferences.transitions.is_reduced())
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::theme::loaded_theme::LoadedTheme;
    use crate::theme::theme_part::ThemePart;
    use crate::theme::theme_set::ThemeSet;
    use crate::ui::window::window_look::WindowLook;

    impl WindowLook {
        /// [`WindowTheme::edit`](crate::ui::window::window_theme::WindowTheme), of a window that
        /// counts as given the theme, so the next one set, the stock one among them, ends the edit.
        pub(crate) fn edit_theme(&mut self) -> &mut ThemeSet {
            let scheme = self.theme.scheme();
            *self.settings.theme_mut(scheme) = LoadedTheme::new(self.theme.get(scheme).clone());
            self.theme.edit()
        }

        /// The shown theme's `T`, as [`Self::edit_theme`].
        pub(crate) fn edit_part<T: ThemePart>(&mut self) -> &mut T {
            self.theme.part::<T>();
            self.edit_theme().part_mut()
        }
    }
}
