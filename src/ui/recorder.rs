//! [`Recorder`], a record in progress, and [`Recording`], the calls on it that run a body. It records
//! through `Node` and shapes, never through a widget, so it sits below the authoring layer.

use std::fmt;
use std::ops::Deref;
use std::panic::Location;
use std::time::Duration;

use glam::Vec2;

use crate::animation::animated::Animated;
use crate::animation::animation_map_typed::AnimationClock;
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::common::tracy;
use crate::display::frame_pacing;
use crate::gpu::gpu_paint::gpu_views::RecordedView;
use crate::input::key_reader::KeyReader;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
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
use crate::ui::behavior::{Behavior, BehaviorCtx};
use crate::ui::frame_asks::{FrameAsks, RecordWake};
use crate::ui::frame_cause::FrameCause;
use crate::ui::layer_scope::LayerScope;
use crate::ui::layout_reads::{LayoutReads, RowFit, ScrollHold};
use crate::ui::overlay_stack::OverlayStack;
use crate::ui::record_pass::RecordPass;
use crate::ui::routes::{
    EdgeTaker, KeyMatch, KeyTaker, OpenEdit, Route, Routes, Taker, WidgetEdge,
};
use crate::ui::window;
use crate::ui::window::Window;
use crate::window::cursor_icon::CursorIcon;
use crate::window::ime_area::ImeRequest;
use crate::window::record_levels::RecordLevels;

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
    /// Of the running record; empty between two.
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
        // A second pass keeps what the first asked, but for the relayout it is.
        if pass == RecordPass::Second {
            self.asks.relayout = false;
        }
        debug_assert!(
            pass == RecordPass::Second || self.asks == FrameAsks::default(),
            "asked outside a record, which no frame reads: {:?}",
            self.asks,
        );
        self.routes.clear();
        self.forest.pre_record();
        self.overlays.begin_pass();
        self.layout_reads.clear();
        self.window.levels = RecordLevels::default();
        let input = &mut self.window.input;
        input.clear_level_reads();
        if pass != RecordPass::First {
            input.route_keys();
        }
        input.pre_record();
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

    // `peek_*` reads with no wake. A plain read declares "wake me when this changes"; forgetting
    // that freezes pointer-derived paint, while a peek that should have been a read only costs a
    // frame.

    /// `true` if `key` is down now, whatever the modifiers: from its press to its release, or to
    /// the surface losing the keyboard. Not routed: a fact of the keyboard, as [`Self::modifiers`]
    /// is. A change of it asks for a frame.
    #[inline]
    pub fn key_held(&mut self, key: Key) -> bool {
        self.window.input.key_held(key)
    }

    /// Have `behavior` take the input of the widget `part` until the next record, with the state and
    /// the events of the widget `whole` it is a part of, as a bar's title is.
    pub(crate) fn behave<B: Behavior>(&mut self, part: WidgetId, whole: WidgetId, behavior: B) {
        let at = self.routes.hold(whole, behavior);
        self.routes.push(Route::Input(part, at));
    }

    /// Have `hears` take each event `H` the widget `part` makes, after the part's own behavior and
    /// ahead of the record too, with the state `S` and the events `E` of the widget `whole` it is a
    /// part of: a color picker hears a move of its hue bar so.
    pub(crate) fn hear<S: Default + 'static, H: 'static, E: 'static>(
        &mut self,
        part: WidgetId,
        whole: WidgetId,
        hears: impl FnMut(&mut S, &H, &mut BehaviorCtx<'_, E>) + 'static,
    ) {
        self.routes.hear(part, whole, hears);
    }

    /// Have `behavior` take the pointer events of `wake` for the widget `whole`, wherever they land,
    /// but one an overlay cuts off from the layer recording now.
    pub(crate) fn behave_on_pointer<B: Behavior>(
        &mut self,
        wake: PointerWake,
        whole: WidgetId,
        behavior: B,
    ) {
        let taker = Taker::Behave(self.routes.hold(whole, behavior));
        let plane = self.forest.cur_plane();
        self.routes.push(Route::Pointer(wake, plane, taker));
    }

    /// Have `behavior` take a press of `shortcut` for the widget `whole`, heard where the record
    /// stands: for one with no scope of its own to be granted the key.
    pub(crate) fn behave_on_shortcut<B: Behavior>(
        &mut self,
        shortcut: Shortcut,
        whole: WidgetId,
        behavior: B,
    ) {
        let on = KeyMatch::Shortcut(shortcut, OpenEdit::Keep);
        let taker = KeyTaker::Behave(self.routes.hold(whole, behavior));
        self.routes.push(Route::Key(on, self.key_reader(), taker));
    }

    /// Have `behavior` take a press of `shortcut` for the widget `whole`, whoever it is granted to
    /// and taken from none, but one an overlay cuts off from the layer recording now.
    pub(crate) fn behave_on_any_shortcut<B: Behavior>(
        &mut self,
        shortcut: Shortcut,
        whole: WidgetId,
        behavior: B,
    ) {
        let on = KeyMatch::Overheard(shortcut);
        let taker = KeyTaker::Behave(self.routes.hold(whole, behavior));
        self.routes.push(Route::Key(on, self.key_reader(), taker));
    }

    /// Have `behavior` take, for the widget `id`, each press of `classes` while the focus is in it,
    /// that no scope between the two claims: for one with no scope of its own, whose keys are what
    /// the widgets in it leave.
    pub(crate) fn behave_on_keys_within<B: Behavior>(
        &mut self,
        classes: KeyFilter,
        id: WidgetId,
        behavior: B,
    ) {
        let on = KeyMatch::Within(classes, id);
        let taker = KeyTaker::Behave(self.routes.hold(id, behavior));
        self.routes
            .push(Route::Key(on, self.key_reader_as(id), taker));
    }

    /// Have `behavior` take, for the widget `whole`, the focus as it comes to `container` or to a
    /// widget in it from anywhere, as a `WidgetInput::Focus` of `true`: the
    /// [`focusin`](https://w3c.github.io/uievents/#event-type-focusin) of the web.
    pub(crate) fn behave_on_focus_in<B: Behavior>(
        &mut self,
        container: WidgetId,
        whole: WidgetId,
        behavior: B,
    ) {
        let at = self.routes.hold(whole, behavior);
        self.routes.push(Route::FocusIn(container, at));
    }

    /// Close the overlay `overlay` on Escape and on a press on its barrier.
    pub(crate) fn dismiss_by(&mut self, barrier: WidgetId, overlay: WidgetId) {
        self.routes.push(Route::Outside { barrier, overlay });
        self.routes.push(Route::Escape(overlay));
    }

    /// Have a click of the widget `id` close the innermost overlay recording now, if there is one.
    pub(crate) fn close_on_click(&mut self, id: WidgetId) {
        if let Some(overlay) = self.overlays.innermost() {
            let click = WidgetEdge::Click(PointerButton::Left);
            self.routes
                .push(Route::Edge(id, click, EdgeTaker::Close(overlay)));
        }
    }

    /// Have a strike of `keys` click the widget `id` while the focus is in it, where its scope is
    /// granted the press.
    pub(crate) fn activate_on(&mut self, keys: KeyFilter, id: WidgetId) {
        let reader = self.key_reader_as(id);
        let on = KeyMatch::Strike(keys, id);
        self.routes
            .push(Route::Key(on, reader, KeyTaker::Click(id)));
    }

    /// Have `shortcut` click the widget `id`, heard where the record stands.
    pub(crate) fn click_on(&mut self, shortcut: Shortcut, id: WidgetId) {
        let on = KeyMatch::Shortcut(shortcut, OpenEdit::Commit);
        let reader = self.key_reader();
        self.routes
            .push(Route::Key(on, reader, KeyTaker::Click(id)));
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

    /// Record this frame again after its layout, once at most (roughly a 2x frame), for what a
    /// widget knows only once its body ran or a child was laid out. What is read off the layout goes
    /// through [`LayoutReads`], which asks only where the layout moved it. Asked in the frame's
    /// second pass, it asks for the next frame.
    pub(crate) const fn request_relayout(&mut self) {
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
        self.window.levels.cursor = cursor;
    }

    /// Ask the host for another frame after this one. Cleared at the top of every `frame`. An app
    /// that asks in every frame though nothing changes has an idle loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says.
    #[track_caller]
    pub const fn request_repaint(&mut self) {
        self.asks.ask_next(FrameCause::Asked(Location::caller()));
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
        let paint = shape.prepare(paint);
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

    /// The [`Response`] of the widget `id`, wherever it is recorded. `rect` and `disabled` are the
    /// last frame's, and `disabled` is also what this frame says of the scope open now; the pointer
    /// and the presses are this frame's. A widget reads its own through
    /// [`Widget::response`](crate::widget::Widget::response), whose `disabled` is this frame's.
    pub fn response_for(&self, id: WidgetId) -> Response {
        let mut response = self.window.input.response(id, self.newest_pos());
        response.settle_disabled(response.disabled || self.recording_inherited().disabled);
        response
    }

    /// The [`Response`] of the widget `id` this pass records in the scope open now, `disabled` by
    /// its own flag or by the widget it is a part of: all this frame's, so one enabled now shows so
    /// at once.
    pub(crate) fn response_here(&self, id: WidgetId, disabled: bool) -> Response {
        let mut response = self.window.input.response(id, self.newest_pos());
        response.settle_disabled(disabled || self.recording_inherited().disabled);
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
    pub fn tracked_size(&mut self, id: WidgetId) -> Option<Size> {
        let size = self.window.input.arranged.size(id);
        self.layout_reads.size(id, size);
        size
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
    pub fn expect_center(&mut self, id: WidgetId, within: WidgetId, center: Option<Vec2>) {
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
    pub(crate) fn set_state<S: 'static>(&mut self, id: WidgetId, value: S) {
        self.window.memory.state.set(id, value);
    }

    /// Drop `id`'s row of `S`, returning its value; `None` when it has none.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body.
    #[track_caller]
    pub(crate) fn remove_state<S: 'static>(&mut self, id: WidgetId) -> Option<S> {
        self.window.memory.state.remove::<S>(id)
    }

    /// Store `value` as the one `S`, in place of any; sugar over [`Self::set_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Self::with_singleton`] body.
    #[track_caller]
    pub(crate) fn set_singleton<S: 'static>(&mut self, value: S) {
        self.set_state(window::singleton_id::<S>(), value);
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
        self.window.probe_text(run)
    }

    /// Move keyboard focus to `id` now, bypassing [`FocusPolicy`](crate::FocusPolicy). Key-class routing moves next
    /// record pass, so a widget that blurs on Escape does not also hand it to the overlay around
    /// it. A widget that cannot take focus (not focusable, disabled or hidden) loses it as the
    /// frame ends. The focus ring keeps its state: shown after a key moved the focus, hidden after a
    /// press.
    #[inline]
    pub(crate) const fn set_focus(&mut self, id: WidgetId) {
        self.window.input.set_focus(id);
    }

    /// Move the focus to `id` where the last frame held no widget by it.
    pub(crate) fn focus_if_new(&mut self, id: WidgetId) {
        if !self.forest.ids.was_shown(id) {
            self.window.input.set_focus(id);
        }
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
        self.window.levels.ime = Some(ImeRequest { owner: id, caret });
    }

    /// The input method's uncommitted text, for the focused widget to draw at its caret: what its
    /// commit types, so without control characters.
    #[inline]
    pub fn ime_preedit(&self) -> Option<ImePreedit<'_>> {
        self.window.input.ime_preedit()
    }

    /// Move focus at the end of this frame to the Tab stop at `end` under `ancestor`: the first, or
    /// the last, as a list End opens lands on its last row.
    pub(crate) const fn set_focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.window.input.set_focus_within(ancestor, end);
    }

    /// Pointer position in logical pixels (surface space), or `None` off-surface. `&mut`, as each
    /// move asks for a frame then, so what is drawn from it follows. For hover styling prefer
    /// [`Self::is_hover_within`].
    #[inline]
    pub const fn pointer_pos(&mut self) -> Option<Vec2> {
        self.window.input.pointer_pos()
    }

    /// The modifier keys held now; a change of them asks for a frame. When gated on something that
    /// already woke the frame, use [`Self::peek_modifiers`].
    #[inline]
    pub const fn modifiers(&mut self) -> Modifiers {
        self.window.input.modifiers()
    }

    /// [`Self::pointer_pos`] that asks for no frame. Right only when something else guarantees the
    /// frame; stale for continuously derived paint.
    #[inline]
    pub const fn peek_pointer_pos(&self) -> Option<Vec2> {
        self.window.input.peek_pointer_pos()
    }

    /// [`Self::modifiers`] that asks for no frame. Use the plain read when a bare modifier press
    /// must repaint on its own.
    #[inline]
    pub const fn peek_modifiers(&self) -> Modifiers {
        self.window.input.peek_modifiers()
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
    /// # use palantir::{Recording, Text, Ui, WidgetId, fmt};
    /// # #[derive(Default)]
    /// # struct Shown { widest: f32 }
    /// # fn demo<A>(ui: &mut Ui<A>, column: WidgetId) {
    /// ui.with_state::<Shown, _>(column, |ui, shown| {
    ///     let width = ui.layout_rect(column).map_or(0.0, |rect| rect.size.w);
    ///     shown.widest = shown.widest.max(width);
    ///     let label = fmt!(ui, "widest so far: {}", shown.widest);
    ///     Text::new(label).show(ui);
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
    use crate::ui::assets::Assets;
    use crate::ui::recorder::Recorder;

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
    use crate::scene::endpoint::Endpoint;
    use crate::scene::plane::Plane;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::shape::record_store::RecordStore;

    use crate::ui::record_pass::RecordPass;
    use crate::ui::recorder::Recorder;

    impl Recorder {
        pub(crate) const fn running_pass(&self) -> RecordPass {
            self.window.clock.record_pass()
        }

        pub(crate) const fn clear_focus(&mut self) {
            self.window.input.clear_focus();
        }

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
    }
}
