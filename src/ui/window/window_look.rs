//! [`WindowLook`]: what the last record said of its window, and what follows from it.

use std::mem;
use std::rc::Rc;

use crate::animation::motion_role::MotionRole;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::loaded_theme::LoadedTheme;
use crate::ui::host_facts::HostFacts;
use crate::ui::resolved_preferences::ResolvedPreferences;
use crate::ui::window::window_clock::WindowClock;
use crate::ui::window::window_theme::{Motion, WindowTheme};
use crate::ui::window_settings::WindowSettings;

/// The one home of a window's look: the settings its record said, the preferences they and the
/// host's facts come to, and the theme it shows. Each write goes through [`Self::set`] or
/// [`Self::follow`], so no part falls behind another.
#[derive(Debug)]
pub(crate) struct WindowLook {
    /// What the last record said of its window. Its themes are read from [`Self::theme`], which
    /// knows the one a `LoadedTheme` of none stands for.
    pub(crate) settings: WindowSettings,
    /// The preferences the frame runs under, resolved as it opens and as its record says its
    /// settings.
    pub(crate) preferences: ResolvedPreferences,
    /// This window's theme for each scheme, the scheme it shows and the transition between them.
    pub(crate) theme: WindowTheme,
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
        for (scheme, theme) in [
            (ColorScheme::Light, &settings.light),
            (ColorScheme::Dark, &settings.dark),
        ] {
            moved |= self.theme.set(scheme, theme, motion);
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

    /// The settings the window holds.
    pub(crate) fn held_settings(&self) -> WindowSettings {
        WindowSettings {
            light: LoadedTheme::new(Rc::clone(self.theme.get(ColorScheme::Light))),
            dark: LoadedTheme::new(Rc::clone(self.theme.get(ColorScheme::Dark))),
            ..self.settings.clone()
        }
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
