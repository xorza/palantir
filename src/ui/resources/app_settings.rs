//! What the system reports and the host's builder sets for every window, and the one signal that
//! says it moved.

use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::theme::color_scheme::ColorScheme;
use crate::ui::loop_policy::LoopPolicy;
use crate::ui::resolved_preferences::ResolvedPreferences;
use crate::ui::ui_preferences::UiPreferences;
use std::cell::Cell;
use std::time::Duration;

/// What every window of a host shares beside its loads, held once in
/// [`UiResources`](crate::ui::resources::UiResources), and whether any moved since the host last
/// asked: a write raises the signal and the host's [`Self::take_change`] repaints the windows
/// that did not record. Writing the held value is not a change. Each setter returns whether its
/// value moved, so a host with no such loop asks for the frame. Refused: a signal per setting, which
/// the host must take one by one and OR, and a new setting's could be missed; the app's own
/// settings, which each record says of its window
/// ([`WindowSettings`](crate::ui::window_settings::WindowSettings)).
#[derive(Debug)]
pub(crate) struct AppSettings {
    /// The scheme the system reports, which the winit host writes.
    system_color_scheme: Cell<Option<ColorScheme>>,
    /// Whether the system asks for less transparency and motion and its power-saver mode is on;
    /// full where nothing reports one.
    system_reductions: Cell<Reductions>,
    /// How soon a second press on the same target makes a double click: the platform's, where the
    /// winit host reads one, else [`DOUBLE_CLICK_INTERVAL`].
    double_click_interval: Cell<Duration>,
    /// Whether axis-aligned paint edges snap to physical pixels in every window; the host's
    /// builder sets it.
    pixel_snap: Cell<bool>,
    /// What a loop of the app's gets; the host's builder sets it, and no frame reads another.
    loop_policy: Cell<LoopPolicy>,
    changed: Cell<bool>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            system_color_scheme: Cell::default(),
            system_reductions: Cell::default(),
            double_click_interval: Cell::new(DOUBLE_CLICK_INTERVAL),
            pixel_snap: Cell::new(true),
            loop_policy: Cell::default(),
            changed: Cell::default(),
        }
    }
}

impl AppSettings {
    pub(crate) const fn pixel_snap(&self) -> bool {
        self.pixel_snap.get()
    }

    pub(crate) fn set_pixel_snap(&self, pixel_snap: bool) -> bool {
        self.write(&self.pixel_snap, pixel_snap)
    }

    pub(crate) const fn loop_policy(&self) -> LoopPolicy {
        self.loop_policy.get()
    }

    pub(crate) fn set_loop_policy(&self, policy: LoopPolicy) {
        self.loop_policy.set(policy);
    }

    pub(crate) const fn system_color_scheme(&self) -> Option<ColorScheme> {
        self.system_color_scheme.get()
    }

    pub(crate) fn set_system_color_scheme(&self, scheme: Option<ColorScheme>) -> bool {
        self.write(&self.system_color_scheme, scheme)
    }

    pub(crate) const fn system_reductions(&self) -> Reductions {
        self.system_reductions.get()
    }

    pub(crate) fn set_system_reductions(&self, reductions: Reductions) -> bool {
        self.write(&self.system_reductions, reductions)
    }

    /// The preferences every window runs under now, each resolved against the system's report, the
    /// one place they are resolved. A frame fixes them at its start (`FrameRuntime::preferences`).
    pub(crate) const fn resolve(&self, preferences: UiPreferences) -> ResolvedPreferences {
        let system = self.system_reductions();
        let power = preferences.power.resolve(system.power);
        let scheme = match self.system_color_scheme() {
            Some(scheme) => scheme,
            None => ColorScheme::FALLBACK,
        };
        ResolvedPreferences {
            scheme: preferences.scheme.resolve(scheme),
            reductions: Reductions {
                transparency: preferences.transparency.resolve(Reduction::of(
                    power.is_reduced() || system.transparency.is_reduced(),
                )),
                motion: preferences.motion.resolve(system.motion),
                power,
            },
            transitions: preferences.motion.resolve(Reduction::of(
                power.is_reduced() || system.motion.is_reduced(),
            )),
            frame_rate: preferences.frame_rate.resolve(power),
        }
    }

    pub(crate) const fn double_click_interval(&self) -> Duration {
        self.double_click_interval.get()
    }

    pub(crate) fn set_double_click_interval(&self, interval: Duration) -> bool {
        self.write(&self.double_click_interval, interval)
    }

    #[cfg(any(test, feature = "winit"))]
    pub(crate) const fn take_change(&self) -> bool {
        self.changed.replace(false)
    }

    /// Hold `value`; returns whether it moved, so the writing window asks for its own frame.
    fn write<T: Copy + PartialEq>(&self, setting: &Cell<T>, value: T) -> bool {
        let moved = setting.replace(value) != value;
        if moved {
            self.changed.set(true);
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::preference::Preference;
    use crate::primitives::reduction::{Reduction, Reductions};
    use crate::theme::color_scheme::ColorScheme;
    use crate::ui::resources::app_settings::AppSettings;
    use crate::ui::ui_preferences::UiPreferences;
    use std::time::Duration;

    /// A real move of any setting raises the one signal, which an ask lowers; writing the held
    /// value raises nothing.
    #[test]
    fn a_move_of_any_setting_signals_once_and_a_repeat_not_at_all() {
        let settings = AppSettings::default();
        assert!(!settings.take_change(), "nothing has written yet");
        let writes: [&dyn Fn(&AppSettings) -> bool; 4] = [
            &|s| s.set_system_color_scheme(Some(ColorScheme::Dark)),
            &|s| {
                s.set_system_reductions(Reductions {
                    transparency: Reduction::Reduced,
                    motion: Reduction::Reduced,
                    power: Reduction::Unreduced,
                })
            },
            &|s| {
                s.set_system_reductions(Reductions {
                    power: Reduction::Reduced,
                    ..s.system_reductions()
                })
            },
            &|s| s.set_double_click_interval(Duration::from_millis(250)),
        ];
        for (i, write) in writes.iter().enumerate() {
            assert!(write(&settings), "setting {i} returns its move");
            assert!(settings.take_change(), "setting {i} moved");
            assert!(!settings.take_change(), "the ask lowers the signal");
            assert!(
                !write(&settings),
                "setting {i} held: the write returns no move"
            );
            assert!(!settings.take_change(), "setting {i} held: no change");
        }
    }

    /// A pick wins over the system, `System` follows it, and nothing reported is the fallback.
    #[test]
    fn a_pick_wins_over_what_the_system_reports() {
        let settings = AppSettings::default();
        let follows = UiPreferences::default();
        assert_eq!(settings.resolve(follows).scheme, ColorScheme::FALLBACK);
        settings.set_system_color_scheme(Some(ColorScheme::Dark));
        settings.set_system_reductions(Reductions {
            transparency: Reduction::Reduced,
            motion: Reduction::Reduced,
            power: Reduction::Reduced,
        });
        let picks = UiPreferences {
            scheme: Preference::Fixed(ColorScheme::Light),
            motion: Preference::Fixed(Reduction::Unreduced),
            transparency: Preference::System,
            power: Preference::Fixed(Reduction::Unreduced),
            frame_rate: Preference::System,
        };
        for (preferences, scheme, motion, power) in [
            (
                follows,
                ColorScheme::Dark,
                Reduction::Reduced,
                Reduction::Reduced,
            ),
            (
                picks,
                ColorScheme::Light,
                Reduction::Unreduced,
                Reduction::Unreduced,
            ),
        ] {
            let resolved = settings.resolve(preferences);
            assert_eq!(resolved.scheme, scheme);
            assert_eq!(resolved.reductions.motion, motion);
            assert_eq!(resolved.reductions.power, power);
            assert_eq!(resolved.reductions.transparency, Reduction::Reduced);
        }
    }

    /// Reduced power reduces transparency and the frame rate, and snaps transitions, where their
    /// preference follows the system, whichever side reduced the power; a pick by hand of any wins,
    /// and paint motion never follows power. Each row: the system's power, the power, motion,
    /// transparency and frame-rate picks, then the transitions, motion, transparency and frame rate
    /// that run, the system asking for neither motion nor transparency.
    #[test]
    fn reduced_power_reduces_what_follows_the_system() {
        use Preference::{Fixed, System};
        use Reduction::{Reduced, Unreduced as Full};
        let rows = [
            (
                Full,
                System,
                System,
                System,
                System,
                [Full, Full, Full, Full],
            ),
            (
                Reduced,
                System,
                System,
                System,
                System,
                [Reduced, Full, Reduced, Reduced],
            ),
            (
                Full,
                Fixed(Reduced),
                System,
                System,
                System,
                [Reduced, Full, Reduced, Reduced],
            ),
            (
                Reduced,
                Fixed(Full),
                System,
                System,
                System,
                [Full, Full, Full, Full],
            ),
            (
                Reduced,
                System,
                Fixed(Full),
                System,
                System,
                [Full, Full, Reduced, Reduced],
            ),
            (
                Reduced,
                System,
                System,
                Fixed(Full),
                System,
                [Reduced, Full, Full, Reduced],
            ),
            (
                Full,
                System,
                Fixed(Reduced),
                System,
                System,
                [Reduced, Reduced, Full, Full],
            ),
            (
                Reduced,
                System,
                System,
                System,
                Fixed(Full),
                [Reduced, Full, Reduced, Full],
            ),
            (
                Full,
                System,
                System,
                System,
                Fixed(Reduced),
                [Full, Full, Full, Reduced],
            ),
        ];
        for (row, (system_power, power, motion, transparency, frame_rate, want)) in
            rows.into_iter().enumerate()
        {
            let settings = AppSettings::default();
            settings.set_system_reductions(Reductions {
                transparency: Full,
                motion: Full,
                power: system_power,
            });
            let resolved = settings.resolve(UiPreferences {
                scheme: System,
                motion,
                transparency,
                power,
                frame_rate,
            });
            let [transitions, want_motion, want_transparency, want_frame_rate] = want;
            assert_eq!(resolved.transitions, transitions, "row {row} transitions");
            assert_eq!(resolved.frame_rate, want_frame_rate, "row {row} frame rate");
            assert_eq!(resolved.reductions.motion, want_motion, "row {row} motion");
            assert_eq!(
                resolved.reductions.transparency, want_transparency,
                "row {row} transparency"
            );
        }
    }
}
