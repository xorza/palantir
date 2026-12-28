//! [`WindowSettings`]: what a record says of its window before it records a widget.

use crate::diagnostics::DebugOverlayConfig;
use crate::display::user_scale::UserScale;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::loaded_theme::LoadedTheme;
use crate::ui::ui_preferences::UiPreferences;
use crate::window::vsync::Vsync;

/// How a window is themed, scaled and paced, as the app's state says. Each record hands them to
/// [`Frame::begin`](crate::Frame::begin) anew, so they are a function of the app's state and the
/// frame that brings a change shows it whole. The default is the stock one: the stock themes, the
/// system's preferences, a scale of one.
///
/// ```
/// # use palantir_core::{ColorScheme, Preference, UiPreferences, WindowSettings};
/// // An app with one look pins its scheme.
/// let settings = WindowSettings {
///     preferences: UiPreferences {
///         scheme: Preference::Fixed(ColorScheme::Dark),
///         ..UiPreferences::default()
///     },
///     ..WindowSettings::default()
/// };
/// ```
#[derive(Clone, Debug, Default)]
pub struct WindowSettings {
    /// The theme of the light scheme. A change of the shown scheme's moves there under
    /// [`Theme::transition`](crate::Theme::transition), as Flutter's `AnimatedTheme` shows each
    /// frame's lerp, and a turn of the scheme under the transition of the theme it turns to; a
    /// change mid-way starts from the blend shown. It snaps ([`AnimationSpec::SNAP`]) before the
    /// window's second frame, in the first frame after the window was hidden, and with motion or
    /// power reduced. An equal theme starts nothing, but is compared whole unless it is a clone of
    /// the one held.
    ///
    /// Each effect its press slots name builds with its alternatives at the next frame that draws,
    /// the other scheme's too, so no later press, turn of the scheme or switch of a preference
    /// stalls on a build.
    ///
    /// [`AnimationSpec::SNAP`]: crate::AnimationSpec::SNAP
    pub light: LoadedTheme,
    /// The theme of the dark scheme, as [`Self::light`].
    pub dark: LoadedTheme,
    /// The person's picks over the system's answers.
    pub preferences: UiPreferences,
    /// The app's own scale, on top of the platform's. Each distinct one rasters every glyph again;
    /// see [`UserScale`].
    pub user_scale: UserScale,
    /// How the window's presentation is paced; a change recreates the swapchain after the frame.
    pub vsync: Vsync,
    /// What a press on a widget that takes no focus does to the focus.
    pub focus_policy: FocusPolicy,
    /// The debug marks the window draws over its scene.
    pub debug_overlay: DebugOverlayConfig,
}

impl WindowSettings {
    /// The theme of `scheme`.
    pub const fn theme_mut(&mut self, scheme: ColorScheme) -> &mut LoadedTheme {
        match scheme {
            ColorScheme::Light => &mut self.light,
            ColorScheme::Dark => &mut self.dark,
        }
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::ui::app::App;
    use crate::ui::commands::Commands;
    use crate::ui::frame::Frame;
    use crate::ui::internals::Ui;
    use crate::ui::window::Window;
    use crate::ui::window_settings::WindowSettings;
    use std::convert::Infallible;
    use std::vec;

    /// An app that says `settings` at each record of `record`.
    #[derive(Debug)]
    pub struct Under<F> {
        pub settings: WindowSettings,
        pub record: F,
    }

    impl<F: Fn(&mut Ui)> App for Under<F> {
        type Action = Infallible;

        fn update(
            &mut self,
            _: &Window,
            _: vec::Drain<'_, Infallible>,
            _: &mut Commands<Infallible>,
        ) {
        }

        fn record(&self, frame: Frame<'_, Infallible>) {
            (self.record)(frame.begin(self.settings.clone()));
        }
    }
}
