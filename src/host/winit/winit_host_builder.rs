//! [`WinitHostBuilder`]: what a [`WinitHost`] starts with, and the event loop it opens.

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use winit::event_loop::EventLoop;

use crate::gpu::device::power_preference::PowerPreference;
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::host::winit::config::WinitHostConfig;
use crate::host::winit::error::WinitHostError;
use crate::host::winit::handle::{EventSender, HostHandle};
use crate::host::winit::user_event::UserEvent;
use crate::host::winit::{Bootstrap, HostDriver, HostPhase, WinitHost, platform};
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use crate::ui::app::App;
use crate::ui::assets::Assets;
use crate::ui::loop_policy::LoopPolicy;
use crate::window::window_config::WindowConfig;
use crate::window::window_token::WindowToken;

/// Startup configuration for [`WinitHost`].
#[must_use]
pub struct WinitHostBuilder<T> {
    pub(super) first_token: WindowToken,
    pub(super) config: WinitHostConfig,
    pub(super) marker: PhantomData<fn() -> T>,
}

/// Hand-written: a derive would ask `T: Debug`, and the builder holds no `T`.
impl<T> fmt::Debug for WinitHostBuilder<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WinitHostBuilder")
            .field("first_token", &self.first_token)
            .field("config", &self.config)
            .finish()
    }
}

impl<T> WinitHostBuilder<T>
where
    T: App + 'static,
{
    /// Set the bootstrap window's configuration.
    ///
    /// # Panics
    ///
    /// As [`Recorder::open_window`](crate::widget::Recorder::open_window).
    #[track_caller]
    pub fn window(mut self, window: WindowConfig) -> Self {
        window.validate();
        self.config.window = window;
        self
    }

    /// Set the bootstrap window's title, the field of [`Self::window`]'s config nearly every app
    /// sets; as each setter, the later call of the two wins.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.config.window.title = title.into();
        self
    }

    /// Which faces every window shapes against; [`FontScope::System`] by default for OS glyph
    /// fallback, scanned while the first window opens. A shaper set by [`Self::shaper`] wins.
    pub const fn fonts(mut self, scope: FontScope) -> Self {
        self.config.options.fonts = scope;
        self
    }

    /// Shape through `shaper` instead of one loaded from [`Self::fonts`], to share one
    /// shaped-buffer cache or preloaded fonts.
    pub fn shaper(mut self, shaper: TextShaper) -> Self {
        self.config.options.shaper = Some(shaper);
        self
    }

    /// Which GPU to ask for. [`PowerPreference::LowPower`] by default, unlike the headless paths.
    pub const fn power_preference(mut self, preference: PowerPreference) -> Self {
        self.config.power_preference = preference;
        self
    }

    /// Opt into GPU timestamp and pipeline-statistics collection; off by default for its
    /// per-frame readback.
    pub const fn collect_gpu_stats(mut self, collect_gpu_stats: bool) -> Self {
        self.config.options.timing = FrameTiming::new(collect_gpu_stats);
        self
    }

    /// Whether axis-aligned paint edges snap to physical pixels; on by default. Turn off for
    /// continuous position animation.
    pub const fn pixel_snap(mut self, pixel_snap: bool) -> Self {
        self.config.options.pixel_snap = pixel_snap;
        self
    }

    /// What becomes of an app that keeps a window running frames for nothing.
    /// [`LoopPolicy::Panic`] by default, in every build: an app that must not end so takes
    /// [`LoopPolicy::Log`].
    pub const fn loop_policy(mut self, policy: LoopPolicy) -> Self {
        self.config.options.loop_policy = policy;
        self
    }

    /// Backs every window's [`Clipboard`](crate::Clipboard) with the OS clipboard, over the
    /// in-process buffer that stays underneath. On by default; see
    /// [`Recorder::clipboard`](crate::widget::Recorder::clipboard).
    pub const fn system_clipboard(mut self, system_clipboard: bool) -> Self {
        self.config.options.system_clipboard = system_clipboard;
        self
    }

    /// Create the event loop and runtime host; `create_app` runs on the first active callback, with
    /// what the app loads through, which it keeps.
    ///
    /// # Errors
    ///
    /// Returns an error when winit cannot create the event loop.
    pub fn build(
        self,
        create_app: impl FnOnce(Assets, HostHandle<T>) -> T + 'static,
    ) -> Result<WinitHost<T>, WinitHostError> {
        let mut event_loop_builder = EventLoop::<UserEvent<T>>::with_user_event();
        platform::configure_event_loop(&mut event_loop_builder);
        let event_loop = event_loop_builder
            .build()
            .map_err(|source| WinitHostError::CreateEventLoop { source })?;
        let handle = HostHandle {
            sender: EventSender::Proxy(event_loop.create_proxy()),
            frame_log: Arc::default(),
        };
        let token = self.first_token;
        let config = self.config;
        Ok(WinitHost {
            event_loop,
            driver: HostDriver {
                phase: HostPhase::Bootstrap(Bootstrap {
                    token,
                    config,
                    create_app: Some(Box::new(create_app)),
                    pending_tasks: Vec::new(),
                }),
                handle,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::device::power_preference::PowerPreference;
    use crate::gpu::frame::gpu_timings::FrameTiming;
    use crate::host::winit::WinitHost;
    use crate::text::font_scope::FontScope;
    use crate::text::shaper::TextShaper;
    use crate::ui::app::App;
    use crate::ui::commands::Commands;
    use crate::ui::frame::Frame;
    use crate::ui::window::Window;
    use crate::window::window_config::WindowConfig;
    use crate::window::window_token::WindowToken;
    use std::convert::Infallible;
    use std::vec;

    /// An app that records nothing, to name the builder's type.
    #[derive(Debug)]
    struct Inert;

    impl App for Inert {
        type Action = Infallible;

        fn update(
            &mut self,
            _: &Window,
            _: vec::Drain<'_, Infallible>,
            _: &mut Commands<Infallible>,
        ) {
        }

        fn record(&mut self, _: Frame<'_, Infallible>) {}
    }

    #[test]
    fn builder_setters_override_the_defaults() {
        let builder = WinitHost::<Inert>::builder(WindowToken(9))
            .window(WindowConfig::new("window"))
            .title("title")
            .power_preference(PowerPreference::HighPerformance)
            .collect_gpu_stats(true)
            .pixel_snap(false)
            .fonts(FontScope::Bundled)
            .shaper(TextShaper::test_mono())
            .system_clipboard(false);
        let defaults = WinitHost::<Inert>::builder(WindowToken(3));

        assert_eq!(builder.first_token, WindowToken(9));
        assert_eq!(
            (builder.config.options.fonts, defaults.config.options.fonts),
            (FontScope::Bundled, FontScope::System)
        );
        assert_eq!(
            (
                builder.config.power_preference,
                defaults.config.power_preference
            ),
            (PowerPreference::HighPerformance, PowerPreference::LowPower)
        );
        let (set, unset) = (&builder.config.options, &defaults.config.options);
        assert!(set.shaper.is_some() && unset.shaper.is_none());
        assert_eq!(
            (set.timing, unset.timing),
            (FrameTiming::On, FrameTiming::Off)
        );
        assert!(!set.pixel_snap && unset.pixel_snap);
        assert!(!set.system_clipboard && unset.system_clipboard);
        assert_eq!(builder.config.window.title, "title");
    }

    /// `title` writes the window config's title, so the later of the two calls wins, as any two
    /// setters of one field do, and the config's stands without one.
    #[test]
    fn the_later_of_title_and_window_wins() {
        let title_first = WinitHost::<Inert>::builder(WindowToken(1))
            .title("title")
            .window(WindowConfig::new("window"));
        let window_first = WinitHost::<Inert>::builder(WindowToken(1))
            .window(WindowConfig::new("window"))
            .title("title");
        let untitled =
            WinitHost::<Inert>::builder(WindowToken(1)).window(WindowConfig::new("window"));
        assert_eq!(title_first.config.window.title, "window");
        assert_eq!(window_first.config.window.title, "title");
        assert_eq!(untitled.config.window.title, "window");
    }
}
