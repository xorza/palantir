//! [`UiPreferences`]: the person's picks over what the system reports.

use crate::primitives::preference::Preference;
use crate::primitives::reduction::Reduction;
use crate::theme::color_scheme::ColorScheme;

/// The person's picks of the settings palantir follows from the system, each the system's
/// answer or a value held by hand: one plain value the app keeps, persists as it likes and says in
/// its [`WindowSettings`](crate::WindowSettings), as egui's `Context::options_mut` holds its options
/// in one struct (<https://docs.rs/egui/latest/egui/struct.Context.html#method.options_mut>).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct UiPreferences {
    /// The scheme the window shows, in the whole frame that says it. The system's is [`ColorScheme::FALLBACK`] where nothing
    /// reports one.
    pub color_scheme: Preference<ColorScheme>,
    /// Whether motion is reduced
    /// ([`Reductions::motion`](crate::Reductions::motion)); under reduced [`Self::power`],
    /// `System` also snaps value transitions.
    pub motion: Preference<Reduction>,
    /// Whether transparency is reduced
    /// ([`Reductions::transparency`](crate::Reductions::transparency)); `System` also reduces
    /// it under reduced [`Self::power`].
    pub transparency: Preference<Reduction>,
    /// Whether power use is reduced
    /// ([`Reductions::power`](crate::Reductions::power)).
    pub power: Preference<Reduction>,
    /// Whether the frame rate is reduced
    /// ([`Window::is_frame_rate_reduced`](crate::Window::is_frame_rate_reduced)); `System` reduces it
    /// under reduced [`Self::power`], as WebKit and Chrome cap their frame rate in a power-saver
    /// mode, and an app whose motion must stay smooth picks full, as a native app picks its own
    /// rate (Apple's `CADisplayLink.preferredFrameRateRange`).
    pub frame_rate: Preference<Reduction>,
}
