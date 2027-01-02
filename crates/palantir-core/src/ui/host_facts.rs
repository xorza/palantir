//! [`HostFacts`]: what a host tells every window of it.

use std::time::Duration;

use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::primitives::reduction::{self, Reductions};
use crate::theme::color_scheme::ColorScheme;
use crate::ui::loop_policy::LoopPolicy;
use crate::ui::resolved_preferences::ResolvedPreferences;
use crate::ui::ui_preferences::UiPreferences;

/// What the system reports and the host's builder sets for every window. A host owns one and each
/// window holds the copy it was last told, in the call that asks for the frame that shows it, so
/// neither is missed. Refused: cells every window shares, with a signal that says one was written; the
/// facts on each frame, by which input ahead of the next one is read under the old; the app's own
/// settings among them, which each record says of its window
/// ([`WindowSettings`](crate::ui::window_settings::WindowSettings)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostFacts {
    /// The scheme the system reports; `None` where it reports none, and the fallback shows.
    pub color_scheme: Option<ColorScheme>,
    /// Whether the system asks for less transparency and motion and its power-saver mode is on;
    /// full where nothing reports one.
    pub reductions: Reductions,
    /// How soon a second press on the same target makes a double click: the platform's, where the
    /// winit host reads one, else [`DOUBLE_CLICK_INTERVAL`].
    pub double_click: Duration,
    /// Whether axis-aligned paint edges snap to physical pixels; the host's builder sets it.
    pub pixel_snap: bool,
    /// What a loop of the app's gets; the host's builder sets it.
    pub loop_policy: LoopPolicy,
}

impl Default for HostFacts {
    fn default() -> Self {
        Self::UNREPORTED
    }
}

impl HostFacts {
    /// What a host starts from, before its system reports and its builder sets any.
    pub const UNREPORTED: Self = Self {
        color_scheme: None,
        reductions: Reductions::NONE,
        double_click: DOUBLE_CLICK_INTERVAL,
        pixel_snap: true,
        loop_policy: LoopPolicy::Panic,
    };

    /// The preferences a window runs under, each resolved against the system's report, the one place
    /// they are. A frame resolves as it opens and as its record says its settings, and facts come
    /// between frames, so none mixes two.
    pub(crate) const fn resolve(&self, preferences: UiPreferences) -> ResolvedPreferences {
        let system = self.reductions;
        let power = preferences.power.resolve(system.power);
        let scheme = match self.color_scheme {
            Some(scheme) => scheme,
            None => ColorScheme::FALLBACK,
        };
        ResolvedPreferences {
            scheme: preferences.color_scheme.resolve(scheme),
            reductions: Reductions {
                transparency: preferences.transparency.resolve(reduction::of(
                    power.is_reduced() || system.transparency.is_reduced(),
                )),
                motion: preferences.motion.resolve(system.motion),
                power,
            },
            transitions: preferences.motion.resolve(reduction::of(
                power.is_reduced() || system.motion.is_reduced(),
            )),
            frame_rate: preferences.frame_rate.resolve(power),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::preference::Preference;
    use crate::primitives::reduction::{Reduction, Reductions};
    use crate::theme::color_scheme::ColorScheme;
    use crate::ui::host_facts::HostFacts;
    use crate::ui::ui_preferences::UiPreferences;

    /// A pick wins over the system, `System` follows it, and nothing reported is the fallback.
    #[test]
    fn a_pick_wins_over_what_the_system_reports() {
        let follows = UiPreferences::default();
        assert_eq!(
            HostFacts::default().resolve(follows).scheme,
            ColorScheme::FALLBACK
        );
        let facts = HostFacts {
            color_scheme: Some(ColorScheme::Dark),
            reductions: Reductions::ALL,
            ..HostFacts::default()
        };
        let picks = UiPreferences {
            color_scheme: Preference::Fixed(ColorScheme::Light),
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
            let resolved = facts.resolve(preferences);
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
            let facts = HostFacts {
                reductions: Reductions {
                    transparency: Full,
                    motion: Full,
                    power: system_power,
                },
                ..HostFacts::default()
            };
            let resolved = facts.resolve(UiPreferences {
                color_scheme: System,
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
