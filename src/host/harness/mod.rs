//! [`Harness`]: one window with no desktop, on a stepped clock, which a unit test, an app's UI
//! test and an agent drive alike. A host beside [`WinitHost`](crate::WinitHost) and
//! [`OffscreenHost`](crate::OffscreenHost), over the same core and window frames, so its frames
//! run the stamp, display, damage and screenshot path the desktop runs.
//!
//! # What a frame does
//!
//! 1. **The input since the last frame meets the frame on the screen**: each edge runs the rows and
//!    the handlers of its widget there, so input means nothing before a first frame.
//! 2. **[`App::update`] takes the actions they gave.** A closure has none: a harness keeps what its
//!    rows give for [`Harness::take_actions`].
//! 3. **[`App::record`] shows the app**, once, and again where the layout left a read of it untrue:
//!    a tracked size, a relayout asked. The first frame of a [cold](HarnessBuilder::cold) window
//!    runs it once more ahead of its own. So what a closure counts in a record counts records, not
//!    frames.
//!
//! A paint-only frame runs neither, and a frame the app [skips](crate::Commands::skip_record) runs
//! the record all the same here, and panics where it shows something else.
//!
//! The harness keeps no copy of the pointer position or the modifiers, which would part from the
//! window's once an event goes in through [`Harness::on_input`].
//!
//! # The rules
//!
//! 1. **Prime before input.** An event meets the rows of the last frame, and a locator reads its
//!    rects: one frame before it, two for a stable arranged rect ([`Harness::prime`]).
//! 2. **One clock, two doors.** [`Harness::advance`] and [`Harness::set_time`] move the time that
//!    stamps both frames and input.
//! 3. **A frozen clock makes every click one run of clicks**: the double-click interval is 500 ms
//!    and 5 px, so [`Harness::advance_past_double_click`] goes between separate clicks.
//!    [`AgentWindow::play`](crate::AgentWindow::play) waits it out by itself.
//! 4. **Animation time is not the frame clock.** An animation's step is the frame's delta clamped
//!    to 0.1 s, so a long wait moves it no further than one step: [`Harness::advance`] by a
//!    display's interval before each of the frames it runs over.
//! 5. **A frame can run no record.** A focused `TextEdit`'s caret blink keeps paint-only
//!    frames coming for 30 s.
//! 6. **The size is physical; pointer positions are logical** (`physical / scale`).
//! 7. **Keyboard input with nothing focused is dropped**, unless a row waits for it. Focus first.
//! 8. **One change of a kind per frame.** A second press or release of one button, or a key
//!    press after the frame's command key, waits for the next frame, so [`Harness::click`] is a
//!    press frame then a release frame. [`Harness::frame`] runs the frames held input owes first
//!    and answers from the last.
//! 9. **A reduced frame rate spaces the frames.** While
//!    [`Window::is_frame_rate_reduced`](crate::Window::is_frame_rate_reduced) holds, a frame starts
//!    no sooner than the last one's
//!    [`earliest_repaint_at`](crate::FrameReport::earliest_repaint_at): the clock moves to it, so
//!    input fed inside the interval paints at its end, as on the desktop. [`Harness::capture`]
//!    alone runs its frame at the time it is given.
//!
//! The input methods are a test's: each queues input, which the next frame plays, and a locator
//! that names no one place panics. [`AgentWindow::play`](crate::AgentWindow::play), through
//! [`Harness::session`], is a person's: it settles the window after each step and returns an
//! error an agent can read.

pub(crate) mod harness_builder;
pub(crate) mod harness_session;
pub(crate) mod recorded;

use std::convert::Infallible;
use std::mem;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use glam::{UVec2, Vec2};

use crate::display::system_scale::SystemScale;
use crate::driver::error::PlayError;
use crate::driver::locator::Locator;
use crate::driver::play::{self, BUSY_SETTLE_WAITS};
use crate::gpu::device::gpu::Gpu;
use crate::gpu::device::gpu_wait::GpuWait;
use crate::gpu::surface::owned_target::OwnedTarget;
use crate::gpu::texel::TargetFormat;
use crate::host::harness::harness_builder::{HarnessBuilder, SettlePace, TARGET_LABEL};
use crate::host::harness::harness_session::HarnessSession;
use crate::host::harness::recorded::Recorded;
use crate::host::headless_window::{ComposeCanvas, HeadlessCanvas, HeadlessWindow};
use crate::host::host_device::HostDevice;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::reduction::Reductions;
use crate::renderer::row_table::RowTable;
use crate::theme::color_scheme::ColorScheme;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::assets::Assets;
use crate::ui::commands::UiCommands;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::{FrameReport, RecordedFrame};
use crate::ui::inspected_widget::InspectedWidget;
use crate::ui::shown_frame::ShownFrame;
use crate::ui::window::Window;
use crate::ui::window::window_clock::MAX_ANIMATION_DT;
use crate::ui::window_frames::frame_spec::{FrameSpec, TargetKey};
use crate::ui::window_settings::WindowSettings;
use crate::window::window_commands::WindowCommand;
use crate::window::window_directory::WindowDirectory;
use crate::window::window_token::WindowToken;

/// One window with no desktop: its frames, its input and its clock, stepped by the caller. See
/// the module doc for the rules a frame follows.
///
/// ```
/// use palantir::{Button, Harness, Ui};
/// use palantir::glam::UVec2;
///
/// #[derive(Debug, PartialEq)]
/// enum Action { Add }
///
/// let screen = |ui: &mut Ui<Action>| {
///     Button::new().label("click me").show(ui).on_click(ui, |_| Action::Add);
/// };
/// let mut h = Harness::builder(UVec2::new(200, 100)).actions::<Action>().build();
/// h.frame(screen);
/// h.click("click me");
/// h.frame(screen);
/// assert_eq!(h.take_actions(), [Action::Add]);
/// ```
#[derive(Debug)]
#[must_use]
pub struct Harness<A = Infallible> {
    window: HeadlessWindow<A>,
    /// How far frames run, and the window's size, held by its texture where it paints.
    paint: HarnessPaint,
    /// Moves only on [`Self::advance`] and [`Self::set_time`], the frames a
    /// [session](Self::session)'s settle and play run, and a frame the reduced-power interval
    /// holds (rule 9).
    time: Duration,
    /// The last frame's [`FrameReport::earliest_repaint_at`].
    earliest_repaint_at: Option<Duration>,
    /// The last frame's [`FrameReport::repaint_at`].
    repaint_at: Option<Duration>,
    /// Each button pressed and not released, with the press position; written only in
    /// [`Self::on_input`].
    held: [Option<PressOrigin>; PointerButton::COUNT],
    /// The time of the last press, which a session's next press waits out the double-click interval
    /// from; written only in [`Self::on_input`].
    last_press: Option<Duration>,
    pace: SettlePace,
    windows: WindowLog,
    /// What the rows of the closures' records gave that [`Self::take_actions`] did not take yet.
    actions: Vec<A>,
}

/// The window commands filed since the last public call that ran frames began, an open of a window
/// already open left out, as a host ignores it. Bounded by the windows an app opens and closes in
/// one call.
#[derive(Debug, Default)]
struct WindowLog {
    commands: Vec<WindowCommand>,
    /// The harness's own window was closed and not opened since; kept from call to call, as
    /// `commands` is not.
    own_closed: bool,
}

impl WindowLog {
    /// A public call that runs frames begins: what the calls before it filed goes.
    fn begin(&mut self) {
        self.commands.clear();
    }

    /// Keep `commands`, a frame's, after the call's others, and have `open`, which the app reads,
    /// follow them for every window but `own`, the harness's, which stands in it while the harness
    /// does. A window closes once a call, however
    /// many of its frames say it, until an open of it follows. The next call keeps its close again:
    /// the harness's own window can close and come back with no open, as an app launched again in
    /// it does.
    fn file(
        &mut self,
        commands: impl IntoIterator<Item = WindowCommand>,
        open: &WindowDirectory,
        own: WindowToken,
    ) {
        for command in commands {
            let token = command.token();
            let repeats = |last: fn(&WindowCommand) -> bool| {
                self.commands
                    .iter()
                    .rfind(|held| held.token() == token)
                    .is_some_and(last)
            };
            match &command {
                WindowCommand::Open { .. } if token == own => {
                    if !mem::take(&mut self.own_closed) {
                        continue;
                    }
                }
                WindowCommand::Open { .. } => {
                    if open.contains(token) {
                        continue;
                    }
                    open.add(token);
                }
                WindowCommand::Close(_) => {
                    if repeats(|last| matches!(last, WindowCommand::Close(_))) {
                        continue;
                    }
                    if token == own {
                        self.own_closed = true;
                    } else if open.contains(token) {
                        open.remove(token);
                    }
                }
            }
            self.commands.push(command);
        }
    }
}

/// How far a harness's frames run, with the window's size: kept by the texture of a window that
/// paints, beside the device it paints with, so the size, the paint and the device are one fact.
/// Refused: the depth, an optional target and the core's optional device stored apart, which
/// each check read a different one of.
#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "one per harness, held in place: a box would cost a pointer chase and save nothing"
)]
enum HarnessPaint {
    /// Record through damage and paint nothing. With `rows`, build the draw list too, its gradients
    /// in them.
    Cpu { size: UVec2, rows: Option<RowTable> },
    /// Paint into `target` on `device`: one target, kept between frames, so a still frame
    /// paints nothing.
    Gpu {
        target: OwnedTarget,
        device: HostDevice,
    },
}

impl HarnessPaint {
    const fn paints(&self) -> bool {
        matches!(self, Self::Gpu { .. })
    }

    fn target_key(&self) -> TargetKey {
        match self {
            Self::Cpu { size, .. } => Self::unpainted(*size),
            Self::Gpu { target, .. } => TargetKey::of(target.as_target()),
        }
    }

    const fn unpainted(size: UVec2) -> TargetKey {
        TargetKey {
            physical: size,
            format: TargetFormat::RGBA8_SRGB,
            gives_copy: true,
        }
    }

    const fn target_mut(&mut self) -> Option<&mut OwnedTarget> {
        match self {
            Self::Cpu { .. } => None,
            Self::Gpu { target, .. } => Some(target),
        }
    }
}

/// Where a held button went down, `None` when the pointer was off the window, and what pressed it.
#[derive(Clone, Copy, Debug)]
struct PressOrigin {
    at: Option<Vec2>,
    kind: PointerKind,
}

impl Harness {
    /// The token of a harness's one window, as [`App::record`] receives it.
    pub const WINDOW: WindowToken = WindowToken(0);

    /// A window of `size` physical pixels at scale 1 that records and builds no draw list,
    /// shaping with the bundled faces.
    pub fn new(size: UVec2) -> Self {
        Self::builder(size).build()
    }

    /// Start building a window of `size` physical pixels.
    pub const fn builder(size: UVec2) -> HarnessBuilder {
        HarnessBuilder::new(size)
    }
}

impl<A: 'static> Harness<A> {
    fn open(mut window: HeadlessWindow<A>, paint: HarnessPaint, pace: SettlePace) -> Self {
        window.frames.verify_skips();
        Self {
            window,
            paint,
            time: Duration::ZERO,
            earliest_repaint_at: None,
            repaint_at: None,
            held: [None; PointerButton::COUNT],
            last_press: None,
            pace,
            windows: WindowLog::default(),
            actions: Vec::new(),
        }
    }

    /// The actions the rows of the closures handed to this harness gave since the last call, in the
    /// order they came. An [`App`]'s own go to its `update`.
    pub fn take_actions(&mut self) -> Vec<A> {
        mem::take(&mut self.actions)
    }

    /// Have `run` frame `record` as an app, whose actions are kept for [`Self::take_actions`].
    fn with_recorded<F: FnMut(&mut Ui<A>), R>(
        &mut self,
        record: F,
        run: impl FnOnce(&mut Self, &mut Recorded<F, A>) -> R,
    ) -> R {
        let mut app = Recorded::new(record, mem::take(&mut self.actions));
        let out = run(self, &mut app);
        self.actions = app.actions;
        out
    }

    /// Run one frame of `record`, which runs once, twice or not at all. Runs the frames held
    /// input still owes first (rule 8).
    pub fn frame(&mut self, record: impl FnMut(&mut Ui<A>)) -> FrameReport {
        self.with_recorded(record, Self::frame_app)
    }

    /// Run one frame of a whole [`App`], as a host does, after the frames held input owes.
    pub fn frame_app(&mut self, app: &mut impl App<Action = A>) -> FrameReport {
        self.frame_app_recorded(app).report()
    }

    /// [`Self::frame_app`] with the render plan and the passes behind its report.
    pub(crate) fn frame_app_recorded(&mut self, app: &mut impl App<Action = A>) -> RecordedFrame {
        self.windows.begin();
        self.frame_after_held(app)
    }

    /// `frames` frames of `record` whose reports go unread; two is the usual least.
    pub fn prime(&mut self, frames: u32, record: impl FnMut(&mut Ui<A>)) {
        self.windows.begin();
        self.with_recorded(record, |h, app| {
            for _ in 0..frames {
                h.frame_after_held(app);
            }
        });
    }

    /// Move the clock forward by `dt`; input fed after it and the next frame carry the new time.
    /// An animation moves at most 0.1 s a frame, so it takes a step and a frame at a time.
    pub fn advance(&mut self, dt: Duration) -> &mut Self {
        self.time += dt;
        self
    }

    /// Park the clock at `time`. A time before now takes the interval of a reduced frame rate off
    /// the next frame, which starts at it.
    pub const fn set_time(&mut self, time: Duration) -> &mut Self {
        if time.as_nanos() < self.time.as_nanos() {
            self.earliest_repaint_at = None;
        }
        self.time = time;
        self
    }

    /// Move the clock past the double-click interval, so the next press starts a new run of
    /// clicks. Runs no frame.
    pub fn advance_past_double_click(&mut self) -> &mut Self {
        let interval = self.window().double_click_interval();
        self.advance(interval + Duration::from_millis(1));
        // A press from before the clock was set back lies ahead of it.
        self.time = self.time.max(self.next_click_run().unwrap_or_default());
        self
    }

    /// The first time a press starts a new run of clicks, past the double-click interval of the last
    /// one; `None` before the first press.
    fn next_click_run(&self) -> Option<Duration> {
        let interval = self.window().double_click_interval();
        let pressed = self.last_press?;
        Some(pressed + interval + Duration::from_millis(1))
    }

    /// Give the window `size` physical pixels from the next frame on, which reads the change as a
    /// resize. At [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu) a new texture holds it.
    ///
    /// # Panics
    ///
    /// At [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu), when either side is zero or past the device's
    /// largest 2D texture.
    #[track_caller]
    pub fn resize(&mut self, size: UVec2) -> &mut Self {
        match &mut self.paint {
            HarnessPaint::Cpu { size: held, .. } => {
                *held = size;
            }
            HarnessPaint::Gpu { target, .. } => {
                if target.size() != size {
                    *target = target.resized(TARGET_LABEL, size);
                    // The next frame sees the size alone, which two moves can bring back to where
                    // it was while the texture is new.
                    self.window.frames.invalidate_target_contents();
                }
            }
        }
        self.sync_display();
        self
    }

    /// Ask the window to close, as its close button does: the [`Self::window_commands`] of the call
    /// that runs the next frame hold the close, unless the app takes the ask by an
    /// [`on_close_request`](crate::Ui::on_close_request) row, which decides it.
    pub const fn request_close(&mut self) -> &mut Self {
        self.window.frames.request_close();
        self
    }

    /// Report `scale` physical pixels per logical pixel from the next frame on; the window keeps
    /// its physical size, which [`Self::resize`] moves.
    pub fn set_system_scale(&mut self, scale: SystemScale) -> &mut Self {
        self.window.system_scale = scale;
        self.sync_display();
        self
    }

    /// Report the monitor's refresh rate, which repaint wakes coalesce to; `None` reports none.
    pub fn set_refresh_millihertz(&mut self, millihertz: Option<NonZeroU32>) -> &mut Self {
        self.window.refresh_millihertz = millihertz;
        self.sync_display();
        self
    }

    /// Report `scheme` as the system's; `None`, the start, reports nothing, so
    /// [`Preference::System`](crate::Preference::System) shows the fallback.
    pub fn set_system_color_scheme(&mut self, scheme: Option<ColorScheme>) -> &mut Self {
        self.window.set_system_color_scheme(scheme);
        self
    }

    /// Report `reductions` as what the system asks to reduce, all three at once;
    /// [`Reductions::NONE`] at the start. See [`Window::reductions`](crate::Window::reductions).
    pub fn set_system_reductions(&mut self, reductions: Reductions) -> &mut Self {
        self.window.set_system_reductions(reductions);
        self
    }

    /// The raw input door, for an event no method below sends.
    ///
    /// # Panics
    ///
    /// When it presses a button that is held.
    #[track_caller]
    pub fn on_input(&mut self, event: InputEvent<'_>) -> InputDelta {
        match event {
            InputEvent::PointerPressed { button, kind } => {
                assert!(
                    self.held[button.idx()].is_none(),
                    "{button:?} is already held; release it before pressing it again",
                );
                let at = self.window().input().pointer_pos_after_held_input();
                self.held[button.idx()] = Some(PressOrigin { at, kind });
                self.last_press = Some(self.time);
            }
            InputEvent::PointerReleased(button) | InputEvent::PointerCanceled(button) => {
                self.held[button.idx()] = None;
            }
            InputEvent::SurfaceFocusLost => self.held = [None; PointerButton::COUNT],
            _ => {}
        }
        self.window.frames.on_input(event, self.time)
    }

    /// Move the pointer to `at`.
    ///
    /// # Panics
    ///
    /// When `at` names no one place in the last frame.
    #[track_caller]
    pub fn hover(&mut self, at: impl Into<Locator>) -> InputDelta {
        let point = self.aim(&at.into());
        self.on_input(InputEvent::PointerMoved(point))
    }

    /// Move the pointer to `at` and press `button` there.
    ///
    /// # Panics
    ///
    /// As [`Self::hover`], and when `button` is held already.
    #[track_caller]
    pub fn press(&mut self, at: impl Into<Locator>, button: PointerButton) -> InputDelta {
        self.hover(at);
        self.on_input(InputEvent::PointerPressed {
            button,
            kind: PointerKind::Mouse,
        })
    }

    /// Release `button` where the pointer is.
    pub fn release(&mut self, button: PointerButton) -> InputDelta {
        self.on_input(InputEvent::PointerReleased(button))
    }

    /// Press and release the left button at `at`: a press frame, then a release frame.
    ///
    /// # Panics
    ///
    /// As [`Self::press`].
    #[track_caller]
    pub fn click(&mut self, at: impl Into<Locator>) -> InputDelta {
        let pressed = self.press(at, PointerButton::Left);
        let released = self.release(PointerButton::Left);
        either(pressed, released)
    }

    /// Two left clicks at `at` as one run of clicks: a frame each for two presses and two releases.
    /// On a clock that holds still they are a double click; the second lands where the first did,
    /// with no second look at `at`.
    ///
    /// # Panics
    ///
    /// As [`Self::press`].
    #[track_caller]
    pub fn double_click(&mut self, at: impl Into<Locator>) -> InputDelta {
        let first = self.click(at);
        let pressed = self.on_input(InputEvent::PointerPressed {
            button: PointerButton::Left,
            kind: PointerKind::Mouse,
        });
        let released = self.release(PointerButton::Left);
        either(either(first, pressed), released)
    }

    /// [`Self::click`] with the right button.
    ///
    /// # Panics
    ///
    /// As [`Self::press`].
    #[track_caller]
    pub fn right_click(&mut self, at: impl Into<Locator>) -> InputDelta {
        let pressed = self.press(at, PointerButton::Right);
        let released = self.release(PointerButton::Right);
        either(pressed, released)
    }

    /// Move the pointer to `at` with a button held.
    ///
    /// # Panics
    ///
    /// As [`Self::hover`], when no button is held or it went down off the window, and when the
    /// move from the press is shorter than the drag threshold, so no drag would start.
    #[track_caller]
    pub fn drag_to(&mut self, at: impl Into<Locator>) -> InputDelta {
        let point = self.aim(&at.into());
        let held = self
            .held
            .iter()
            .find_map(|held| *held)
            .expect("drag_to needs a press first; no button is held");
        let threshold = held.kind.drag_threshold();
        let origin = held
            .at
            .expect("drag_to needs a press on the window; the pointer was off it");
        let travel = origin.distance(point);
        assert!(
            travel >= threshold,
            "drag_to({point:?}) moves {travel} px from the press at {origin:?}, under the \
             {threshold} px drag threshold; no drag would start",
        );
        self.on_input(InputEvent::PointerMoved(point))
    }

    /// Move the pointer to `at` and scroll by `delta`: [`WheelDelta::pixels`] as a touchpad does,
    /// [`WheelDelta::notches`] as a wheel turns, a line each. Positive `y` scrolls content down.
    ///
    /// # Panics
    ///
    /// As [`Self::hover`].
    #[track_caller]
    pub fn scroll(&mut self, at: impl Into<Locator>, delta: WheelDelta) -> InputDelta {
        self.hover(at);
        self.on_input(InputEvent::Scroll(delta))
    }

    /// Move the pointer to `at` and pinch by `factor`: above 1 zooms in.
    ///
    /// # Panics
    ///
    /// As [`Self::hover`].
    #[track_caller]
    pub fn pinch(&mut self, at: impl Into<Locator>, factor: ZoomFactor) -> InputDelta {
        self.hover(at);
        self.on_input(InputEvent::Pinch(factor))
    }

    /// Press and release a key in one frame, a tap: [`Self::key_down`], then [`Self::key_up`].
    pub fn key(&mut self, key: impl Into<Shortcut>) -> InputDelta {
        let shortcut = key.into();
        let down = self.key_down(shortcut);
        let up = self.key_up(shortcut);
        either(down, up)
    }

    /// Press a key, typing what it types, and leave it down until [`Self::key_up`]. A shortcut
    /// with modifiers holds them for the press and then restores the ones held before; a bare key
    /// presses under the modifiers held ([`Self::hold_modifiers`]).
    pub fn key_down(&mut self, key: impl Into<Shortcut>) -> InputDelta {
        let shortcut = key.into();
        self.under_mods(shortcut.mods, |h| h.on_input(shortcut.key_down()))
    }

    /// Release a key. A shortcut with modifiers holds them for the release and then restores the
    /// ones held before, as [`Self::key_down`] does for the press.
    pub fn key_up(&mut self, key: impl Into<Shortcut>) -> InputDelta {
        let shortcut = key.into();
        self.under_mods(shortcut.mods, |h| {
            h.on_input(InputEvent::KeyUp { key: shortcut.key })
        })
    }

    /// Run `send` with `mods` held, then restore the modifiers held before; with no modifiers,
    /// under the ones held.
    fn under_mods(
        &mut self,
        mods: ShortcutMods,
        send: impl FnOnce(&mut Self) -> InputDelta,
    ) -> InputDelta {
        if mods == ShortcutMods::NONE {
            return send(self);
        }
        let held = self.window().input().modifiers_after_held_input();
        self.hold_modifiers(mods.held());
        let delta = send(self);
        self.hold_modifiers(held);
        delta
    }

    /// Hold `mods` from now on. Sends nothing when they are held already, counting input that
    /// waits for a later frame.
    pub fn hold_modifiers(&mut self, mods: Modifiers) -> InputDelta {
        if self.window().input().modifiers_after_held_input() == mods {
            InputDelta::default()
        } else {
            self.on_input(InputEvent::ModifiersChanged(mods))
        }
    }

    /// Type `text` as key taps, one a character, each typing it; a newline taps Enter and a tab
    /// Tab.
    ///
    /// # Panics
    ///
    /// When `text` holds another control character, which no key types, and when more than 512 keys
    /// wait for the next frame, as they do behind one that types nothing, such as Enter.
    /// [`PlayStep::Type`](crate::PlayStep::Type) runs the frames a longer text needs.
    #[track_caller]
    pub fn type_text(&mut self, text: &str) -> InputDelta {
        text.chars().fold(InputDelta::default(), |delta, c| {
            let key = play::typed_key(c)
                .unwrap_or_else(|| panic!("{c:?} is a control character no key types"));
            assert!(
                self.window().input().held_input_room() >= 2,
                "{c:?} finds no room behind the input that waits; run a frame between the parts, \
                 or play a PlayStep::Type",
            );
            either(delta, self.key(key))
        })
    }

    /// Commit `text` to whatever holds the keyboard focus, as an input method commits it: no key
    /// event.
    pub fn insert_text(&mut self, text: &str) -> InputDelta {
        self.on_input(InputEvent::ImeCommit(text))
    }

    /// This harness with `app`, driven through the [`AgentWindow`](crate::AgentWindow) verbs a
    /// [`Remote`](crate::Remote) offers on a live window: play, settle, shot, read, query, find and
    /// widgets.
    pub const fn session<'h, T: App<Action = A>>(
        &'h mut self,
        app: &'h mut T,
    ) -> HarnessSession<'h, T> {
        HarnessSession { harness: self, app }
    }

    /// The visible interactive widgets of the last frame whose text holds `filter`, ignoring
    /// case, in paint order: what an agent reads to pick a locator. Needs no app; a
    /// [session](Self::session) lists the same through
    /// [`AgentWindow::widgets`](crate::AgentWindow::widgets).
    pub fn widgets(&self, filter: Option<&str>) -> Vec<InspectedWidget> {
        InspectedWidget::visible(self.shown(), filter)
    }

    /// `id`'s visible rect in the last frame: after transforms and clips, what the pointer hits.
    /// [`Self::layout_rect`] is the rect a layout test means; the two differ only under a
    /// transform or a clip.
    pub fn rect(&self, id: WidgetId) -> Option<Rect> {
        self.shown().response_for(id).rect
    }

    /// `id`'s arranged rect in the last frame: before transforms, not clipped; `None` when `id`
    /// did not arrange in it.
    pub fn layout_rect(&self, id: WidgetId) -> Option<Rect> {
        self.shown().response_for(id).layout_rect
    }

    /// The window point of `local`, a point in `id`'s arranged space, through every ancestor
    /// transform.
    ///
    /// # Panics
    ///
    /// When `id` did not arrange in the last frame, or another widget takes at that point the
    /// input `id` acts on: a press for a widget that clicks or drags, a hover for one that only
    /// hovers.
    #[track_caller]
    pub fn point_in(&self, id: WidgetId, local: Vec2) -> Vec2 {
        let response = self.shown().response_for(id);
        let layout = response.layout_rect.unwrap_or_else(|| {
            panic!("{id:?} has no arranged rect: it did not record, or no frame ran")
        });
        let pos = response.transform.apply_point(layout.min + local);
        let cascade = self.window().cascade();
        let routing = cascade
            .hit_rows()
            .iter()
            .find(|row| row.widget_id == id)
            .and_then(|row| row.sense.routing());
        if let Some(routes) = routing {
            let hit = cascade.hit_test(pos, routes);
            assert_eq!(
                hit,
                Some(id),
                "{id:?} does not take the pointer at {pos:?}; {hit:?} is on top there",
            );
        }
        pos
    }

    /// The topmost widget a hover at `pos` reaches.
    pub fn hit_at(&self, pos: Vec2) -> Option<WidgetId> {
        self.window().cascade().hit_test(pos, Sense::hovers)
    }

    /// `id`'s state row of type `S`, as [`Window::state`](crate::Window::state) reads it; `None` when there is no such
    /// row.
    pub fn state<S: 'static>(&self, id: WidgetId) -> Option<&S> {
        self.window().state::<S>(id)
    }

    /// The windows opened and closed by the frames of the last call that ran any,
    /// in the order called: one call may run several, as [`Self::frame`] runs the frames held input
    /// owes, and a [session](Self::session)'s play a frame for each edge. A harness has one window
    /// and records the rest; an open of a window already open is left out, as a host ignores it,
    /// and so is a close that repeats the last one in the same call.
    pub fn window_commands(&self) -> &[WindowCommand] {
        &self.windows.commands
    }

    /// The text on the window's clipboard, `None` when it holds none.
    ///
    /// # Panics
    ///
    /// When no clipboard answers; the harness's own, in memory, always does.
    pub fn clipboard_text(&self) -> Option<String> {
        self.window
            .cpu
            .resources
            .clipboard()
            .text()
            .expect("the harness clipboard is in memory")
    }

    /// Put `text` on the window's clipboard, for a paste to come.
    pub fn set_clipboard_text(&mut self, text: &str) -> &mut Self {
        self.window.cpu.resources.clipboard().set_text(text);
        self
    }

    /// Block until the device finished every frame painted so far, and the copies of their
    /// screenshots are back, so a screenshot asked lands in the next frame. Returns how the wait
    /// ended: [`GpuWait::Done`], or why the copies did not come back. Below
    /// [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu) nothing paints, and it is done at once.
    pub fn wait_for_gpu(&self) -> GpuWait {
        match &self.paint {
            HarnessPaint::Cpu { .. } => GpuWait::Done,
            HarnessPaint::Gpu { device, .. } => self.window.wait_for_gpu(device),
        }
    }

    /// Block until a [`Waker`](crate::Waker) of this window wakes it, or `timeout` passes, in
    /// real time; whether a wake waits for the next frame. For a caller that waits on work it
    /// knows of, past what [a session's settle](crate::AgentWindow::settle) waits for.
    pub fn wait_for_wake(&self, timeout: Duration) -> bool {
        self.window.wait_for_wake(timeout)
    }

    /// Whether a [`Waker`](crate::Waker) of this window woke it since the last frame, which the
    /// next frame takes.
    pub fn has_pending_wake(&self) -> bool {
        self.window.is_wake_pending()
    }

    /// Whether the device this harness paints with is lost, as
    /// [`OffscreenHost::is_device_lost`](crate::OffscreenHost::is_device_lost) reads it; never
    /// below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu). A frame then runs the app and
    /// paints nothing until [`Self::recover`] hands the harness a new device.
    pub fn is_device_lost(&self) -> bool {
        self.gpu().is_some_and(Gpu::is_lost)
    }

    /// The device this harness paints with; none below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu).
    pub(crate) const fn gpu(&self) -> Option<&Gpu> {
        match &self.paint {
            HarnessPaint::Cpu { .. } => None,
            HarnessPaint::Gpu { device, .. } => Some(device.gpu()),
        }
    }

    /// Paint with `gpu` from now on, in place of a lost device, as
    /// [`OffscreenHost::recover`](crate::OffscreenHost::recover) does: every GPU object the
    /// harness holds is built again on it, the window's target included, and the UI state stays.
    ///
    /// # Panics
    ///
    /// Below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu), which paints with no device; when
    /// either side of the window's physical size is past `gpu`'s largest 2D texture, which a
    /// smaller GPU can hold, as [`HarnessBuilder::build`] and [`Self::resize`] panic past it; and
    /// if `gpu` cannot run Palantir's pipelines, as [`HarnessBuilder::build`] says.
    #[track_caller]
    pub fn recover(&mut self, gpu: Gpu) {
        let HarnessPaint::Gpu { target, device } = &mut self.paint else {
            panic!("a harness below HarnessDepth::Gpu paints with no device to recover");
        };
        *target = OwnedTarget::window(
            &gpu,
            TARGET_LABEL,
            target.size(),
            target.as_target().format(),
        );
        self.window.recover(device, gpu);
    }

    /// Render one frame of `app` at the clock as it stands, where [`Self::set_time`] parks it, and
    /// write the window's pixels into `pixels` in the target's format
    /// ([`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu)'s `format`): rows top down, unpadded, 4
    /// bytes a pixel of 8-bit sRGB RGBA by default, 8 of `Rgba16Float`. That frame alone: no held
    /// input is delivered, the clock does not move, and no frame waits for the picture to land, as
    /// [a session's shot](crate::AgentWindow::shot) does. For a recording, which sets each
    /// frame's time.
    ///
    /// # Errors
    ///
    /// [`PlayError::NoPixels`] below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu),
    /// [`PlayError::DeviceLost`] when the device is lost before the pixels come back, and
    /// [`PlayError::GpuTimedOut`] when it does not finish the frame in time; `pixels` is left
    /// empty on either.
    ///
    /// # Panics
    ///
    /// Panics where the window's pixels pass the device's `max_buffer_size`.
    pub fn capture(
        &mut self,
        app: &mut impl App<Action = A>,
        pixels: &mut Vec<u8>,
    ) -> Result<(), PlayError> {
        if !self.paint.paints() {
            return Err(PlayError::NoPixels);
        }
        self.windows.begin();
        self.run_frame(app);
        let target = self
            .paint
            .target_mut()
            .expect("a harness that paints holds a target");
        device_answered(target.copy_texels(pixels))
    }

    /// Edit the settings the window holds, which a closure's frames run under, and ask for a frame
    /// where what it shows moved. An [`App`] says its own at each record.
    pub fn edit_settings(&mut self, edit: impl FnOnce(&mut WindowSettings)) -> &mut Self {
        self.window.frames.edit_settings(edit);
        self.sync_display();
        self
    }

    /// What the host's windows load through.
    pub fn assets(&self) -> Assets {
        Assets::new(self.window.cpu.resources.clone())
    }

    /// Carry out what `ask` asks for at once, as an [`App::update`] does ahead of its frame.
    pub fn command(&mut self, ask: impl FnOnce(&mut UiCommands)) {
        self.window.frames.command(ask);
    }

    /// The window as its last frame left it.
    pub fn window(&self) -> &Window {
        self.shown().window()
    }

    /// The last frame, with the widgets it holds.
    pub const fn shown(&self) -> ShownFrame<'_> {
        self.window.frames.shown()
    }

    /// One frame of `app`, after those held input owes.
    fn frame_after_held(&mut self, app: &mut impl App<Action = A>) -> RecordedFrame {
        self.deliver_held_input(app);
        self.drive(app)
    }

    fn deliver_held_input(&mut self, app: &mut impl App<Action = A>) {
        while self.window().input().has_held_input() {
            self.drive(app);
        }
    }

    /// One frame of `app` no sooner than the reduced-power interval lets it (rule 9).
    fn drive(&mut self, app: &mut impl App<Action = A>) -> RecordedFrame {
        if let Some(at) = self.earliest_repaint_at {
            self.time = self.time.max(at);
        }
        self.run_frame(app)
    }

    /// One frame of `app` at the harness's time: record to the harness's depth, keep the window
    /// commands, and paint onto the target at [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu)
    /// while the device lives.
    fn run_frame(&mut self, app: &mut impl App<Action = A>) -> RecordedFrame {
        let now = self.time;
        let recorded = match &mut self.paint {
            HarnessPaint::Cpu { size, rows } => {
                let target = HarnessPaint::unpainted(*size);
                match rows {
                    Some(rows) => {
                        self.window
                            .compose_frame(app, ComposeCanvas { target, rows }, now)
                    }
                    None => self.window.record_frame(app, target, now),
                }
            }
            HarnessPaint::Gpu { target, device } => self.window.paint_frame(
                app,
                HeadlessCanvas {
                    device,
                    target: target.as_target(),
                },
                now,
            ),
        };
        let own = self.window.frames.window().token();
        let open = self.window.cpu.resources.windows();
        self.windows.file(self.window.commands.drain(), open, own);
        self.earliest_repaint_at = recorded.earliest_repaint_at;
        self.repaint_at = recorded.repaint_at;
        recorded
    }

    /// Frames of `app` until it settles, as [a session's settle](crate::AgentWindow::settle) runs
    /// them; the frames recorded. Only a frame that asks for another counts against
    /// [`settle_frames`](crate::HarnessBuilder::settle_frames), and none while the app is busy,
    /// whose work the frames wait on: one that asks as it works, as a progress spinner does, gets a
    /// frame's time of real time for its next wake before each. Past `limit` of real time it ends
    /// unsettled.
    fn settle_frames_of(
        &mut self,
        app: &mut impl App<Action = A>,
        limit: Duration,
    ) -> Result<u32, PlayError> {
        let first = self.window().record_frame_idx();
        let began = Instant::now();
        let busy_limit = self.pace.background_wait.saturating_mul(BUSY_SETTLE_WAITS);
        let mut asking = 0;
        loop {
            let RecordedFrame { asked, busy, .. } = self.next_frame(app);
            let screenshots = self.window.frames.has_pending_screenshots();
            // A wake that is no busy work's progress asks for frames as an animation does.
            if asked.is_some() || screenshots || (self.window.is_wake_pending() && !busy) {
                // A lost device lands no screenshot and paints no frame an animation asks for.
                if self.is_device_lost() {
                    return Err(PlayError::DeviceLost);
                }
                if !busy {
                    asking += 1;
                    if asking == self.pace.settle_frames.get() {
                        return Err(PlayError::Unsettled {
                            frames_recorded: play::frames_recorded(
                                first,
                                self.window().record_frame_idx(),
                            ),
                            asked_from: asked.and_then(FrameCause::asked_from),
                        });
                    }
                }
                if screenshots {
                    device_answered(self.wait_for_gpu())?;
                }
                let waited = began.elapsed();
                if waited >= limit || (busy && waited > busy_limit) {
                    return Err(PlayError::StillBusy { waited });
                }
                if busy {
                    let wait = self.pace.frame_dt.min(limit - waited);
                    self.window.wait_for_wake(wait);
                }
                continue;
            }
            let wake_pending = self.window.is_wake_pending();
            if !busy && !wake_pending {
                return Ok(play::frames_recorded(
                    first,
                    self.window().record_frame_idx(),
                ));
            }
            let waited = began.elapsed();
            if waited >= limit || (busy && waited > busy_limit) {
                return Err(PlayError::StillBusy { waited });
            }
            if wake_pending {
                continue;
            }
            let wait = self.pace.background_wait.min(limit - waited);
            if !self.window.wait_for_wake(wait) {
                return Err(if wait < self.pace.background_wait {
                    PlayError::StillBusy {
                        waited: began.elapsed(),
                    }
                } else {
                    PlayError::Busy { waited: wait }
                });
            }
        }
    }

    /// Move the clock to where the next press starts a new run of clicks, with the frames a window
    /// would run meanwhile: each at the time the last one asked, and no sooner than a frame's time
    /// after it, so the double-click interval over a frame's time bounds them.
    fn pass_click_run(&mut self, app: &mut impl App<Action = A>) {
        let Some(next_run) = self.next_click_run() else {
            return;
        };
        let mut due = self.repaint_at;
        while let Some(at) = due
            && at <= next_run
            && self.time < next_run
        {
            self.time = at.max(self.time + self.pace.frame_dt);
            let report = self.frame_after_held(app).report();
            due = if report.repaint_requested {
                Some(self.time)
            } else {
                report.repaint_at
            };
        }
        self.time = self.time.max(next_run);
    }

    /// One frame of `app`, one frame's time after the last.
    fn next_frame(&mut self, app: &mut impl App<Action = A>) -> RecordedFrame {
        self.advance(self.pace.frame_dt);
        self.frame_after_held(app)
    }

    fn spec(&self) -> FrameSpec {
        self.window.spec(self.paint.target_key(), self.time)
    }

    /// Show the display the next frame lays out at before it runs, so a point read off it is right.
    fn sync_display(&mut self) {
        let stamp = self.window.frames.stamp(&self.spec());
        self.window.frames.set_display(stamp.display);
    }

    fn mark_warm(&mut self) {
        let stamp = self.window.frames.stamp(&self.spec());
        self.window.frames.set_prev_stamp(stamp);
    }

    #[track_caller]
    fn aim(&self, at: &Locator) -> Vec2 {
        at.find(&(), self.shown())
            .unwrap_or_else(|error| panic!("{error}"))
            .point
    }

    #[track_caller]
    fn assert_frame_dt(dt: Duration) {
        assert!(
            dt.as_secs_f32() <= MAX_ANIMATION_DT,
            "a {dt:?} step is past the {MAX_ANIMATION_DT} s an animation integrates, and would end \
             it short; run more, shorter frames",
        );
    }
}

/// What a wait for the device means to a player. A wait that timed out ends the step: the device
/// hangs, and another wait would hold the caller for the whole bound again, as many as
/// [`settle_frames`](crate::HarnessBuilder::settle_frames) times.
const fn device_answered(wait: GpuWait) -> Result<(), PlayError> {
    match wait {
        GpuWait::Done => Ok(()),
        GpuWait::DeviceLost => Err(PlayError::DeviceLost),
        GpuWait::TimedOut => Err(PlayError::GpuTimedOut),
    }
}

const fn either(a: InputDelta, b: InputDelta) -> InputDelta {
    InputDelta {
        repaint_requested: a.repaint_requested || b.repaint_requested,
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::Damage;
    use crate::damage::region::{CollapsedDamage, DamageRegion, MergePolicy};
    use crate::host::harness::{Harness, HarnessPaint};
    use crate::primitives::paint::image::Image;
    use crate::renderer::frontend::BuildPlan;
    use crate::renderer::render_buffer::RenderBuffer;
    use crate::renderer::render_plan::RenderPlan;
    use crate::renderer::row_table::RowTable;
    use crate::theme::Theme;
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::error::ThemeEffectError;
    use crate::ui::Ui;
    use crate::ui::app::App;
    use crate::ui::frame_report::RecordedFrame;
    use crate::ui::window_frames::WindowFrames;
    use std::rc::Rc;

    impl HarnessPaint {
        /// The row table a build outside a painted frame registers its gradients in: the device
        /// pool's where the harness paints, which its next submit flushes, else its own.
        ///
        /// # Panics
        ///
        /// At [`HarnessDepth::Record`](crate::HarnessDepth::Record), which builds no draw list.
        pub(super) const fn rows_mut(&mut self) -> &mut RowTable {
            match self {
                Self::Cpu { rows, .. } => rows
                    .as_mut()
                    .expect("a harness at HarnessDepth::Record builds no draw list"),
                Self::Gpu { device, .. } => device.backend.rows_mut(),
            }
        }
    }

    impl<A: 'static> Harness<A> {
        /// Load `theme` and show it for `scheme`, as an app does at a record.
        ///
        /// # Errors
        ///
        /// [`ThemeEffectError`] where the theme names an effect it cannot paint.
        pub fn set_scheme_theme(
            &mut self,
            scheme: ColorScheme,
            theme: impl Into<Rc<Theme>>,
        ) -> Result<(), ThemeEffectError> {
            self.window.frames.set_scheme_theme(scheme, theme)
        }

        pub(crate) const fn ui(&self) -> &Ui<A> {
            self.window.frames.ui()
        }

        /// The window's `Ui` between two frames, to reach what no frame of a test or a bench does.
        pub(crate) const fn ui_mut(&mut self) -> &mut Ui<A> {
            self.window.frames.ui_mut()
        }

        pub(crate) const fn render_buffer(&self) -> &RenderBuffer {
            self.window.cpu.frontend.buffer()
        }

        /// Build the draw list of the last frame's scene by `plan`, its backdrops left out, and
        /// read it: the encode and compose alone, as a bench times them.
        ///
        /// # Panics
        ///
        /// At [`HarnessDepth::Record`](crate::HarnessDepth::Record), which builds no draw list.
        pub(crate) fn rebuild(&mut self, plan: RenderPlan) -> &RenderBuffer {
            self.window.cpu.frontend.build(
                self.window.frames.ui().frame_scene(),
                BuildPlan::without_backdrops(plan, self.paint.rows_mut()),
            );
            self.window.cpu.frontend.buffer()
        }

        /// Build the draw list of the whole retained scene, as a full repaint does; at
        /// [`HarnessDepth::Compose`](crate::HarnessDepth::Compose), it paints nothing.
        ///
        /// # Panics
        ///
        /// At [`HarnessDepth::Record`](crate::HarnessDepth::Record), which builds no draw list.
        pub fn paint_full(&mut self) {
            let plan = RenderPlan {
                clear: self.ui().theme().window_bg,
                damage: Damage::Full,
            };
            self.window
                .frames
                .compose(&mut self.window.cpu.frontend, self.paint.rows_mut(), plan);
        }

        /// The window's pixels as the last frame left them, waited for. See
        /// [`OwnedTarget::read_back`](crate::internals::OwnedTarget::read_back).
        ///
        /// # Panics
        ///
        /// Below [`HarnessDepth::Gpu`](crate::HarnessDepth::Gpu), which paints no pixels.
        pub fn read_back(&self) -> Image {
            let HarnessPaint::Gpu { target, .. } = &self.paint else {
                panic!("a harness below HarnessDepth::Gpu paints no pixels");
            };
            target.read_back()
        }

        /// Exactly one frame of a whole [`App`], delivering nothing held, with the render plan and
        /// the passes behind its report.
        pub(crate) fn step_recorded(&mut self, app: &mut impl App<Action = A>) -> RecordedFrame {
            self.windows.begin();
            self.drive(app)
        }

        pub(crate) const fn frames(&self) -> &WindowFrames<A> {
            &self.window.frames
        }

        pub(crate) const fn frames_mut(&mut self) -> &mut WindowFrames<A> {
            &mut self.window.frames
        }

        pub(crate) fn collapsed_damage(&self) -> CollapsedDamage {
            DamageRegion::collapse_from(
                self.frames().damage().raw_rects(),
                MergePolicy::DEFAULT,
                self.ui().display().logical_rect(),
            )
        }

        pub(crate) fn damage_region(&self) -> DamageRegion {
            self.collapsed_damage().region
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::damage::Damage;
    use crate::damage::region::DamageRegion;
    use crate::gpu::atlas::atlas_format::AtlasFormat;
    use crate::gpu::atlas::page_list::PageList;
    use crate::host::harness::{Harness, HarnessPaint};
    use crate::internals::paint_capture::PaintCapture;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::translate_scale::TranslateScale;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::input_event::InputEvent;
    use crate::primitives::input::interaction::input_delta::InputDelta;
    use crate::primitives::layout::sizing::SizeSpec;
    use crate::primitives::math::animatable::Animatable;
    use crate::renderer::frontend::Frontend;
    use crate::renderer::frontend::encoder::Encoder;
    use crate::renderer::render_plan::RenderPlan;
    use crate::renderer::row_table::RowTable;
    use crate::scene::endpoint::Endpoint;
    use crate::scene::layer::Layer;
    use crate::scene::tree::node_id::NodeId;
    use crate::ui::Ui;
    use crate::ui::app::App;
    use crate::ui::commands::Commands;
    use crate::ui::edit::Edit;
    use crate::ui::frame::Frame;
    use crate::ui::frame_report::{FrameReport, RecordedFrame};
    use crate::ui::loop_policy::LoopPolicy;
    use crate::ui::record_pass::RecordPass;
    use crate::ui::resources::UiResources;
    use crate::ui::window::Window;
    use crate::ui::window_frames::frame_spec::FrameSpec;
    use crate::widget_core::configure::Configure;
    use crate::widgets::panel::Panel;
    use crate::window::window_token::WindowToken;
    use glam::{UVec2, Vec2};
    use std::cell::RefCell;
    use std::fmt;
    use std::marker::PhantomData;
    use std::time::Duration;
    use std::vec;

    /// The ambient font size this crate's unit tests frame at, pinned so the default text size
    /// can move without their hand-computed text metrics moving with it, as the visual suite pins
    /// its palette. Every other harness keeps the stock theme, as a host does.
    const FIXTURE_FONT_SIZE: f32 = 16.0;

    impl Harness {
        /// A window of `size` that shapes with the mono fallback at [`FIXTURE_FONT_SIZE`], whose
        /// metrics this crate's tests compute by hand.
        pub(crate) fn mono(size: UVec2) -> Self {
            Self::acting(size)
        }

        /// [`Self::mono`], whose records give `A`.
        pub(crate) fn acting<A: 'static>(size: UVec2) -> Harness<A> {
            Self::builder(size)
                .actions()
                .mono()
                .build()
                .with_fixture_font_size()
        }

        /// [`Self::mono`] with a cold recorder: frame 1 runs the warmup pass.
        pub(crate) fn cold(size: UVec2) -> Self {
            Self::builder(size)
                .mono()
                .cold()
                .build()
                .with_fixture_font_size()
        }

        /// A recording window of `size` over `resources`, which other harnesses may share as
        /// windows of one host: it takes the first token none of them holds.
        pub(crate) fn from_resources(resources: UiResources, size: UVec2) -> Self {
            Self::acting_over(resources, size)
        }

        /// [`Self::from_resources`], whose records give `A`.
        pub(crate) fn acting_over<A: 'static>(resources: UiResources, size: UVec2) -> Harness<A> {
            let token = (0..u64::MAX)
                .map(WindowToken)
                .find(|token| !resources.windows().contains(*token))
                .expect("a free token");
            Self::builder(size).actions().build_over(resources, token)
        }
    }

    impl<A: 'static> Harness<A> {
        /// Exactly one frame, delivering nothing held.
        pub(crate) fn step(&mut self, record: impl FnMut(&mut Ui<A>)) -> FrameReport {
            self.with_recorded(record, Self::step_recorded).report()
        }

        /// What the last record of one frame of `record` returned.
        ///
        /// # Panics
        ///
        /// When the frame ran no record (rule 5).
        #[track_caller]
        pub(crate) fn frame_value<R>(&mut self, mut record: impl FnMut(&mut Ui<A>) -> R) -> R {
            self.windows.begin();
            self.with_recorded(
                |ui: &mut Ui<A>| {
                    record(ui);
                },
                |h, app| h.deliver_held_input(app),
            );
            let mut last = None;
            self.with_recorded(
                |ui: &mut Ui<A>| last = Some(record(ui)),
                |h, app| h.drive(app),
            );
            last.expect(
                "the frame ran no record: a paint animation was its only cause, as a focused \
                 TextEdit's caret blink is. Feed an input or request a repaint first.",
            )
        }

        /// `frames` frames of `record`, the clock moving `dt` before each: the way an animation
        /// moves.
        ///
        /// # Panics
        ///
        /// When `dt` is past the longest step an animation integrates, 0.1 s, which would end it
        /// short with no sign.
        #[track_caller]
        pub(crate) fn advance_frames(
            &mut self,
            frames: u32,
            dt: Duration,
            record: impl FnMut(&mut Ui<A>),
        ) {
            Self::assert_frame_dt(dt);
            self.windows.begin();
            self.with_recorded(record, |h, app| {
                for _ in 0..frames {
                    h.advance(dt);
                    h.frame_after_held(app);
                }
            });
        }

        /// The actions the rows of the last frame's record give for the input since, in the frame
        /// that `record` shows.
        pub(crate) fn acts(&mut self, record: impl FnMut(&mut Ui<A>)) -> Vec<A> {
            self.frame(record);
            self.take_actions()
        }

        /// One frame of `record` in a window that showed none since its last one.
        pub(crate) fn frame_shown_again(&mut self, record: impl FnMut(&mut Ui<A>)) -> FrameReport {
            let spec = FrameSpec {
                shown_again: true,
                ..self.spec()
            };
            self.with_recorded(record, |h, app| {
                let recorded = h.window.frames.record(spec, app);
                h.window.frames.finish_unpainted();
                recorded.report()
            })
        }

        pub(crate) fn frame_recorded(&mut self, record: impl FnMut(&mut Ui<A>)) -> RecordedFrame {
            self.with_recorded(record, Self::frame_app_recorded)
        }

        pub(crate) fn set_pixel_snap(&mut self, pixel_snap: bool) -> &mut Self {
            self.window
                .edit_facts(|facts| facts.pixel_snap = pixel_snap);
            self.sync_display();
            self
        }

        pub(crate) fn set_loop_policy(&mut self, policy: LoopPolicy) -> &mut Self {
            self.window.edit_facts(|facts| facts.loop_policy = policy);
            self
        }

        pub(crate) fn set_double_click_interval(&mut self, interval: Duration) -> &mut Self {
            self.window
                .edit_facts(|facts| facts.double_click = interval);
            self
        }

        pub(crate) const fn frontend(&self) -> &Frontend {
            &self.window.cpu.frontend
        }

        pub(crate) const fn backdrop_blurs(&self) -> usize {
            match &self.paint {
                HarnessPaint::Gpu { device, .. } => device.backend.backdrop_blurs(),
                HarnessPaint::Cpu { .. } => {
                    panic!("a harness below HarnessDepth::Gpu runs no blur")
                }
            }
        }

        pub(crate) fn backdrop_list(&self) -> &PageList {
            match &self.paint {
                HarnessPaint::Gpu { device, .. } => device.backend.atlas_list(AtlasFormat::Rgba16F),
                HarnessPaint::Cpu { .. } => {
                    panic!("a harness below HarnessDepth::Gpu keeps no result")
                }
            }
        }

        pub(crate) const fn atlas_decayed(&self) -> bool {
            match &self.paint {
                HarnessPaint::Gpu { device, .. } => device.backend.atlas_decayed(),
                HarnessPaint::Cpu { .. } => {
                    panic!("a harness below HarnessDepth::Gpu holds no pool")
                }
            }
        }

        pub(crate) fn effect_image_groups(&self) -> usize {
            match &self.paint {
                HarnessPaint::Gpu { device, .. } => {
                    device.backend.image_store().read_effect_groups().len()
                }
                HarnessPaint::Cpu { .. } => {
                    panic!("a harness below HarnessDepth::Gpu binds no image")
                }
            }
        }

        /// This harness framing at [`FIXTURE_FONT_SIZE`], for a test that computes text metrics
        /// by hand.
        pub(crate) fn with_fixture_font_size(mut self) -> Self {
            self.ui_mut().theme_mut().text.font_size = FIXTURE_FONT_SIZE;
            self
        }

        pub(crate) fn frame_passes<R>(
            &mut self,
            mut record: impl FnMut(&mut Ui<A>) -> R,
        ) -> Passes<R> {
            self.windows.begin();
            self.with_recorded(
                |ui: &mut Ui<A>| {
                    record(ui);
                },
                |h, app| h.deliver_held_input(app),
            );
            self.step_passes(record)
        }

        pub(crate) fn step_passes<R>(
            &mut self,
            mut record: impl FnMut(&mut Ui<A>) -> R,
        ) -> Passes<R> {
            let mut values = Vec::new();
            let recorded = self.with_recorded(
                |ui: &mut Ui<A>| {
                    let value = record(ui);
                    if ui.running_pass() != RecordPass::Warmup {
                        values.push(value);
                    }
                },
                |h, app| h.drive(app),
            );
            Passes { values, recorded }
        }

        /// One frame of `record` with the damage baseline dropped, as after a lost target: it
        /// repaints whole.
        pub(crate) fn frame_without_baseline(
            &mut self,
            record: impl FnMut(&mut Ui<A>),
        ) -> RecordedFrame {
            self.window.frames.invalidate_target_contents();
            self.with_recorded(record, Self::drive)
        }

        /// Frames of `app` until one asks no repaint, as a session's settle runs them; the frames
        /// run.
        ///
        /// # Panics
        ///
        /// When the window does not settle.
        pub(crate) fn settled(&mut self, app: &mut impl App<Action = A>) -> u32 {
            self.settle_frames_of(app, Duration::MAX)
                .unwrap_or_else(|error| panic!("{error}"))
        }

        pub(crate) fn under_outer<R>(&mut self, mut f: impl FnMut(&mut Ui<A>) -> R) -> R {
            self.frame_value(|ui| {
                Panel::hstack()
                    .auto_id()
                    .size(SizeSpec::FILL)
                    .show(ui, &mut f)
                    .inner
            })
        }

        pub(crate) fn pointer_left(&mut self) -> InputDelta {
            self.on_input(InputEvent::PointerLeft)
        }

        /// `id`'s map from arranged space to the window, unchecked, unlike [`Self::point_in`].
        pub(crate) fn transform(&self, id: WidgetId) -> TranslateScale {
            self.ui().response_for(id).transform
        }

        pub(crate) fn center_of(&self, id: WidgetId) -> Vec2 {
            self.rect(id)
                .unwrap_or_else(|| panic!("{id:?} has no visible rect"))
                .center()
        }

        pub(crate) fn node_for_widget_id(&self, id: WidgetId) -> NodeId {
            self.ui().forest().node_for_widget_id(Layer::Main, id)
        }

        pub(crate) fn node_of(&self, id: WidgetId) -> Option<Endpoint> {
            self.ui().cascade().endpoint(id)
        }

        pub(crate) fn main_child_ids(&self, parent: NodeId) -> Vec<NodeId> {
            self.ui()
                .tree(Layer::Main)
                .children(parent)
                .map(|child| child.id)
                .collect()
        }

        pub(crate) fn main_child_rects(&self, parent: NodeId) -> Vec<Rect> {
            self.ui()
                .tree(Layer::Main)
                .children(parent)
                .map(|child| self.ui().plane_layout(Layer::Main).rect[child.id.idx()])
                .collect()
        }

        pub(crate) fn animation_row_count<T: Animatable>(&mut self) -> usize {
            self.ui_mut().animation_mut().row_count::<T>()
        }

        pub(crate) fn encode_paint(&self) -> PaintCapture {
            self.encode(Damage::Full)
        }

        pub(crate) fn encode_paint_for(&self, region: DamageRegion) -> PaintCapture {
            self.encode(Damage::Partial(region.unmeasured()))
        }

        fn encode(&self, damage: Damage) -> PaintCapture {
            let plan = RenderPlan {
                clear: self.ui().theme().window_bg,
                damage,
            };
            Encoder::default().capture(self.ui().frame_scene(), plan, &mut RowTable::default())
        }

        /// Run a frame of an app that shows `state` and moves it by its actions, which are handed
        /// back in the order they came.
        pub(crate) fn frame_over<S>(
            &mut self,
            state: &mut S,
            mut record: impl ShowState<S, A>,
        ) -> Vec<A>
        where
            A: Moves<S>,
        {
            let mut app = Taking::new(
                (state, Vec::new()),
                |(state, taken), action: A, _, _| {
                    action.apply(state);
                    taken.push(action);
                },
                |ui, (state, _)| record(ui, state),
            );
            self.frame_app(&mut app);
            app.state.1
        }
    }

    /// An action of a test's app, which moves its state `S` ahead of the record.
    pub(crate) trait Moves<S> {
        fn apply(&self, state: &mut S);
    }

    impl<T: Clone> Moves<T> for Edit<T> {
        fn apply(&self, state: &mut T) {
            let (Self::Changed(value) | Self::Committed(value)) = self;
            state.clone_from(value);
        }
    }

    /// What an app's update does to its state with an action.
    pub(crate) trait TakeAction<S, A>: FnMut(&mut S, A, &Window, &mut Commands<A>) {}

    impl<S, A, F> TakeAction<S, A> for F where F: FnMut(&mut S, A, &Window, &mut Commands<A>) {}

    /// What an app of the action `A` shows of its state.
    pub(crate) trait ShowState<S, A>: FnMut(&mut Ui<A>, &S) {}

    impl<S, A, F> ShowState<S, A> for F where F: FnMut(&mut Ui<A>, &S) {}

    /// An app of a state and two closures: what its update does to the state with an action, and
    /// what it shows of it.
    pub(crate) struct Taking<S, A, T, R> {
        pub(crate) state: S,
        take: T,
        record: RefCell<R>,
        action: PhantomData<A>,
    }

    impl<S: fmt::Debug, A, T, R> fmt::Debug for Taking<S, A, T, R> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("Taking")
                .field("state", &self.state)
                .finish_non_exhaustive()
        }
    }

    impl<S, A, T, R> Taking<S, A, T, R>
    where
        A: 'static,
        T: TakeAction<S, A>,
        R: ShowState<S, A>,
    {
        pub(crate) const fn new(state: S, take: T, record: R) -> Self {
            Self {
                state,
                take,
                record: RefCell::new(record),
                action: PhantomData,
            }
        }
    }

    /// The update of an app whose action is its next state.
    type Replace<V> = fn(&mut V, V, &Window, &mut Commands<V>);

    impl<V: 'static, R: ShowState<V, V>> Taking<V, V, Replace<V>, R> {
        pub(crate) const fn replacing(state: V, record: R) -> Self {
            Self::new(state, |state, next, _, _| *state = next, record)
        }
    }

    impl<S, A, T, R> App for Taking<S, A, T, R>
    where
        A: 'static,
        T: TakeAction<S, A>,
        R: ShowState<S, A>,
    {
        type Action = A;

        fn update(
            &mut self,
            window: &Window,
            actions: vec::Drain<'_, A>,
            commands: &mut Commands<A>,
        ) {
            for action in actions {
                (self.take)(&mut self.state, action, window, commands);
            }
        }

        fn record(&self, frame: Frame<'_, A>) {
            (self.record.borrow_mut())(frame.keep(), &self.state);
        }
    }

    /// The values one frame's record closure returned, one per record pass in run order, warmup
    /// left out.
    #[derive(Debug)]
    pub(crate) struct Passes<R> {
        values: Vec<R>,
        recorded: RecordedFrame,
    }

    impl<R> Passes<R> {
        pub(crate) const fn recorded(&self) -> &RecordedFrame {
            &self.recorded
        }

        pub(crate) fn a(&self) -> &R {
            self.values.first().expect("the frame ran no record pass")
        }

        pub(crate) const fn len(&self) -> usize {
            self.values.len()
        }
    }
}

#[cfg(test)]
mod tests;
