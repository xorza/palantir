//! [`Window`]: what a window keeps from frame to frame, as its last frame left it.

mod memory;
pub mod state;
mod theme_pair;
mod theme_transition;
pub(crate) mod window_clock;
pub(crate) mod window_look;
pub(super) mod window_theme;

use std::any::TypeId;
use std::rc::Rc;
use std::time::Duration;

use crate::animation::pass_stamp::PassStamp;
use crate::diagnostics::frame_stats::FrameStats;
use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
use crate::input::Input;
use crate::input::listens::PressRules;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::reduction::Reductions;
use crate::text::probe::TextProbe;
use crate::text::run::TextRun;
use crate::text::shaper::ShaperParts;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::host_facts::HostFacts;
use crate::ui::resources::UiResources;
use crate::ui::window::memory::Memory;
use crate::ui::window::window_clock::WindowClock;
use crate::ui::window::window_look::WindowLook;
use crate::ui::window_settings::WindowSettings;
use crate::window::cursor_icon::CursorIcon;
use crate::window::ime_area::{ImeArea, ImeRequest};
use crate::window::record_levels::RecordLevels;
use crate::window::waker::Waker;
use crate::window::window_geometry::WindowGeometry;
use crate::window::window_place::WindowPlace;
use crate::window::window_token::WindowToken;

/// A window as its last frame showed it, and what widgets keep in it: its theme, input, clock and
/// their state, whether or not a record is in progress. A [`Ui`](crate::Ui) derefs to it for
/// reading alone, as each write is the recorder's. Coordinates are logical pixels.
///
/// It repeats the reads of the crate's `Input`, each sugar over the one there, as call sites read
/// better; a new read is written twice. Refused: a public `Window::input()`, as egui's
/// `ui.input(|i| …)` reads, which makes each call longer.
#[derive(Debug)]
pub struct Window {
    token: WindowToken,
    #[doc(hidden)]
    pub look: WindowLook,
    #[doc(hidden)]
    pub memory: Memory,
    #[doc(hidden)]
    pub resources: UiResources,
    #[doc(hidden)]
    pub input: Input,
    #[doc(hidden)]
    pub clock: WindowClock,
    /// As the host last told them.
    #[doc(hidden)]
    pub facts: HostFacts,
    /// Where the host last said it sits.
    #[doc(hidden)]
    pub place: WindowPlace,
    pub(super) levels: RecordLevels,
    /// The latest GPU timing sample, published by the backend on each submit. Boxed, as the sample
    /// is cold (`internals::hot_struct_sizes`).
    #[doc(hidden)]
    pub gpu_pass_stats: Box<GpuPassStats>,
    /// Asks this window's host for a frame from any thread.
    waker: Waker,
}

impl Window {
    #[doc(hidden)]
    pub fn new(token: WindowToken, resources: UiResources, facts: HostFacts, waker: Waker) -> Self {
        Self {
            token,
            look: WindowLook::new(&facts),
            memory: Memory::default(),
            resources,
            input: Input::new(),
            clock: WindowClock::default(),
            facts,
            place: WindowPlace::default(),
            levels: RecordLevels::default(),
            gpu_pass_stats: Box::default(),
            waker,
        }
    }

    /// Have the window follow `settings`, as its record says them, ahead of its widgets.
    /// Returns whether what the window shows moved.
    #[doc(hidden)]
    pub fn apply_settings(&mut self, settings: WindowSettings) -> bool {
        let scale = settings.user_scale;
        let moved = self.look.set(settings, &self.facts, &self.clock);
        self.clock.set_user_scale(scale);
        moved
    }

    /// Open the frame `stamp` describes, `shown_again` where the window showed none since its last
    /// one: the clock and the look move on to its time.
    #[doc(hidden)]
    pub fn open_frame(&mut self, stamp: FrameStamp, shown_again: bool) {
        self.clock.open(stamp, shown_again);
        self.look.follow(&self.facts, &self.clock);
    }

    /// Close the frame, which `processing` ran.
    #[doc(hidden)]
    pub const fn close_frame(&mut self, processing: FrameProcessing) {
        self.clock.close(processing);
    }

    /// Ask for the effects and materials that the themes set since the last call name.
    #[doc(hidden)]
    pub fn want_effects(&mut self) {
        let Some(themes) = self.look.theme.take_replaced() else {
            return;
        };
        let effects = self.resources.effects();
        for theme in themes {
            theme.press_effects(|name| effects.want(name));
            theme.materials(|material| effects.want_material(material.effect));
        }
    }

    /// Lend `body` what `id` keeps as an `S`, a new one at its default.
    ///
    /// # Panics
    ///
    /// While it is lent already.
    #[track_caller]
    pub(super) fn lend_state<S: Default + 'static>(
        &mut self,
        id: WidgetId,
        body: impl FnOnce(&Self, &mut S),
    ) {
        let mut state = self.memory.state.lend::<S>(id).unwrap_or_default();
        body(self, &mut state);
        self.memory.state.put(id, state);
    }

    /// The window this records.
    #[inline]
    pub const fn token(&self) -> WindowToken {
        self.token
    }

    /// A handle that asks this window for a frame from any thread: see [`Waker`].
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// The theme this frame shows: the one of the scheme it shows ([`Self::color_scheme`]), or a
    /// blend on its way there under [`Theme::transition`]. `.clone()` is a refcount bump, so a
    /// style can outlive the `show(ui)` reborrow; a handle kept past the frame makes the next blend
    /// copy the theme:
    ///
    /// ```
    /// # use palantir_core::{ButtonTheme, Ui};
    /// # fn file_button<A>(ui: &mut Ui<A>, show: impl Fn(&mut Ui<A>, &ButtonTheme)) {
    /// let theme = ui.theme().clone();
    /// show(ui, &theme.button);
    /// # }
    /// ```
    #[inline]
    pub const fn theme(&self) -> &Rc<Theme> {
        self.look.theme.shown()
    }

    /// The scheme this frame shows: [`UiPreferences::scheme`](crate::UiPreferences::scheme) resolved against
    /// [`Self::system_color_scheme`], or [`ColorScheme::FALLBACK`] where nothing reports one.
    #[inline]
    pub const fn color_scheme(&self) -> ColorScheme {
        self.look.theme.scheme()
    }

    /// The scheme the system reports, whatever the preference; `None` where nothing reports one,
    /// as in a `Harness` until its test sets one.
    #[inline]
    #[expect(
        clippy::missing_const_for_fn,
        reason = "`const` is a promise of the public API, which waits for a go-ahead"
    )]
    pub fn system_color_scheme(&self) -> Option<ColorScheme> {
        self.facts.color_scheme
    }

    /// The reductions this frame runs under: [`UiPreferences`](crate::UiPreferences)' three resolved against
    /// [`Self::system_reductions`] at the frame's start, so no frame mixes two.
    #[inline]
    pub const fn reductions(&self) -> Reductions {
        self.look.preferences.reductions
    }

    /// The reductions the system asks for, whatever the preferences; each `Unreduced` where
    /// nothing reports it, as transparency on Linux, and every one in a
    /// `Harness` until its test sets it.
    #[inline]
    #[expect(
        clippy::missing_const_for_fn,
        reason = "`const` is a promise of the public API, which waits for a go-ahead"
    )]
    pub fn system_reductions(&self) -> Reductions {
        self.facts.reductions
    }

    /// Whether this frame runs with the frame rate reduced: [`UiPreferences::frame_rate`](crate::UiPreferences::frame_rate) resolved
    /// against [`Reductions::power`] at the frame's start. Then every host starts a frame at most
    /// at 30 Hz, on whole refresh periods, input frames included
    /// ([`FrameReport::earliest_repaint_at`](crate::FrameReport::earliest_repaint_at)), and paint
    /// loops run at that rate.
    #[inline]
    pub const fn is_frame_rate_reduced(&self) -> bool {
        self.look.preferences.frame_rate.is_reduced()
    }

    /// Monotonic time of the current frame, accumulated from host `dt`s. Pair with
    /// [`Recorder::request_repaint`](crate::widget::Recorder::request_repaint) for continuous animation.
    #[inline]
    pub const fn now(&self) -> Duration {
        self.clock.time()
    }

    /// The cursor requested so far this record pass.
    #[inline]
    pub const fn cursor(&self) -> CursorIcon {
        self.levels.cursor
    }

    /// This window's geometry for persist-and-restore: the place and the size it returns to from
    /// maximized or full screen, its live ones while it is neither. Position is `None` where the
    /// platform reports none (Wayland). The size is in the window manager's logical pixels (see
    /// [`Display::system_logical_size`]), since the platform never hears about
    /// [`WindowSettings::user_scale`](crate::WindowSettings::user_scale). An `OffscreenHost` learns its size with
    /// its first frame, so before that the size is zero, which
    /// [`WindowConfig::with_geometry`](crate::WindowConfig::with_geometry) refuses.
    pub fn geometry(&self) -> WindowGeometry {
        let place = self.place;
        WindowGeometry {
            inner_size: place
                .restored_size
                .unwrap_or_else(|| self.display().system_logical_size()),
            placement: place.placement,
        }
    }

    /// This window's most recent GPU instrumentation sample, published by the backend; empty
    /// unless the host collects GPU stats.
    pub fn gpu_pass_stats(&self) -> &GpuPassStats {
        &self.gpu_pass_stats
    }

    /// This frame's diagnostic counters, for the [`frame_stats`] overlay.
    ///
    /// [`frame_stats`]: crate::diagnostics::frame_stats
    pub(super) fn frame_stats(&self) -> FrameStats {
        FrameStats {
            record_frame_idx: self.clock.record_frame_idx(),
            render_frame_idx: self.clock.render_frame_idx(),
            fps: self.clock.fps_ema(),
            settle_frames: self.clock.settle_frames(),
            gpu: self.gpu_pass_stats.last_pass(),
        }
    }

    /// Whether the window addressed by `token` is live, as of this frame's start. In a
    /// `Harness`, whether the app opened it and has not closed it since.
    #[inline]
    pub fn is_window_open(&self, token: WindowToken) -> bool {
        self.resources.windows().contains(token)
    }

    /// The content extent the scroll viewport `id` measured last frame, before zoom; `None` for a
    /// widget that frame does not hold, and [`Size::ZERO`] for one that is no viewport.
    #[inline]
    pub fn scroll_content(&self, id: WidgetId) -> Option<Size> {
        self.input.arranged.scroll_content(id)
    }

    /// The cross-frame state row for `id`, or `None` if `(id, S)` was never stored.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Recorder::with_state`](crate::Recording::with_state) body, which holds it as `&mut S`.
    #[track_caller]
    pub fn state<S: 'static>(&self, id: WidgetId) -> Option<&S> {
        self.memory.state.try_get::<S>(id)
    }

    /// The one `S` this `Ui` holds, or `None`: the state row of `S` under an id of its type, which
    /// no node records, so it is never swept. Sugar over [`Self::state`], as egui's `IdTypeMap`
    /// keeps a global under `Id::NULL`.
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Recorder::with_singleton`](crate::Recording::with_singleton) body.
    #[track_caller]
    pub fn singleton<S: 'static>(&self) -> Option<&S> {
        self.state::<S>(singleton_id::<S>())
    }

    /// Where the last frame shows `id`, after its ancestors' transforms and clips, on the surface;
    /// `None` for a widget it does not hold.
    #[inline]
    pub fn rect(&self, id: WidgetId) -> Option<Rect> {
        self.input.arranged.cascade.screen_rect(id)
    }

    /// Where the last frame laid `id` out, whatever scrolls or clips it; `None` for a widget it does
    /// not hold.
    #[inline]
    pub fn layout_rect(&self, id: WidgetId) -> Option<Rect> {
        let at = self.input.arranged.cascade.endpoint(id)?;
        Some(self.input.arranged.layout.arranged_rect(at))
    }

    /// Whether the last frame held `id` in the subtree of `ancestor`, itself included: what a
    /// [`Drag::over`](crate::Drag::over) lies on.
    #[inline]
    pub fn is_within(&self, id: WidgetId, ancestor: WidgetId) -> bool {
        self.input.arranged.cascade.is_within(id, ancestor)
    }

    /// Whether the last frame held `id` in no hidden or collapsed subtree.
    #[inline]
    pub fn is_shown(&self, id: WidgetId) -> bool {
        self.input.arranged.cascade.shows(id)
    }

    /// The [`Response`] of `id` as the last frame left it, for a handler and for what runs between
    /// two records. A record reads
    /// [`Recorder::response_for`](crate::widget::Recorder::response_for), which knows the scope
    /// around it too.
    pub fn response_for(&self, id: WidgetId) -> Response {
        self.input.response(id, usize::MAX)
    }

    /// Whether an overlay that `id` does not sit in has the focus, or gives it back into `id`'s
    /// subtree now: what `id` held before is still its own then, as a dock keeps its focused pane
    /// under a menu.
    pub fn is_focus_lent(&self, id: WidgetId) -> bool {
        let cascade = &self.input.arranged.cascade;
        match self.focused() {
            Some(focus) => {
                !cascade.contains(focus)
                    || cascade.overlay_root_of(focus) != cascade.overlay_root_of(id)
            }
            None => self.input.focus_returns_into(id),
        }
    }

    /// The least extent the content of `id` left it on each axis in the last frame: what a grid's
    /// `Hug` or `Fill` track around it does not go below.
    pub fn content_floor(&self, id: WidgetId) -> Option<Size> {
        let at = self.input.arranged.cascade.endpoint(id)?;
        Some(self.input.arranged.layout.content_floor(at))
    }

    /// Shape `run` and return its geometry. A record's
    /// [`Recorder::probe_text`](crate::widget::Recorder::probe_text) makes a second probe while one
    /// lives, which panics here, a compile error.
    ///
    /// # Panics
    ///
    /// While another probe lives, as each holds the shaper's exclusive lease, and unless the run's
    /// font size and line height are each a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub fn probe_text<'a>(&'a self, run: TextRun<'a>) -> TextProbe<'a> {
        run.font.assert_valid();
        ShaperParts::of(self.resources.text()).layout(&run)
    }

    /// Currently focused widget id, or `None`.
    #[inline]
    pub const fn focused(&self) -> Option<WidgetId> {
        self.input.focus()
    }

    /// True when focus sits on `ancestor` or in its subtree, per the most recent cascade (one
    /// frame of lag). Layers are separate trees, so popup focus is not within its anchor.
    #[inline]
    pub fn is_focus_within(&self, ancestor: WidgetId) -> bool {
        self.input.is_focus_within(ancestor)
    }

    /// Active `Display` (physical surface size and both scale factors).
    #[inline]
    pub const fn display(&self) -> Display {
        self.clock.display()
    }

    /// The scale the arranged layout and what [`Recorder::response_for`](crate::widget::Recorder::response_for) reads are in: the display's
    /// once a pass has laid out at it.
    #[inline]
    pub fn arranged_scale(&self) -> Option<f32> {
        self.input.arranged_scale()
    }

    /// What the last record said of its window.
    #[doc(hidden)]
    pub const fn settings(&self) -> &WindowSettings {
        &self.look.settings
    }

    /// This frame's monotonic index over frames authoring code ran on. Retained state stamps it to
    /// notice a gap; paint-only frames advance nothing. See [`Self::render_frame_idx`].
    #[inline]
    pub const fn record_frame_idx(&self) -> u64 {
        self.clock.record_frame_idx()
    }

    /// How soon a second press on the same target makes a double click: what the winit host sets
    /// for the platform, else 500 ms. A driver that sends separate clicks spaces them past it.
    #[inline]
    #[expect(
        clippy::missing_const_for_fn,
        reason = "`const` is a promise of the public API, which waits for a go-ahead"
    )]
    pub fn double_click_interval(&self) -> Duration {
        self.facts.double_click
    }

    /// What a press goes by now.
    #[doc(hidden)]
    pub const fn press_rules(&self) -> PressRules {
        PressRules {
            double_click: self.facts.double_click,
            focus_policy: self.look.settings.focus_policy,
        }
    }

    /// This frame's monotonic index over every frame the window ran, on the screen or not: one with
    /// nothing to present counts, and one that ran no app, so use [`Self::record_frame_idx`] to
    /// detect a skipped reader.
    #[inline]
    pub const fn render_frame_idx(&self) -> u64 {
        self.clock.render_frame_idx()
    }

    /// The record pass that runs, or that ran last.
    #[inline]
    pub(crate) const fn pass_stamp(&self) -> PassStamp {
        self.clock.pass_stamp()
    }

    /// The caret asked for so far this record pass, on the surface as the newest layout places it;
    /// `None` for off, and until a layout holds the widget. Frame-scoped, like [`Self::cursor`]: a
    /// host that embeds the UI enables its input method while it is `Some` after a frame; the winit
    /// host does it itself.
    #[inline]
    pub fn ime_area(&self) -> Option<Rect> {
        self.placed_ime_area().map(|area| area.rect)
    }

    /// Whether `id` is `ancestor` or a widget in it.
    pub(super) fn is_in(&self, id: WidgetId, ancestor: WidgetId) -> bool {
        id == ancestor || self.is_within(id, ancestor)
    }

    /// [`Self::ime_area`], with the widget that asked.
    #[doc(hidden)]
    pub fn placed_ime_area(&self) -> Option<ImeArea> {
        let ImeRequest { owner, part, caret } = self.levels.ime?;
        if !self.is_in(part, owner) {
            return None;
        }
        let rect = self.input.arranged.on_surface(part, caret)?;
        Some(ImeArea { owner, rect })
    }

    /// Whether focus came from the keyboard (focus ring showing) rather than a press, like CSS
    /// `:focus-visible`. `false` with nothing focused.
    #[inline]
    pub const fn is_focus_visible(&self) -> bool {
        self.input.focus_visible()
    }
}

/// The state-map id the one `S` of a `Ui` lives under: of its type, so no widget id meets it.
pub(super) fn singleton_id<S: 'static>() -> WidgetId {
    WidgetId::from_hash(("palantir.singleton", TypeId::of::<S>()))
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::cascade::Cascade;
    use crate::input::Input;
    use crate::theme::Theme;
    use crate::theme::color_scheme::ColorScheme;
    use crate::ui::window::Window;
    use std::rc::Rc;

    impl Window {
        /// This window's theme for `scheme`, shown or not.
        pub const fn scheme_theme(&self, scheme: ColorScheme) -> &Rc<Theme> {
            self.look.theme.get(scheme)
        }

        pub const fn cascade(&self) -> &Cascade {
            &self.input.arranged.cascade
        }

        pub const fn input(&self) -> &Input {
            &self.input
        }
    }
}
