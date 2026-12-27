//! [`Recorder`], a record in progress, and [`Recording`], the calls on it that run a body. It records
//! through `Node` and shapes, never through a widget, so it sits below the authoring layer.

use crate::animation::animated::Animated;
use crate::animation::animation_map_typed::AnimationClock;
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::clipboard::Clipboard;
use crate::common::tracy;
use crate::display::frame_pacing;
use crate::gpu::gpu_paint::gpu_views::RecordedView;
use crate::input::key_reader::KeyReader;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_policy::InputPolicy;
use crate::primitives::input::interaction::pointer_action::PointerAction;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerEvent;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
use crate::primitives::input::watch::{KeyboardWake, PointerWake};
use crate::primitives::layout::layout_mode::{GridDefId, ScrollbarsDefId};
use crate::primitives::layout::track::Track;
use crate::primitives::math::animatable::Animatable;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::interned_str::InternedStr;
use crate::primitives::text::text_input::TextInput;
use crate::scene::forest::Forest;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::layer::Layer;
use crate::scene::node::Node;
use crate::scene::node::inherited::Inherited;
use crate::scene::scrollbars_def::ScrollbarsDef;
use crate::scene::seen_ids::ResolvedId;
use crate::scene::tree::NodeChrome;
use crate::shape::PaintedBy;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::record_store::Resolve;
use crate::text::probe::TextProbe;
use crate::text::run::TextRun;
use crate::ui::Ui;
use crate::ui::added_shape::AddedShape;
use crate::ui::behavior::Behavior;
use crate::ui::frame_asks::{FrameAsks, RecordWake};
use crate::ui::frame_cause::FrameCause;
use crate::ui::inspected_widget::InspectedWidget;
use crate::ui::layer_scope::LayerScope;
use crate::ui::layout_reads::{LayoutReads, RowFit, ScrollHold};
use crate::ui::overlay_stack::OverlayStack;
use crate::ui::record_pass::RecordPass;
use crate::ui::routes::{KeyMatch, On, OpenEdit, Routes, Then};
use crate::ui::window;
use crate::ui::window::Window;
use crate::window::cursor_icon::CursorIcon;
use crate::window::error::ScreenshotError;
use crate::window::ime_area::ImeRequest;
use crate::window::screenshot::ScreenshotId;
use crate::window::window_config::WindowConfig;
use crate::window::window_token::WindowToken;
use glam::Vec2;
use std::fmt;
use std::ops::Deref;
use std::panic::Location;
use std::time::Duration;

/// A record in progress: the nodes, shapes and layers widgets author a frame through, over the
/// [`Window`] it is for. Coordinates are logical pixels; `Display::scale_factor` converts to
/// physical at the wgpu boundary. Fields are private so widgets share one method surface.
///
/// Derefs to the [`Window`] for reading alone, with no `DerefMut`: what a record writes to it is a
/// method here. As Makepad's `Cx2d` derefs to its `Cx`
/// ([`cx_2d.rs`](https://github.com/makepad/makepad/blob/main/draw/src/cx_2d.rs)).
#[derive(Debug)]
pub struct Recorder {
    pub(super) window: Window,
    pub(super) forest: Forest,
    pub(super) overlays: OverlayStack,
    pub(super) layout_reads: LayoutReads,
    /// Of the running record; empty between two.
    pub(super) routes: Routes,
    /// Of the running record; empty between two frames, but for what is asked outside one.
    pub(super) asks: FrameAsks,
}

impl Deref for Recorder {
    type Target = Window;

    #[inline]
    fn deref(&self) -> &Window {
        &self.window
    }
}

/// Widget-facing authoring API; mostly one-line delegations to sealed subsystems. The host's side
/// is on `WindowFrames`.
impl Recorder {
    pub(super) fn new(window: Window) -> Self {
        Self {
            forest: Forest::new(window.resources.text().family_keys()),
            window,
            overlays: OverlayStack::default(),
            layout_reads: LayoutReads::default(),
            routes: Routes::default(),
            asks: FrameAsks::default(),
        }
    }

    /// Open the pass: clear what the record is about to refill.
    ///
    /// Each reset is per *pass* because the record re-asserts it; a paint-only frame runs none and
    /// must keep the previous values. State the record does not re-assert is swept once a frame.
    pub(super) fn open_pass(&mut self, pass: RecordPass) {
        tracy::zone!("Recorder::open_pass");
        self.window.clock.begin_pass(pass);
        let input = &mut self.window.input;
        match pass {
            RecordPass::Warmup => {}
            RecordPass::First => input.clear_watches(),
            // It keeps what the first asked, but for the relayout it is, and the first's watches: an
            // app reads its input in the first alone, and what that pass watched must still wake the
            // window. Cost: a widget gone from the second keeps its watch for one more frame, which
            // at most asks one spare frame.
            RecordPass::Second => self.asks.relayout = false,
        }
        self.routes.clear();
        self.forest.pre_record();
        // The dispatch ahead of the record routed the first pass's keys.
        if pass != RecordPass::First {
            input.route_keys();
        }
        input.pre_record();
        self.window.host.window_requests.begin_pass();
        self.overlays.begin_pass();
        self.layout_reads.clear();
    }

    /// The layout of this pass stands: say the positions kept at the scale `kept_at` in its own, and
    /// ask a relayout where a read of the last one was stale.
    pub(super) fn note_arranged(&mut self, kept_at: f32) {
        let scale = self.window.display().scale_factor();
        if scale != kept_at {
            self.window.input.restate_scale(kept_at, scale);
        }
        if self.layout_reads.is_stale(&self.window.input.arranged) {
            self.asks.relayout = true;
        }
    }

    /// Which pass of its frame this record is; read it before work that must not replay.
    #[inline]
    pub const fn record_pass(&self) -> RecordPass {
        self.window.clock.record_pass()
    }

    // `peek_*` reads without declaring a wake. Plain reads and the event streams declare "wake me
    // when this changes"; forgetting that freezes pointer-derived paint, while forgetting a peek
    // only costs frames. Watches are cleared pre-record: re-call each active frame.

    /// Keep `shortcut` watched without reading it, for a menu item that shows a chord its parent
    /// reads outside the record. Duplicate watchers collapse.
    #[inline]
    pub(crate) fn watch_shortcut(&mut self, shortcut: impl Into<Shortcut>) {
        self.window.input.watch_shortcut(shortcut.into());
    }

    /// This frame's pointer events, of every class a reader watched last frame, and a watch of
    /// `wake`: an event of those classes, off-target too, is kept for the next frame and wakes it.
    /// Watches are cleared before each record pass, so a reader reads in every frame it wants
    /// events in. Gated like [`Self::keyboard_events`]: an overlay's scope empties it for the
    /// planes strictly below, since watches bypass hit-testing.
    #[inline]
    pub fn pointer_events(&mut self, wake: PointerWake) -> &[PointerEvent] {
        self.window.input.watch_pointer(wake);
        self.window.input.pointer_events_at(self.forest.cur_plane())
    }

    /// This frame's presses, in arrival order, and a watch of `wake`. A press reaches the stream
    /// when a widget is focused, or a reader watched its key, its chord or [`KeyboardWake::KEY`]
    /// in the pass before, so a reader with nothing focused passes `KEY`; a focused widget passes
    /// [`KeyboardWake::NONE`]. Gated like [`Self::pointer_events`].
    #[inline]
    pub fn keyboard_events(&mut self, wake: KeyboardWake) -> &[KeyPress] {
        self.window.input.watch_keyboard(wake);
        self.window
            .input
            .keyboard_events_at(self.forest.cur_plane())
    }

    /// `true` if `key` went down this frame, OS repeats included, whatever the modifiers, and the
    /// press was granted to this record position's scope. Outside every scope, a press no scope on
    /// the focus path claims: a focused button keeps its Enter from an app that declares no scope.
    ///
    /// A key reads in the pointer's words, pressed, [held](Self::key_held) and
    /// [released](Self::key_released), each whatever the modifiers, as Dear ImGui's
    /// `IsKeyPressed`, `IsKeyDown` and `IsKeyReleased` and egui's `key_pressed`, `key_down` and
    /// `key_released` read; a chord, whose modifiers match exactly, is a
    /// [shortcut](Self::shortcut_pressed). A press is routed; held and released are facts of the
    /// keyboard, as [`Self::modifiers`] is. Each watches its key, so an off-focus press or release
    /// wakes a frame.
    #[inline]
    pub fn key_pressed(&mut self, key: Key) -> bool {
        let reader = self.key_reader();
        self.window.input.key_pressed_at(reader, key)
    }

    /// `true` if `key` is down now, whatever the modifiers: from its press to its release, or to
    /// the surface losing the keyboard. Not routed.
    #[inline]
    pub fn key_held(&mut self, key: Key) -> bool {
        self.window.input.key_held(key)
    }

    /// `true` if `key` came up this frame, or was held when the surface lost the keyboard. A tap
    /// whose press and release share a frame reads pressed and released, not held. Not routed.
    #[inline]
    pub fn key_released(&mut self, key: Key) -> bool {
        self.window.input.key_released(key)
    }

    /// `true` if a press this frame matches `shortcut`, its modifiers exactly, and was granted to
    /// this record position's scope, as [`Self::key_pressed`] routes it.
    ///
    /// The read also watches the chord, so an off-focus press of it wakes the next frame. A read
    /// skipped behind a chord that fired, as the right side of `a || b` is, still watches.
    #[inline]
    pub fn shortcut_pressed(&mut self, shortcut: impl Into<Shortcut>) -> bool {
        let reader = self.key_reader();
        self.window
            .input
            .shortcut_pressed_at(reader, shortcut.into())
    }

    /// [`Self::key_pressed`] read as `reader` rather than the record position.
    #[inline]
    pub(crate) fn key_pressed_as(&mut self, reader: WidgetId, key: Key) -> bool {
        let reader = self.key_reader_as(reader);
        self.window.input.key_pressed_at(reader, key)
    }

    /// [`Self::shortcut_pressed`] read inside `reader`, as the scope around it, rather than at the
    /// record position: for a read made outside the node whose scope it speaks for.
    #[inline]
    pub(crate) fn shortcut_pressed_as(
        &mut self,
        reader: WidgetId,
        shortcut: impl Into<Shortcut>,
    ) -> bool {
        let reader = self.key_reader_as(reader);
        self.window
            .input
            .shortcut_pressed_at(reader, shortcut.into())
    }

    /// How many presses this frame match `shortcut`, OS repeats among them, read as
    /// [`Self::shortcut_pressed_as`] reads one.
    #[inline]
    pub(crate) fn shortcut_presses_as(
        &mut self,
        reader: WidgetId,
        shortcut: impl Into<Shortcut>,
    ) -> u32 {
        let reader = self.key_reader_as(reader);
        self.window
            .input
            .shortcut_presses_at(reader, shortcut.into())
    }

    /// Whether a press this frame matches `shortcut` and was granted to the scope `owner` itself:
    /// for an overlay that acts on the key, which one with no scope yet, as on the frame it opens,
    /// must not read as the content around it. Watches the chord, as [`Self::shortcut_pressed`]
    /// does.
    pub(crate) fn shortcut_granted_to(
        &mut self,
        owner: WidgetId,
        shortcut: impl Into<Shortcut>,
    ) -> bool {
        self.window
            .input
            .shortcut_granted_to(owner, shortcut.into())
    }

    /// Have `behavior` take the input of the widget `id` until the next record.
    pub(crate) fn behave<B: Behavior>(&mut self, id: WidgetId, behavior: B) {
        self.routes.behave(id, behavior);
    }

    /// Have a strike of `keys` click the widget `id` while the focus is in it, where its scope is
    /// granted the press.
    pub(crate) fn activate_on(&mut self, keys: KeyFilter, id: WidgetId) {
        let reader = self.key_reader_as(id);
        self.routes
            .push(On::Key(KeyMatch::Strike(keys, id), reader), Then::Click(id));
    }

    /// Have `shortcut` click the widget `id`, heard where the record stands.
    pub(crate) fn click_on(&mut self, shortcut: Shortcut, id: WidgetId) {
        self.watch_shortcut(shortcut);
        let on = KeyMatch::Shortcut(shortcut, OpenEdit::Commit);
        let reader = self.key_reader();
        self.routes.push(On::Key(on, reader), Then::Click(id));
    }

    /// A key activated the focused control `response` answers for: it reads as a click, and the
    /// control's focus ring shows. The one way a key activates a control.
    pub(crate) fn activate_by_key(&mut self, response: &mut Response) {
        response.activate();
        self.window.input.acted_by_key();
    }

    /// `Input::class_struck_at` read inside `reader`, as [`Self::shortcut_pressed_as`] is.
    #[inline]
    pub(crate) fn class_struck_as(&mut self, reader: WidgetId, class: KeyClass) -> bool {
        let reader = self.key_reader_as(reader);
        self.window.input.class_struck_at(reader, class)
    }

    pub(super) fn key_reader(&self) -> KeyReader {
        KeyReader {
            plane: self.forest.cur_plane(),
            parent: self.forest.cur_parent_id(),
        }
    }

    fn key_reader_as(&self, reader: WidgetId) -> KeyReader {
        KeyReader {
            plane: self.forest.cur_plane(),
            parent: Some(reader),
        }
    }

    /// Re-record this frame after measure, once at most (roughly a 2x frame); prefer a layout
    /// driver. A widget's first record has no rect, so what reads it takes this pass, as egui's
    /// `Grid` takes through `request_discard`. Asked in the frame's second pass, it asks for the next
    /// frame. An app that asks in every pass has a relayout loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says.
    ///
    /// # Panics
    ///
    /// Panics outside a record pass.
    #[track_caller]
    pub fn request_relayout(&mut self) {
        // A pass opens with no asks, so a call outside a record would be dropped silently.
        assert!(
            self.forest.is_recording(),
            "Recorder::request_relayout outside a record pass: it re-runs *this* \
             frame's record, so there is nothing for it to retry",
        );
        self.asks.relayout = true;
    }

    /// Record this frame again if `hold`'s offset does not rest where it is in this frame's layout.
    pub(crate) fn hold_scroll(&mut self, hold: ScrollHold) {
        self.layout_reads.hold_scroll(hold);
    }

    /// Record this frame again if its layout moves `trigger`, whose [`Response`] an overlay hangs
    /// from. A rect that is not the one `trigger` has now came from elsewhere, and no layout makes
    /// it true.
    pub(crate) fn hold_anchor(&mut self, trigger: WidgetId, rect: Option<Rect>) {
        if self.window.input.arranged.cascade.screen_rect(trigger) == rect {
            self.hold_widget(trigger);
        }
    }

    /// Whether `fit`'s content overflows its room; this frame records again if its layout answers
    /// otherwise.
    pub(crate) fn hold_fit(&mut self, fit: RowFit) -> bool {
        let overflows = fit.overflows(&self.window.input.arranged);
        self.layout_reads.fit(fit, overflows);
        overflows
    }

    /// Record this frame again if its layout moves `widget`, which an overlay hangs from.
    pub(crate) fn hold_widget(&mut self, widget: WidgetId) {
        let rect = self.window.input.arranged.cascade.screen_rect(widget);
        self.layout_reads.anchor(widget, rect);
    }

    /// Request the mouse cursor for this frame. Last writer wins; reset to
    /// [`CursorIcon::Default`] each record pass. Ignored headless.
    #[inline]
    pub const fn request_cursor(&mut self, cursor: CursorIcon) {
        self.window.host.window_requests.cursor = cursor;
    }

    /// Ask the host for another frame after this one. Cleared at the top of every `frame`. An app
    /// that asks in every frame though nothing changes has an idle loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says.
    #[track_caller]
    pub const fn request_repaint(&mut self) {
        self.asks.ask_next(FrameCause::Asked(Location::caller()));
    }

    /// Ask for an image of this frame, or between frames of the next that paints: the whole window
    /// for `None`, else `region` in logical pixels, clamped to the window that frame paints, and
    /// get the id to read the image by. The image arrives through [`Window::screenshot_taken`] in a
    /// frame after the device finishes the copy; on an [`OffscreenHost`](crate::OffscreenHost),
    /// [`wait_for_gpu`](crate::OffscreenHost::wait_for_gpu) and then one frame lands it. A frame
    /// paints in full when it asks. Asking a region again before a frame painted it, as a replayed
    /// record pass does, returns the same id.
    ///
    /// # Errors
    ///
    /// [`ScreenshotError::EmptyRegion`] for an empty region, or one wholly outside the window,
    /// and [`ScreenshotError::Full`] while the window owes eight images already; no image lands
    /// for either. An ask whose region lies outside the window of the frame that paints it, as one
    /// the window shrank past, lands nothing either.
    ///
    /// # Panics
    ///
    /// Panics if `region` is not finite: its corner and its size are *offsets*. A negative size is
    /// an empty region. The frame that takes the image panics where its pixels, 4 bytes each, pass
    /// the device's `max_buffer_size`, which
    /// [`DeviceRequirements::limits`](crate::DeviceRequirements) takes from the adapter.
    #[track_caller]
    pub fn request_screenshot(
        &mut self,
        region: Option<Rect>,
    ) -> Result<ScreenshotId, ScreenshotError> {
        let window = self.window.display().logical_rect();
        let id = self.window.host.screenshots.ask(region, window)?;
        self.asks.ask_next(FrameCause::Driven);
        Ok(id)
    }

    /// Ask for a frame at `now + after` that runs the app, though nothing else asks one. The
    /// soonest ask holds, and only until a frame runs the app, for whatever cause: ask in each
    /// record that still needs the wake. A poll that asks for 100 ms in every record then wakes
    /// 100 ms after the last one. One shorter than a refresh asks for the next frame, as
    /// [`Self::request_repaint`] does.
    #[track_caller]
    pub fn request_repaint_after(&mut self, after: Duration) {
        let clock = &self.window.clock;
        let refresh = frame_pacing::refresh_interval(clock.display().refresh_millihertz);
        self.asks.ask_after(RecordWake {
            at: clock.time().saturating_add(after),
            cause: if after < refresh {
                FrameCause::Asked(Location::caller())
            } else {
                FrameCause::Driven
            },
        });
    }

    /// Open a top-level OS window addressed by `token`, unique among live windows. Deferred to the
    /// host after this frame, which applies every window's opens and closes in call order, the
    /// last call per token winning: a later `config` replaces an earlier one, a later
    /// [`Self::close_window`] cancels the open, and an open after a close of a live window
    /// recreates it. An open of a live `token` is ignored with a warning. A window the platform or
    /// GPU cannot open is logged and stays closed, so [`Window::is_window_open`] answers `false`. A
    /// [`Harness`](crate::Harness) records the command in its `window_commands` and answers `true`
    /// from the next frame on, though it runs no frame of that window; an
    /// [`OffscreenHost`](crate::OffscreenHost) records the command alone.
    ///
    /// # Panics
    ///
    /// Panics unless each size `config` holds is positive on both axes, as
    /// [`WindowConfig::with_inner_size`] asks.
    #[track_caller]
    pub fn open_window(&mut self, token: WindowToken, config: WindowConfig) {
        config.validate();
        self.window
            .host
            .window_requests
            .commands
            .open(token, config);
    }

    /// Request that the window addressed by `token` close, deferred and ordered like
    /// [`Self::open_window`]. No-op for an unknown `token`.
    #[inline]
    pub fn close_window(&mut self, token: WindowToken) {
        self.window.host.window_requests.commands.close(token);
    }

    /// Ask the window addressed by `token` to close, as its title bar's button does: its next frame
    /// reads [`Window::close_requested`], and it closes unless its app calls [`Self::keep_open`]. For
    /// a command of the app's own, as `Ctrl+Q`, that must not close over unsaved work; one that
    /// quits asks each window. Deferred and ordered like [`Self::open_window`]; a
    /// [`Self::close_window`] of `token` stands over it. No-op for an unknown `token`, and in the
    /// frame where `token`'s own window reads [`Window::close_requested`], which answers it. A
    /// [`Harness`](crate::Harness) asks its own window, and an
    /// [`OffscreenHost`](crate::OffscreenHost) records the command alone.
    #[inline]
    pub fn request_close(&mut self, token: WindowToken) {
        self.window
            .host
            .window_requests
            .commands
            .request_close(token);
    }

    /// Veto the auto-close pending from [`Window::close_requested`]. A window the person is not in
    /// comes to the front, or asks for attention under Wayland, so what the app asks in it is seen,
    /// and the end of the session waits, as far as the system lets an app hold it.
    #[inline]
    pub const fn keep_open(&mut self) {
        self.window.host.window_requests.close_vetoed = true;
    }

    /// Attach `shape` to the active node, covered by `paint`: each shape takes the paints its
    /// pipeline draws, listed as [`PaintedBy`]'s implementors. Direct text counts toward layout
    /// only on a leaf; container-owned text is an overlay shaped against the container's padded
    /// width. The added shape, `None` where the pair paints nothing, can still be animated at paint
    /// time ([`AddedShape::animate`]).
    ///
    /// The shape checks `paint` and records into the node, or drops it where it paints nothing: a
    /// transparent paint, a rect of no size that casts no shadow, empty text.
    ///
    /// # Panics
    ///
    /// When `paint` holds a value outside its kind, as [`Paint`](crate::Paint) lists, or draws
    /// what the shape's pipeline cannot, as [`PaintedBy`] lists; when a text's font size or line
    /// height is not a [length](crate::widget::domain::is_length); when it is an
    /// [`EffectPaint`](crate::EffectPaint) whose effect is not loaded, or loaded with other
    /// parameters or kind; while power is reduced, the same for the alternative it paints instead.
    ///
    /// ```
    /// # use palantir::{PaintAnimation, PaintCurve, PaintRepeat, Shape};
    /// # use palantir::{Rect, RgbaF32, Ui};
    /// # use std::time::Duration;
    /// # fn demo<A>(ui: &mut Ui<A>) {
    /// let rect = Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0));
    /// if let Some(shape) = ui.add_shape(rect, RgbaF32::WHITE) {
    ///     shape.animate(
    ///         PaintAnimation::alpha(0.4, 1.0)
    ///             .with_period(Duration::from_secs(2))
    ///             .with_curve(PaintCurve::SINE),
    ///     );
    /// }
    /// # }
    /// ```
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a shape and a paint are builder values, taken by value as a builder is; the draw borrows them for the call"
    )]
    pub fn add_shape<S: PaintedBy<P>, P>(&mut self, shape: S, paint: P) -> Option<AddedShape<'_>> {
        let paint = S::prepare(paint);
        shape.check(&paint);
        let draw = shape.draw(&paint);
        let reads_time = draw.reads_time();
        let resolve = Resolve {
            effects: self.window.resources.effects(),
            reductions: self.window.look.preferences.reductions,
            material_fallback: self.theme().material_fallback,
        };
        let slot = self.forest.add_draw(draw, resolve)?;
        Some(AddedShape::new(self, slot, reads_time))
    }

    /// A handle on the host's clipboard, shared by every window of that host. A clone, since a
    /// widget reads it inside a keyboard walk already holding `&mut Ui`.
    ///
    /// Backed by the OS clipboard plus a copy kept in this process of a write it refused.
    /// [`WinitHost`](crate::WinitHost) uses the OS clipboard;
    /// [`OffscreenHost`](crate::OffscreenHost) only when asked via
    /// [`OffscreenHostBuilder::system_clipboard`](crate::OffscreenHostBuilder::system_clipboard).
    /// Without the `system-clipboard` feature only the in-process buffer exists.
    #[inline]
    pub fn clipboard(&self) -> Clipboard {
        self.window.resources.clipboard().clone()
    }

    /// Record `view`: refresh its row in the window's `GpuViews` and append an image shape
    /// carrying the row's target and `epoch` to the active node.
    pub(crate) fn gpu_view(&mut self, view: RecordedView) {
        let frame = self.window.clock.render_frame_idx();
        let target = self.window.memory.gpu_views.record(view, frame);
        self.forest.add_gpu_view(target.id, target.epoch);
    }

    /// Format `args` into the record-pass text storage and return an arena-backed
    /// [`InternedStr`]. Usually reached through [`fmt!`](crate::fmt).
    ///
    /// Valid only for the pass that minted it, in this window; holding it into a later pass or
    /// another window panics.
    #[must_use]
    #[inline]
    pub fn fmt(&mut self, args: fmt::Arguments<'_>) -> InternedStr {
        self.forest.record_store.text.intern_fmt(args)
    }

    /// Normalize borrowed, owned or interned text into an [`InternedStr`].
    ///
    /// # Panics
    ///
    /// When `text` was interned by an earlier pass or another window.
    #[must_use]
    #[track_caller]
    pub fn intern<'a>(&mut self, text: impl Into<TextInput<'a>>) -> InternedStr {
        self.forest.record_store.text.intern(text.into())
    }

    /// The characters of `text`, a handle this pass interned. The borrow holds `self`; copy to a
    /// scratch `String` first if you also need `&mut Ui`.
    ///
    /// # Panics
    ///
    /// Panics when `text` was interned by an earlier pass or another window.
    #[must_use]
    #[track_caller]
    pub fn text(&self, text: InternedStr) -> &str {
        self.forest.record_store.text.text(text)
    }

    /// The overlay bodies recording now.
    pub(crate) const fn overlays(&mut self) -> &mut OverlayStack {
        &mut self.overlays
    }

    /// Close the innermost overlay recording now: the [`Popup`](crate::Popup),
    /// [`Modal`](crate::Modal) or menu whose body this call runs in, which reports
    /// [`OverlayClose::Requested`](crate::OverlayClose::Requested) this frame. A dialog's button
    /// and an activated [`MenuItem`](crate::MenuItem) close their overlay so, as egui's
    /// `Ui::close` closes the innermost closable container
    /// (<https://docs.rs/egui/latest/egui/struct.Ui.html#method.close>). A no-op outside every
    /// overlay, where a row shown in the main tree has nothing to close. Refused: a close handle
    /// passed into each body, a second route to the same close.
    #[inline]
    #[track_caller]
    pub fn close_overlay(&mut self) {
        self.overlays.close_innermost();
        // Its click may have met a row, which asks for no second pass; this one drops the overlay.
        self.request_relayout();
    }

    /// Withdraw an [`input_scope`](crate::Configure::input_scope) this pass recorded.
    /// Holds through the end of the next frame; the current pass is unaffected, since
    /// scope paths resolve at pass start against a one-frame-old cascade.
    #[inline]
    pub fn withdraw_input_scope(&mut self, id: WidgetId) {
        self.window.input.withdraw_input_scope(id);
    }

    /// Take back a [`Self::withdraw_input_scope`] of `id` this frame, for an overlay that closed and
    /// opened again in it. Refused: every claim taking it back, as an app that settles a close after
    /// its record shows the overlay in the frame's second pass too, and the claim it left would
    /// swallow the next frame's input.
    pub(crate) fn reclaim_input_scope(&mut self, id: WidgetId) {
        self.window.input.reclaim_input_scope(id);
    }

    /// Resolve a widget's identity recipe against the open parent into its record
    /// id. [`Widget::resolve`] is the one caller.
    ///
    /// [`Widget::resolve`]: crate::widget::Widget::resolve
    #[inline]
    pub(crate) fn resolve_ident(&mut self, recipe: IdRecipe) -> ResolvedId {
        self.forest.widget_id(recipe)
    }

    /// Open `node` under `resolved`, painting `chrome` and, for keyboard-sourced
    /// focus, the theme's focus ring. Pairs with [`Self::close_node`]. Widget code
    /// calls `Widget::record`, never this.
    #[inline]
    #[track_caller]
    pub(crate) fn open_node(&mut self, resolved: ResolvedId, node: &Node, chrome: Option<&Chrome>) {
        let ring = if self.window.input.focus() == Some(resolved.id())
            && self.window.input.focus_visible()
        {
            self.theme().focus_ring.lowered()
        } else {
            LoweredRing::NONE
        };
        self.forest
            .open_node(resolved, node, NodeChrome { chrome, ring });
    }

    #[inline]
    pub(crate) fn close_node(&mut self) {
        self.forest.close_node();
    }

    /// Intern a grid's track definition into the current layer. Called by [`Widget::grid_tracks`].
    ///
    /// [`Widget::grid_tracks`]: crate::widget::Widget::grid_tracks
    #[inline]
    pub(crate) fn push_grid_def(&mut self, rows: &[Track], cols: &[Track]) -> GridDefId {
        self.forest.push_grid_def(rows, cols)
    }

    /// Intern a bar overlay's definition into the current layer. Called by
    /// [`Widget::scrollbar_def`].
    ///
    /// [`Widget::scrollbar_def`]: crate::widget::Widget::scrollbar_def
    #[inline]
    pub(crate) fn push_scrollbars_def(&mut self, def: ScrollbarsDef) -> ScrollbarsDefId {
        self.forest.push_scrollbars_def(def)
    }

    /// The [`Response`] of the widget `id`, probed now. `rect` and `disabled` are last frame's;
    /// interaction fields are computed against this frame's input, so read it during record. The
    /// widget's own `NodeFlags::is_disabled` is folded in by `Widget::response`.
    pub fn response_for(&self, id: WidgetId) -> Response {
        let mut response = self.window.input.response(id, self.newest_pos());
        // The cascade lags a frame; fold in this frame's ancestor-disabled so a newly disabled
        // subtree paints disabled at once.
        response.merge_disabled(self.forest.inherited().disabled);
        response
    }

    /// The size the last layout gave the widget `id`, for content drawn from it, as a background or
    /// a layout that turns narrow; `None` before the first and once the widget is gone. Where this
    /// frame's layout answers otherwise, the frame records again with the new size, so what is drawn
    /// fits in the same frame. A size read from [`Response::layout_rect`] is the last frame's and asks for nothing.
    ///
    /// Content that gives the widget another size each time has a relayout loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says: keep the widget's size apart from what is drawn for
    /// it.
    ///
    /// ```
    /// # use palantir::{Configure, Panel, Sizing, Text, Ui, WidgetId};
    /// # fn record<A>(ui: &mut Ui<A>) {
    /// let pane = WidgetId::from_hash("pane");
    /// let narrow = ui.tracked_size(pane).is_some_and(|size| size.w < 300.0);
    /// Panel::vstack().id(pane).size(Sizing::FILL).show(ui, |ui| {
    ///     Text::new(if narrow { "Go" } else { "Go to the next page" }).show(ui);
    /// });
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// Panics outside a record pass, which has no frame to record again.
    #[track_caller]
    pub fn tracked_size(&mut self, id: WidgetId) -> Option<Size> {
        assert!(
            self.forest.is_recording(),
            "Recorder::tracked_size outside a record pass: no frame records again for it"
        );
        let size = self.window.input.arranged.size(id);
        self.layout_reads.size(id, size);
        size
    }

    /// [`Self::response_for`] of an overlay's barrier, whose interaction a disabled overlay keeps:
    /// disabling takes what the body does, not the way out of it.
    pub(crate) fn barrier_response(&self, id: WidgetId) -> Response {
        self.window.input.response(id, self.newest_pos())
    }

    /// Say that this pass drew something to the center of the widget `id`, taken to stand `center` from
    /// the corner of the widget `within`: a wire to a port of a node. Where this frame's layout puts it
    /// elsewhere, the frame records again, so the wire is on its port in the frame the port moves.
    /// `None` is a place not known yet, which any layout of the widget answers. `within` is what the
    /// place moves with, as a dragged node carries its ports and nothing records twice; the widget
    /// itself tracks its size. The place is the caller's to keep, for a node that is out of view and
    /// not recorded too: ask only about a widget this pass records.
    ///
    /// ```
    /// # use palantir::WidgetId;
    /// # use palantir::glam::Vec2;
    /// # use palantir::widget::Recorder;
    /// # fn record(ui: &mut Recorder, node: WidgetId, port: WidgetId, kept: Option<Vec2>) {
    /// let center = |id| ui.layout_rect(id).map(|rect| rect.center());
    /// let corner = ui.layout_rect(node).map(|rect| rect.min);
    /// let at = center(port).zip(corner).map(|(at, corner)| at - corner).or(kept);
    /// ui.expect_center(port, node, at);
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// Panics outside a record pass, which has no frame to record again.
    #[track_caller]
    pub fn expect_center(&mut self, id: WidgetId, within: WidgetId, center: Option<Vec2>) {
        assert!(
            self.forest.is_recording(),
            "Recorder::expect_center outside a record pass: no frame records again for it"
        );
        self.layout_reads.center(id, within, center);
    }

    /// Where this pass resolved its newest id, which a read of a widget most often follows.
    const fn newest_pos(&self) -> usize {
        self.forest.ids.resolved_count().wrapping_sub(1)
    }

    /// What the next node recorded inherits: whether the scope around it is disabled or invisible.
    pub(crate) fn recording_inherited(&self) -> Inherited {
        self.forest.inherited()
    }

    /// Store `value` as `id`'s row of `S`, in place of any it had: for a row that holds a value
    /// only while something is under way, so the map, not an `Option` in the row, says when there
    /// is none.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body.
    #[track_caller]
    pub fn set_state<S: 'static>(&mut self, id: WidgetId, value: S) {
        self.window.memory.state.set(id, value);
    }

    /// Drop `id`'s row of `S`, returning its value; `None` when it has none.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body.
    #[track_caller]
    pub fn remove_state<S: 'static>(&mut self, id: WidgetId) -> Option<S> {
        self.window.memory.state.remove::<S>(id)
    }

    /// Store `value` as the one `S`, in place of any; sugar over [`Self::set_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Self::with_singleton`] body.
    #[track_caller]
    pub fn set_singleton<S: 'static>(&mut self, value: S) {
        self.set_state(window::singleton_id::<S>(), value);
    }

    /// Drop the one `S`, returning it; sugar over [`Self::remove_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Self::with_singleton`] body.
    #[track_caller]
    pub fn remove_singleton<S: 'static>(&mut self) -> Option<S> {
        self.remove_state::<S>(window::singleton_id::<S>())
    }

    /// Advance the animation row `request` names toward its target and return the current value,
    /// and whether the motion is at rest there. [`AnimationSpec::SNAP`] lands on the target now,
    /// settled, and requests no repaint, as every spec of a decorative request does with motion
    /// reduced and under reduced power where motion follows the system
    /// ([`AnimationRequest::with_motion`](crate::AnimationRequest::with_motion)), and every spec on
    /// the first frame after the window was hidden.
    ///
    /// # Panics
    ///
    /// When a target to animate toward is not finite, which would never settle; one landed on at
    /// once is not checked.
    // Keep the snap's return in the widget's block so a static theme does not pay an outlined
    // call plus a large `Animated<V>` return-slot handoff.
    #[inline(always)]
    #[track_caller]
    pub fn animate<V: Animatable>(
        &mut self,
        request: AnimationRequest<V>,
        spec: AnimationSpec,
    ) -> Animated<V> {
        let mut request = request;
        let settled = self.animate_in_place(&mut request, spec);
        Animated {
            value: request.target,
            settled,
        }
    }

    /// [`Self::animate`] into `request.target`, returning whether the motion is at rest; a look
    /// worn each frame moves through no copies (`docs/PERF.md`, "A look animates in place").
    #[track_caller]
    pub(crate) fn animate_in_place<V: Animatable>(
        &mut self,
        request: &mut AnimationRequest<V>,
        spec: AnimationSpec,
    ) -> bool {
        let spec = if self
            .window
            .look
            .motion_snaps(request.motion, &self.window.clock)
        {
            AnimationSpec::SNAP
        } else {
            spec
        };
        let clock = AnimationClock {
            dt: self.window.clock.dt(),
            stamp: self.pass_stamp(),
        };
        let settled = self.window.memory.animation.animate(request, spec, clock);
        if !settled {
            self.asks.ask_next(FrameCause::Driven);
        }
        settled
    }

    /// Whether the keys of this pass are the widget `id`'s to read: focus is within it, and was as
    /// the pass opened. What gates each read of a focused widget's keys.
    #[inline]
    pub(crate) fn holds_keys(&self, id: WidgetId) -> bool {
        self.window.input.holds_keys(id)
    }

    /// True when the pointer's hover target is `ancestor` or in its subtree. Occlusion-aware,
    /// empty while another widget holds a press of any button, as
    /// [`Response::hovered`](crate::Response::hovered) reads. A change of it asks for a frame,
    /// also one that a layout made by moving what lies under a still pointer.
    #[inline]
    pub fn is_hover_within(&self, ancestor: WidgetId) -> bool {
        self.window.input.is_hover_within(ancestor)
    }

    /// The topmost widget that senses the pointer where it is, a held press or not: what a carried
    /// item drops on. In a drag a [hover](Self::is_hover_within) stays with the widget that holds
    /// the press, so this alone says what lies under the pointer; a target found by its rect ignores
    /// what lies on top. A disabled widget is one too, as it covers what is behind it; one that senses
    /// nothing is passed through, so a carried item's own ghost senses nothing. A change of it asks for a frame, as a change of the hover does.
    #[inline]
    pub const fn drop_target(&self) -> Option<WidgetId> {
        self.window.input.drop_target()
    }

    /// True when the [drop target](Self::drop_target) is `ancestor` or in its subtree: a carried
    /// item let go now drops on it or on something inside it.
    #[inline]
    pub fn is_drop_within(&self, ancestor: WidgetId) -> bool {
        self.window.input.is_drop_within(ancestor)
    }

    /// The last frame's interactive widgets, in paint order, into `out`. Read them between frames.
    ///
    /// # Panics
    ///
    /// Panics inside a record pass, which has cleared the last frame's widgets.
    #[track_caller]
    pub fn inspect(&self, out: &mut Vec<InspectedWidget>) {
        assert!(
            !self.forest.is_recording(),
            "Recorder::inspect inside a record pass: the last frame's widgets are gone, read them \
             between frames",
        );
        InspectedWidget::collect(&self.forest, &self.window.input.arranged.cascade, out);
    }

    /// Shape `run` and return its geometry (caret positions, click-to-offset, selection rects).
    ///
    /// # Panics
    ///
    /// Unless the run's font size and line height are each a
    /// [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "an overlapping second probe is a compile error, not a runtime panic: the probe \
                  holds the shaper's exclusive lease"
    )]
    pub fn probe_text<'a>(&'a mut self, run: TextRun<'a>) -> TextProbe<'a> {
        run.font.validate();
        self.window.resources.text().layout(&run)
    }

    /// Every edge the pointer produced this frame, widget by widget: the collation counterpart to
    /// [`Self::response_for`]'s polling. Edges, not levels (see
    /// [`PointerEdge`](crate::PointerEdge)). Read during record.
    ///
    /// A disabled widget, itself or by an ancestor as the last cascade holds it, has no edges.
    #[inline]
    pub fn pointer_actions(&self) -> impl Iterator<Item = PointerAction> + '_ {
        self.window.input.pointer_actions()
    }

    /// Move keyboard focus to `id` now, bypassing [`FocusPolicy`](crate::FocusPolicy). Key-class routing moves next
    /// record pass, so a widget that blurs on Escape does not also hand it to the overlay around
    /// it. A widget that cannot take focus (not focusable, disabled or hidden) loses it as the
    /// frame ends. The focus ring keeps its state: shown after a key moved the focus, hidden after a
    /// press.
    #[inline]
    pub const fn set_focus(&mut self, id: WidgetId) {
        self.window.input.set_focus(id);
    }

    /// Move the focus to `id` where the last frame held no widget by it.
    pub(crate) fn focus_if_new(&mut self, id: WidgetId) {
        if !self.forest.ids.was_shown(id) {
            self.window.input.set_focus(id);
        }
    }

    /// Leave nothing focused; same routing lag as [`Self::set_focus`].
    #[inline]
    pub const fn clear_focus(&mut self) {
        self.window.input.clear_focus();
    }

    /// Ask for IME text for the widget `id` this frame, with `caret` the rect beside which the
    /// platform places its candidate list, in logical px from the origin of the widget's
    /// [layout rect](Response::layout_rect). The frame's own layout places it, so the list follows a
    /// widget that moves in the same frame. A level asked for every frame it is wanted; a frame with
    /// no call, or that does not record `id`, turns IME off.
    ///
    /// # Panics
    ///
    /// Panics unless every component of `caret` is an [offset](crate::widget::domain::is_offset).
    #[inline]
    #[track_caller]
    pub const fn request_ime_area(&mut self, id: WidgetId, caret: Rect) {
        caret.validate();
        self.window.host.window_requests.ime = Some(ImeRequest { owner: id, caret });
    }

    /// The input method's uncommitted text, for the focused widget to draw at its caret: what its
    /// commit types, so without control characters.
    #[inline]
    pub fn ime_preedit(&self) -> Option<ImePreedit<'_>> {
        self.window.input.ime_preedit()
    }

    /// Move focus to the first Tab stop under `ancestor`, as a popup opened from the keyboard
    /// does. Takes effect at the end of this frame; focus returns to the previous holder when
    /// `ancestor` leaves the tree.
    #[inline]
    pub const fn focus_first_within(&mut self, ancestor: WidgetId) {
        self.set_focus_within(ancestor, TabEnd::First);
    }

    /// Move focus at the end of this frame to the Tab stop at `end` under `ancestor`: the first, as
    /// [`Self::focus_first_within`] does, or the last, as a list End opens lands on its last row.
    pub const fn set_focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.window.input.set_focus_within(ancestor, end);
    }

    /// [`Self::set_focus_within`] for a key a widget read as a move of focus: the ring shows.
    pub(crate) const fn enter_focus_by_key(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.window.input.enter_focus_by_key(ancestor, end);
    }

    /// [`Self::set_focus`] for a key a widget read as a move of focus: the ring shows.
    pub(crate) const fn move_focus_by_key(&mut self, id: WidgetId) {
        self.window.input.move_focus_by_key(id);
    }

    /// Pointer position in logical pixels (surface space), or `None` off-surface. `&mut` because
    /// reading auto-asserts a [`PointerWake::MOVE`] watch so pointer-derived paint keeps
    /// repainting. For hover styling prefer [`Self::is_hover_within`].
    #[inline]
    pub const fn pointer_pos(&mut self) -> Option<Vec2> {
        self.window.input.pointer_pos()
    }

    /// Currently held modifier keys. Auto-watches [`KeyboardWake::MODIFIER`]; when gated on
    /// something that already woke the frame, use [`Self::peek_modifiers`].
    #[inline]
    pub const fn modifiers(&mut self) -> Modifiers {
        self.window.input.modifiers()
    }

    /// [`Self::pointer_pos`] without the [`PointerWake::MOVE`] watch. Right only when another
    /// event guarantees the frame; stale for continuously derived paint.
    #[inline]
    pub const fn peek_pointer_pos(&self) -> Option<Vec2> {
        self.window.input.peek_pointer_pos()
    }

    /// [`Self::modifiers`] without the [`KeyboardWake::MODIFIER`] watch. Use the watched read when
    /// a bare modifier press must repaint on its own.
    #[inline]
    pub const fn peek_modifiers(&self) -> Modifiers {
        self.window.input.peek_modifiers()
    }

    /// Set the record gate's input signal. [`InputPolicy::OnDelta`] skips inert
    /// pointer moves; [`InputPolicy::Always`] sees every event.
    #[inline]
    pub const fn set_input_policy(&mut self, p: InputPolicy) {
        self.window.input.set_input_policy(p);
    }
}

/// A record in progress whose calls hand the record on to a body: a [`Recorder`], or the [`Ui`] of an
/// app, so the body gets back the type it was called on and an app's rows still name its action.
/// Every other method is on `Recorder` alone, which `Ui` derefs to. Sealed.
pub trait Recording: sealed::Sealed + Sized {
    /// The record itself, without the app's action: what a widget that runs no body takes.
    fn recorder(&mut self) -> &mut Recorder;

    /// Open a side layer that paints above `Main`, escapes ancestor clip and hit-tests on top.
    /// Configure on the returned [`LayerScope`] and finish with [`LayerScope::show`].
    ///
    /// Called inside another layer's body, the new one paints and hit-tests above the one it
    /// opened from, whatever their ranks: a [`Layer::Popup`] opened in a [`Layer::Modal`] dialog
    /// sits over the dialog. Focus rules read the layer it asked for, so a dropdown in a dialog
    /// still traps Tab as a popup does.
    ///
    /// # Panics
    ///
    /// For [`Layer::Main`], which is no overlay: a scope there would record as ordinary content
    /// and drop its placement.
    #[inline]
    #[track_caller]
    fn layer(&mut self, layer: Layer) -> LayerScope<'_, Self> {
        assert!(layer != Layer::Main, "{}", Layer::MAIN_IS_NO_OVERLAY);
        LayerScope::new(self, layer)
    }

    /// Lend the cross-frame state row for `id` to `body` alongside the `Ui`, `S::default()` on
    /// first use.
    ///
    /// ```
    /// # use palantir::{Button, Configure, Recording, Text, Ui, WidgetId};
    /// # #[derive(Default)]
    /// # struct Page { clicks: u32, note: String }
    /// # fn demo<A>(ui: &mut Ui<A>, page_id: WidgetId) {
    /// ui.with_state::<Page, _>(page_id, |ui, page| {
    ///     if Button::new().label("click").show(ui).clicked() {
    ///         page.clicks += 1;
    ///     }
    ///     Text::new(&page.note).show(ui);
    /// });
    /// # }
    /// ```
    ///
    /// A row is dropped after a frame that recorded `id` is followed by one that does not; a row
    /// under an id no node records lives as long as the `Ui`.
    ///
    /// # Panics
    ///
    /// While the row is lent already: inside `body`, the same `(id, S)` is `body`'s `&mut S`, and a
    /// second lend or a [`Window::state`] read of it panics, as `RefCell::borrow_mut` does.
    #[track_caller]
    fn with_state<S: Default + 'static, R>(
        &mut self,
        id: WidgetId,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        self.with_state_or_insert_with(id, |_| S::default(), body)
    }

    /// [`Self::with_state`] for a row a new `id` builds with `init`, which takes the `Ui`, so the
    /// row holds the value rather than an `Option` of it; named as std's `Entry::or_insert_with`.
    /// `init` runs only for a new row.
    ///
    /// # Panics
    ///
    /// As [`Self::with_state`].
    #[track_caller]
    fn with_state_or_insert_with<S: 'static, R>(
        &mut self,
        id: WidgetId,
        init: impl FnOnce(&mut Self) -> S,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        let mut value = match self.recorder().window.memory.state.lend::<S>(id) {
            Some(value) => value,
            None => init(self),
        };
        let out = body(self, &mut value);
        // Re-probed: `body` may have inserted rows of the same `S`, reallocating the store.
        self.recorder().window.memory.state.put(id, value);
        out
    }

    /// Lend the one `S` to `body` beside the `Ui`, `S::default()` on first use; sugar over
    /// [`Self::with_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent already, as [`Self::with_state`] panics.
    #[track_caller]
    fn with_singleton<S: Default + 'static, R>(
        &mut self,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        self.with_state::<S, R>(window::singleton_id::<S>(), body)
    }
}

mod sealed {
    use crate::ui::Ui;
    use crate::ui::recorder::Recorder;

    #[expect(
        unnameable_types,
        reason = "sealed: code outside the crate may use it, never name or implement it"
    )]
    pub trait Sealed {}
    impl Sealed for Recorder {}
    impl<A> Sealed for Ui<A> {}
}

impl Recording for Recorder {
    #[inline]
    fn recorder(&mut self) -> &mut Recorder {
        self
    }
}

impl<A> Recording for Ui<A> {
    #[inline]
    fn recorder(&mut self) -> &mut Recorder {
        self
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::layout::Layout;
    use crate::renderer::frontend::FrameScene;
    use crate::scene::forest::Forest;
    use crate::text::shaper::TextShaper;
    use crate::theme::Theme;
    use crate::theme::color_scheme::ColorScheme;
    use crate::ui::assets::Assets;
    use crate::ui::recorder::Recorder;
    use std::rc::Rc;

    impl Recorder {
        pub(crate) const fn forest(&self) -> &Forest {
            &self.forest
        }

        /// What the window's host loads, for a scene that loads as it first records.
        pub fn assets(&self) -> Assets {
            Assets::new(self.window.resources.clone())
        }

        pub(crate) fn font_epoch(&self) -> u32 {
            self.window.resources.text().font_epoch()
        }

        pub(crate) const fn layout(&self) -> &Layout {
            &self.window.input.arranged.layout
        }

        /// The scene as the presenter draws it, for a test or a bench that builds its draw list alone.
        pub(crate) const fn frame_scene(&self) -> FrameScene<'_> {
            FrameScene {
                forest: &self.forest,
                layout: &self.window.input.arranged.layout,
                cascade: &self.window.input.arranged.cascade,
                stamp: self.window.clock.stamp(),
            }
        }

        /// The shaper the recorder measures and paints text with, for cache and measure probes.
        pub(crate) fn shaper(&self) -> &TextShaper {
            self.window.resources.text()
        }

        /// Close the input frame as the end of a frame does and return whether input owes another;
        /// for a caller streaming input with no frame recorded between.
        pub(crate) fn end_input_frame(&mut self) -> bool {
            let hover_moved = self.window.input.settle();
            let rules = self.window.press_rules();
            self.window.input.admit_held(rules) || hover_moved
        }

        /// How many explicit-id collisions this frame outlined in magenta, for a scene's own test.
        pub const fn explicit_id_collision_count(&self) -> usize {
            self.forest.collisions.len()
        }

        /// This window's theme for `scheme`, shown or not.
        pub const fn scheme_theme(&self, scheme: ColorScheme) -> &Rc<Theme> {
            self.window.look.theme.get(scheme)
        }

        /// The shown theme, for in-place edits. Gated: apps build a [`Theme`] and
        /// [load](crate::Assets::load_theme) it. Copy-on-write, so a handle from [`Window::theme`](crate::Window::theme)
        /// keeps its values.
        pub fn theme_mut(&mut self) -> &mut Theme {
            self.window.look.theme.edit()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::animation::AnimationMap;
    use crate::input::Input;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::input::pointer::PointerEvent;
    use crate::scene::endpoint::Endpoint;
    use crate::scene::plane::Plane;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::shape::record_store::RecordStore;
    use crate::ui::recorder::Recorder;
    use crate::window::window_requests::WindowRequests;

    impl Recorder {
        pub(crate) const fn record_store(&self) -> &RecordStore {
            &self.forest.record_store
        }

        pub(crate) const fn input_mut(&mut self) -> &mut Input {
            &mut self.window.input
        }

        pub(crate) fn tree(&self, plane: impl Into<Plane>) -> &Tree {
            &self.forest.trees[plane.into()]
        }

        /// One plane's arranged columns; a `Layer` names its base plane. For the whole table use
        /// [`Self::layout`].
        pub(crate) fn plane_layout(&self, plane: impl Into<Plane>) -> &PlaneLayout {
            &self.window.input.arranged.layout[plane.into()]
        }

        pub(crate) fn arranged_rect(&self, plane: impl Into<Plane>, node: NodeId) -> Rect {
            self.window.input.arranged.layout.arranged_rect(Endpoint {
                plane: plane.into(),
                node,
            })
        }

        pub(crate) fn animation_mut(&mut self) -> &mut AnimationMap {
            &mut self.window.memory.animation
        }

        pub(crate) fn window_requests(&self) -> &WindowRequests {
            &self.window.host.window_requests
        }

        pub(crate) fn captured_pointer_events(&self) -> &[PointerEvent] {
            self.window.input.pointer_events_at(self.forest.cur_plane())
        }
    }
}
