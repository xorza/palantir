//! [`Recorder`], a record in progress, and [`Recording`], the calls on it that run a body. It records
//! through `Node` and shapes, never through a widget, so it sits below the authoring layer.

use std::fmt;
use std::ops::Deref;
use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

use bytemuck::{CheckedBitPattern, NoUninit};
use glam::Vec2;

use crate::animation::animated::Animated;
use crate::animation::animation_map_typed::AnimationClock;
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::display::frame_pacing;
use crate::gpu_paint::GpuPaint;
use crate::gpu_paint::gpu_painter::GpuPainter;
use crate::input::DisabledBy;
use crate::input::focus::FocusCause;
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
use crate::primitives::input::sense::Sense;
use crate::primitives::input::tab_end::TabEnd;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::math::animatable::Animatable;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::interned_str::InternedStr;
use crate::primitives::text::text_input::TextInput;
use crate::scene::forest::Forest;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::layer::Layer;
use crate::scene::node::Node;
use crate::scene::node::inherited::Inherited;
use crate::scene::seen_ids::ResolvedId;
use crate::scene::tree::NodeChrome;
use crate::shape::PaintedBy;
use crate::shape::record_store::Resolve;
use crate::text::probe::TextProbe;
use crate::text::run::TextRun;
use crate::theme::theme_part::ThemePart;
use crate::ui::Ui;
use crate::ui::added_shape::AddedShape;
use crate::ui::frame_asks::RecordWake;
use crate::ui::frame_cause::FrameCause;
use crate::ui::layer_scope::LayerScope;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::recorder_parts::RecorderParts;
use crate::ui::routing::route::{Awaited, KeyMatch, Taker, WidgetEdge};
use crate::ui::window;
use crate::ui::window::Window;
use crate::window::cursor_icon::CursorIcon;
use crate::window::ime_area::ImeRequest;

/// A record in progress: the nodes, shapes and layers widgets author a frame through, over the
/// [`Window`] it is for. Coordinates are logical pixels; `Display::scale_factor` converts to
/// physical at the wgpu boundary. Fields are private so widgets share one method surface.
///
/// Derefs to the [`Window`] for reading alone, with no `DerefMut`: what a record writes to it is a
/// method here. As Makepad's `Cx2d` derefs to its `Cx`
/// ([`cx_2d.rs`](https://github.com/makepad/makepad/blob/main/draw/src/cx_2d.rs)).
#[derive(Debug)]
pub struct Recorder {
    pub(crate) parts: RecorderParts,
}

impl Deref for Recorder {
    type Target = Window;

    #[inline]
    fn deref(&self) -> &Window {
        &self.parts.window
    }
}

/// Widget-facing authoring API; mostly one-line delegations to sealed subsystems. The host's side
/// is on `WindowFrames`.
impl Recorder {
    // `peek_*` reads with no wake. A plain read declares "wake me when this changes"; forgetting
    // that freezes pointer-derived paint, while a peek that should have been a read only costs a
    // frame.

    /// `true` if `key` is down now, whatever the modifiers: from its press to its release, or to
    /// the surface losing the keyboard. Not routed: a fact of the keyboard, as [`Self::modifiers`]
    /// is. A change of it asks for a frame.
    #[inline]
    pub fn is_key_held(&mut self, key: Key) -> bool {
        self.parts.window.parts.input.is_key_held(key)
    }

    /// The `T` of the theme this frame shows, its [`stock`](ThemePart::stock) look where the theme
    /// holds none. A handle, so a widget holds it across the `ui` it records with; one kept past
    /// the frame makes the next blend copy the part:
    ///
    /// ```
    /// # use palantir_core::Ui;
    /// # use palantir_core::widget::ThemePart;
    /// # fn wear<T: ThemePart, A>(ui: &mut Ui<A>, show: impl Fn(&mut Ui<A>, &T)) {
    /// let theme = ui.theme_part::<T>();
    /// show(ui, &theme);
    /// # }
    /// ```
    #[inline]
    pub fn theme_part<T: ThemePart>(&mut self) -> Rc<T> {
        self.parts.window.parts.look.theme.part()
    }

    /// Close the overlay `overlay` on Escape and on a press on its barrier.
    pub(crate) fn dismiss_by(&mut self, barrier: WidgetId, overlay: WidgetId) {
        let close = Taker::Close(overlay, OverlayClose::Dismissed);
        self.route(Awaited::Outside(barrier), close);
        self.route(Awaited::Escape(overlay), close);
    }

    /// Have a click of the widget `id` close the innermost overlay recording now, if there is one.
    pub(crate) fn close_on_click(&mut self, id: WidgetId) {
        if let Some(overlay) = self.parts.overlays.innermost() {
            let click = WidgetEdge::Click(PointerButton::Left);
            let close = Taker::Close(overlay, OverlayClose::Requested);
            self.ask_sense(id, click.sense());
            self.route(Awaited::Edge(id, click), close);
        }
    }

    /// Have the widget `id` sense `sense` beside what it does, for an overlay of your own that its
    /// clicks open or its hover shows, as `Menu` and `Tooltip` ask. A [row](crate::Response::on_click)
    /// asks by itself. The widget may record before the call or after it. One that takes a part of the
    /// wheel, or [limited its scroll](crate::widget::Widget::limit_scroll), gets no more of it.
    pub fn ask_sense(&mut self, id: WidgetId, sense: Sense) {
        self.parts.forest.ask_sense(id, sense);
    }

    /// Have a strike of `keys` click the widget `id` while the focus is in it, where its scope is
    /// granted the press.
    pub(crate) fn activate_on(&mut self, keys: KeyFilter, id: WidgetId) {
        self.route(Awaited::Key(KeyMatch::Strike(keys, id)), Taker::Click(id));
    }

    /// Have `to` take what `on` waits for, heard where the record stands. The keys a widget gets for
    /// the focus in it are heard as its own child does, as it has no scope of its own to be granted
    /// them.
    pub(super) fn route(&mut self, on: Awaited, to: Taker) {
        let holder = match on {
            Awaited::Key(on) => on.focus_holder(),
            _ => None,
        };
        let at = KeyReader {
            plane: self.parts.forest.cur_plane(),
            parent: holder.or_else(|| self.parts.forest.cur_parent_id()),
        };
        self.parts.routes.push(on, at, to);
    }

    /// Set the mouse cursor for this frame. Last writer wins; reset to
    /// [`CursorIcon::Default`] each record pass. Ignored headless.
    #[inline]
    pub const fn set_cursor(&mut self, cursor: CursorIcon) {
        self.parts.window.parts.levels.cursor = cursor;
    }

    /// Ask the host for another frame after this one. Cleared at the top of every `frame`. An app
    /// that asks in every frame though nothing changes has an idle loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says.
    #[track_caller]
    pub const fn request_repaint(&mut self) {
        self.parts
            .asks
            .ask_next(FrameCause::Asked(Location::caller()));
    }

    /// Ask for a frame at `now + after` that runs the app, though nothing else asks one. The
    /// soonest ask holds, and only until a frame runs the app, for whatever cause: ask in each
    /// record that still needs the wake. A poll that asks for 100 ms in every record then wakes
    /// 100 ms after the last one. One shorter than a refresh asks for the next frame, as
    /// [`Self::request_repaint`] does.
    #[track_caller]
    pub fn request_repaint_after(&mut self, after: Duration) {
        let clock = &self.parts.window.parts.clock;
        let refresh = frame_pacing::refresh_interval(clock.display().refresh_millihertz());
        self.parts.asks.ask_after(RecordWake {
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
    /// width. The added shape can still be animated at paint time ([`AddedShape::animate`]).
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
    /// parameters or kind; while power is reduced, the same for the alternative it paints instead;
    /// when it draws an [`ImageHandle`](crate::ImageHandle) that the [`Assets`](crate::Assets) of
    /// another host loaded.
    ///
    /// ```
    /// # use palantir_core::{PaintAnimation, PaintCurve, PaintRepeat, Shape};
    /// # use palantir_core::{Rect, RgbaF32, Ui};
    /// # use std::time::Duration;
    /// # fn demo<A>(ui: &mut Ui<A>) {
    /// let rect = Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0));
    /// ui.add_shape(rect, RgbaF32::WHITE).animate(
    ///     PaintAnimation::alpha(0.4, 1.0)
    ///         .with_period(Duration::from_secs(2))
    ///         .with_curve(PaintCurve::SINE),
    /// );
    /// # }
    /// ```
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a shape and a paint are builder values, taken by value as a builder is; the draw borrows them for the call"
    )]
    pub fn add_shape<S: PaintedBy<P>, P>(&mut self, shape: S, paint: P) -> AddedShape<'_> {
        let paint = shape.prepare(paint);
        let draw = shape.draw(&paint);
        let reads_time = draw.reads_time();
        let resolve = Resolve {
            effects: self.parts.window.parts.resources.effects(),
            images: self.parts.window.parts.resources.images(),
            reductions: self.parts.window.parts.look.preferences.reductions,
            material_fallback: self.theme().material_fallback,
        };
        let is_recorded = self.parts.forest.add_draw(draw, resolve);
        AddedShape::new(self, is_recorded, reads_time)
    }

    /// Fill the node being recorded with raw `wgpu` content: `painter` draws it with `params` into
    /// a texture of the node's size, which composites as an image does. It paints where the params
    /// moved, the painter was edited, the size or scale changed or a font loaded, and keeps its
    /// pixels else. The
    /// texture lives while the node keeps recording the view, and another painter takes a new one.
    /// `GpuView` is the stock widget over it.
    ///
    /// # Panics
    ///
    /// With no node open, on a second view in one node, and on a painter that the
    /// [`Assets`](crate::Assets) of another host loaded, whose edits this one's windows would not
    /// hear of.
    #[track_caller]
    pub fn gpu_view<P: GpuPaint>(&mut self, painter: &GpuPainter<P>, params: P::Params) {
        let node = self
            .parts
            .forest
            .cur_parent_id()
            .expect(Forest::NO_OPEN_NODE);
        let at = self.pass_stamp();
        let window = &mut self.parts.window.parts;
        assert!(
            painter.is_of(window.resources.content_epoch()),
            "another host loaded this painter",
        );
        let target = window.memory.gpu_views.record(node, painter, params, at);
        self.parts.forest.add_gpu_view(target.id, target.epoch);
    }

    /// Format `args` into the record-pass text storage and return an arena-backed
    /// [`InternedStr`]. Usually reached through [`fmt!`](crate::fmt).
    ///
    /// Valid only for the pass that minted it, in this window; holding it into a later pass or
    /// another window panics.
    #[must_use]
    #[inline]
    pub fn intern_fmt(&mut self, args: fmt::Arguments<'_>) -> InternedStr {
        self.parts.forest.record_store.text.intern_fmt(args)
    }

    /// Normalize borrowed, owned or interned text into an [`InternedStr`].
    ///
    /// # Panics
    ///
    /// When `text` was interned by an earlier pass or another window.
    #[must_use]
    #[track_caller]
    pub fn intern<'a>(&mut self, text: impl Into<TextInput<'a>>) -> InternedStr {
        self.parts.forest.record_store.text.intern(text.into())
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
        self.parts.forest.record_store.text.text(text)
    }

    /// Resolve a widget's identity recipe against the open parent into its record id.
    #[inline]
    pub(crate) fn resolve_ident(&mut self, recipe: IdRecipe) -> ResolvedId {
        self.parts.forest.widget_id(recipe)
    }

    /// Open `node` under `resolved`, painting `chrome` and, for keyboard-sourced
    /// focus, the theme's focus ring. Pairs with [`Self::close_node`]. Widget code
    /// calls `Widget::record`, never this.
    #[inline]
    #[track_caller]
    pub(crate) fn open_node(
        &mut self,
        resolved: ResolvedId,
        node: &Node,
        layout: NodeLayout,
        chrome: Option<&Chrome>,
    ) {
        let ring = if self.parts.window.parts.input.focus() == Some(resolved.id())
            && self.parts.window.parts.input.focus_visible()
        {
            self.theme().focus_ring.lowered()
        } else {
            None
        };
        self.parts
            .forest
            .open_node(resolved, node, layout, NodeChrome { chrome, ring });
    }

    #[inline]
    pub(crate) fn close_node(&mut self) {
        self.parts.forest.close_node();
    }

    /// The [`Response`] of the widget `id`, wherever it is recorded. `rect` and `disabled` are the
    /// last frame's, and `disabled` is also what this frame says of the scope open now; the pointer
    /// and the presses are this frame's. A widget reads its own through
    /// [`Widget::response`](crate::widget::Widget::response), whose `disabled` is this frame's.
    pub fn response_for(&self, id: WidgetId) -> Response {
        let by = if self.recording_inherited().disabled {
            DisabledBy::Record(true)
        } else {
            DisabledBy::Arranged
        };
        let input = &self.parts.window.parts.input;
        input.response(id, self.newest_pos(), by)
    }

    /// The [`Response`] of the widget `id` this pass records in the scope open now, `disabled` by
    /// its own flag or by the widget it is a part of: all this frame's, so one enabled now shows so
    /// at once.
    pub(crate) fn response_here(&self, id: WidgetId, disabled: bool) -> Response {
        let by = DisabledBy::Record(disabled || self.recording_inherited().disabled);
        let input = &self.parts.window.parts.input;
        input.response(id, self.newest_pos(), by)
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
    /// # use palantir_core::WidgetId;
    /// # use palantir_core::widget::Recorder;
    /// # fn label(ui: &mut Recorder, pane: WidgetId) -> &'static str {
    /// let narrow = ui.tracked_size(pane).is_some_and(|size| size.w < 300.0);
    /// if narrow { "Go" } else { "Go to the next page" }
    /// # }
    /// ```
    pub fn tracked_size(&mut self, id: WidgetId) -> Option<Size> {
        self.tracked(id, |&id, window| window.parts.input.arranged.size(id))
    }

    /// What `read` gives of `props` and the window, for content drawn from it. Where this frame's
    /// layout has it give another value, the frame records again, so what is drawn is true in the
    /// same frame; a value that stays costs no second pass. [`Self::tracked_size`] is this for the
    /// size of one widget, and says what a value that never settles does.
    ///
    /// `read` runs now and again once the frame is laid out, so it takes all it needs as `props`. It
    /// may read the widget's [state](Window::state), which the record in between may have changed.
    ///
    /// ```
    /// # use palantir_core::{WidgetId, Window};
    /// # use palantir_core::widget::Recorder;
    /// /// Whether the content of the scroll `list` is higher than its `pane`.
    /// fn overflows(&(list, pane): &(WidgetId, WidgetId), window: &Window) -> bool {
    ///     let room = window.layout_rect(pane).map(|rect| rect.size.h);
    ///     let content = window.scroll_content(list).map(|size| size.h);
    ///     room.zip(content).is_some_and(|(room, content)| content > room)
    /// }
    ///
    /// # fn record(ui: &mut Recorder, list: WidgetId, pane: WidgetId) {
    /// if ui.tracked((list, pane), overflows) {
    ///     // Record a shadow at its foot.
    /// }
    /// # }
    /// ```
    ///
    /// What is drawn to a place the caller keeps, as a wire to a port of a node, asks whether that
    /// place still holds: a yes or no, with the slack the caller allows.
    ///
    /// ```
    /// # use palantir_core::{WidgetId, Window};
    /// # use palantir_core::glam::Vec2;
    /// # use palantir_core::widget::Recorder;
    /// /// Whether `port` stands `kept` from the corner of `node`, which it moves with.
    /// fn holds(&(port, node, kept): &(WidgetId, WidgetId, Option<Vec2>), window: &Window) -> bool {
    ///     let rects = window.layout_rect(port).zip(window.layout_rect(node));
    ///     rects.is_none_or(|(port, node)| {
    ///         kept.is_some_and(|kept| (port.center() - node.min).distance(kept) < 0.03)
    ///     })
    /// }
    ///
    /// # fn record(ui: &mut Recorder, port: WidgetId, node: WidgetId, kept: Option<Vec2>) {
    /// ui.tracked((port, node, kept), holds);
    /// # }
    /// ```
    pub fn tracked<P: 'static, T: Copy + PartialEq + 'static>(
        &mut self,
        props: P,
        read: fn(&P, &Window) -> T,
    ) -> T {
        let value = read(&props, &self.parts.window);
        self.parts.layout_reads.track(props, read, value);
        value
    }

    /// Where this pass resolved its newest id, which a read of a widget most often follows.
    const fn newest_pos(&self) -> usize {
        self.parts.forest.ids.resolved_count().wrapping_sub(1)
    }

    /// What the next node recorded inherits: whether the scope around it is disabled or invisible.
    pub(crate) fn recording_inherited(&self) -> Inherited {
        self.parts.forest.inherited()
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
        self.parts.window.parts.memory.state.set(id, value);
    }

    /// Drop `id`'s row of `S`, returning its value; `None` when it has none.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body.
    #[track_caller]
    pub(crate) fn remove_state<S: 'static>(&mut self, id: WidgetId) -> Option<S> {
        self.parts.window.parts.memory.state.remove::<S>(id)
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
            .parts
            .window
            .parts
            .look
            .motion_snaps(request.motion, &self.parts.window.parts.clock)
        {
            AnimationSpec::SNAP
        } else {
            spec
        };
        let clock = AnimationClock {
            dt: self.parts.window.parts.clock.dt(),
            stamp: self.pass_stamp(),
        };
        let settled = self
            .parts
            .window
            .parts
            .memory
            .animation
            .animate(request, spec, clock);
        if !settled {
            self.parts.asks.ask_next(FrameCause::Driven);
        }
        settled
    }

    /// Whether the keys of this pass are the widget `id`'s to read: focus is within it, and was as
    /// the pass opened.
    fn holds_keys(&self, id: WidgetId) -> bool {
        self.parts.window.parts.input.holds_keys(id)
    }

    /// The topmost widget that senses the pointer where it is, a held press or not: what a carried
    /// item drops on. In a drag a [hover](Window::is_hover_within) stays with the widget that holds
    /// the press, so this alone says what lies under the pointer; a target found by its rect ignores
    /// what lies on top. [`Window::is_within`](crate::Window::is_within) of it says whether a drop
    /// lands inside a container. A disabled widget is one too, as it covers what is behind it; one
    /// that senses nothing is passed through, so a carried item's own ghost senses nothing. A
    /// change of it asks for a frame, as a change of the hover does.
    #[inline]
    pub const fn drop_target(&self) -> Option<WidgetId> {
        self.parts.window.parts.input.drop_target()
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
        self.parts.window.probe_text(run)
    }

    /// Move keyboard focus to `id` now, bypassing [`FocusPolicy`](crate::FocusPolicy). Key-class routing moves next
    /// record pass, so a widget that blurs on Escape does not also hand it to the overlay around
    /// it. A widget that cannot take focus (not focusable, disabled or hidden) loses it as the
    /// frame ends. The focus ring keeps its state: shown after a key moved the focus, hidden after a
    /// press.
    ///
    /// For a widget that settles where the focus is as it records, as an overlay does as it opens;
    /// an app and a handler ask it by [`UiCommands::focus`](crate::UiCommands::focus).
    #[inline]
    pub const fn focus(&mut self, id: WidgetId) {
        self.parts.window.parts.input.set_focus(id);
    }

    /// Move the focus to `id` where the last frame held no widget by it.
    pub(crate) fn focus_if_new(&mut self, id: WidgetId) {
        if !self.parts.forest.ids.was_shown(id) {
            self.parts.window.parts.input.set_focus(id);
        }
    }

    /// Ask for IME text for the focused widget this frame, with `caret` the rect beside which the
    /// platform places its candidate list, in logical px from the origin of the
    /// [layout rect](Response::layout_rect) of `id`: the focused widget, or a part of it the caret
    /// moves with. The frame's own layout places it, so the list follows a widget that moves in the
    /// same frame. A level asked for every frame it is wanted; a frame with no call, or that does
    /// not record `id`, turns IME off. Nothing for a widget the keys of this frame do not go to, as
    /// one the focus just came to.
    ///
    /// # Panics
    ///
    /// Panics unless every component of `caret` is an [offset](crate::widget::domain::is_offset).
    #[track_caller]
    pub fn request_ime_area(&mut self, id: WidgetId, caret: Rect) {
        caret.assert_valid();
        let Some(owner) = self.focused().filter(|&owner| self.holds_keys(owner)) else {
            return;
        };
        // One no layout holds yet is told apart once this frame's does
        // (`WindowParts::placed_ime_area`).
        if self.layout_rect(id).is_none() || self.is_within(id, owner) {
            let part = id;
            self.parts.window.parts.levels.ime = Some(ImeRequest { owner, part, caret });
        }
    }

    /// The input method's uncommitted text, for the widget `id` to draw at its caret: what its
    /// commit types, so without control characters. `None` for a widget the keys of this frame do
    /// not go to.
    #[inline]
    pub fn ime_preedit(&self, id: WidgetId) -> Option<ImePreedit<'_>> {
        if !self.holds_keys(id) {
            return None;
        }
        self.parts.window.parts.input.ime_preedit()
    }

    /// Move focus at the end of this frame to the Tab stop at `end` under `ancestor`: the first, or
    /// the last, as a list End opens lands on its last row.
    pub const fn focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.parts
            .window
            .parts
            .input
            .enter_focus(ancestor, end, FocusCause::Program);
    }

    /// Pointer position in logical pixels (surface space), or `None` off-surface. `&mut`, as each
    /// move asks for a frame then, so what is drawn from it follows. For hover styling prefer
    /// [`Window::is_hover_within`].
    #[inline]
    pub const fn pointer_pos(&mut self) -> Option<Vec2> {
        self.parts.window.parts.input.pointer_pos()
    }

    /// The modifier keys held now; a change of them asks for a frame.
    #[inline]
    pub const fn modifiers(&mut self) -> Modifiers {
        self.parts.window.parts.input.modifiers()
    }
}

/// A state row lent to a body. It goes back as this drops, so by a panic an app catches too: the row
/// outlives the record the panic left, which the next pass clears.
struct LentRow<'a, U: Recording, S: 'static> {
    ui: &'a mut U,
    id: WidgetId,
    value: Option<S>,
}

impl<U: Recording, S: 'static> Drop for LentRow<'_, U, S> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            // Probed again: the body may have made rows of the same `S`, which moves the store.
            let rows = &mut self.ui.recorder().parts.window.parts.memory.state;
            rows.put(self.id, value);
        }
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
    /// sits over the dialog. A layer is a paint order alone: it takes neither the keys nor the focus
    /// from what is under it, as an [`OverlayScope`](crate::widget::OverlayScope) can.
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
    /// # use palantir_core::{InternedStr, Recording, Ui, WidgetId, fmt};
    /// # #[derive(Default)]
    /// # struct Shown { widest: f32 }
    /// # fn label<A>(ui: &mut Ui<A>, column: WidgetId) -> InternedStr {
    /// ui.with_state::<Shown, _>(column, |ui, shown| {
    ///     let width = ui.layout_rect(column).map_or(0.0, |rect| rect.size.w);
    ///     shown.widest = shown.widest.max(width);
    ///     fmt!(ui, "widest so far: {}", shown.widest)
    /// })
    /// # }
    /// ```
    ///
    /// A row is dropped after a frame that recorded `id` is followed by one that does not; a row
    /// this made under an id no node records lives as long as the `Ui`.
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
        let rows = &mut self.recorder().parts.window.parts.memory.state;
        let value = rows.lend::<S>(id).unwrap_or_default();
        let mut lent = LentRow {
            ui: self,
            id,
            value: None,
        };
        body(lent.ui, lent.value.insert(value))
    }

    /// Record `body` with `data` on each child it gives the widget being recorded, for the
    /// [`Layout`](crate::widget::Layout) of that widget to read by its type
    /// ([`MeasuredChildren::data`](crate::widget::MeasuredChildren::data)): the cell of
    /// a grid, a weight. It is a child's alone, not that of what the child holds, nor of an overlay
    /// raised in `body`. Inside another, the innermost holds.
    ///
    /// A changed `data` lays the widget out again. Its type is plain data that core keeps as bytes:
    /// a `Pod`, or an enum that derives `NoUninit` and `CheckedBitPattern`.
    ///
    /// ```
    /// # use palantir_core::{Configure, Recording, WidgetId};
    /// # use palantir_core::widget::{Leaf, Recorder, Widget};
    /// /// How many shares of the width a child takes; one, if it has none.
    /// #[repr(transparent)]
    /// #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
    /// struct Shares(f32);
    ///
    /// # fn record(ui: &mut Recorder) {
    /// // In the body of a panel whose layout reads `children.data::<Shares>(idx)`:
    /// ui.with_child_data(Shares(2.0), |ui| {
    ///     Widget::new().id_salt("wide").record(ui, None, Leaf, |_| {});
    /// });
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// With no widget being recorded.
    #[track_caller]
    fn with_child_data<T: NoUninit + CheckedBitPattern, R>(
        &mut self,
        data: T,
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let outer = self.recorder().parts.forest.push_child_data(data);
        let out = body(self);
        self.recorder().parts.forest.set_child_data(outer);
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
    use crate::animation::AnimationMap;
    use crate::input::Input;
    use crate::input::focus::FocusCause;
    use crate::layout::frame_layout::FrameLayout;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::rect::Rect;
    use crate::scene::endpoint::Endpoint;
    use crate::scene::forest::Forest;
    use crate::scene::plane::Plane;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::shape::record_store::RecordStore;
    use crate::text::shaped_text::ShapedText;
    use crate::text::shaper::{ShaperParts, TextShaper};
    use crate::theme::base_theme::BaseTheme;
    use crate::theme::theme_part::ThemePart;
    use crate::ui::assets::{self, Assets};
    use crate::ui::frame_cause::FrameCause;
    use crate::ui::record_pass::RecordPass;
    use crate::ui::recorder::Recorder;

    impl Recorder {
        /// Record this frame again after its layout, whether or not anything moved, for a scene
        /// that needs a second pass.
        pub const fn request_relayout(&mut self) {
            self.parts.asks.relayout = true;
        }

        /// Ask for the next frame as an animation under way does.
        pub const fn drive(&mut self) {
            self.parts.asks.ask_next(FrameCause::Driven);
        }

        pub const fn forest(&self) -> &Forest {
            &self.parts.forest
        }

        /// What the window's host loads, for a scene that loads as it first records.
        pub fn assets(&self) -> Assets {
            assets::new(self.parts.window.parts.resources.clone())
        }

        pub fn font_epoch(&self) -> u32 {
            ShaperParts::of(self.parts.window.parts.resources.text()).font_epoch()
        }

        pub const fn layout(&self) -> &FrameLayout {
            &self.parts.window.parts.input.arranged.layout
        }

        /// The shaper the recorder measures and paints text with, for cache and measure probes.
        pub fn shaper(&self) -> &TextShaper {
            self.parts.window.parts.resources.text()
        }

        /// The shown theme's base, for in-place edits. Gated: apps build a
        /// [`ThemeSet`](crate::ThemeSet) and [load](crate::Assets::load_theme) it.
        pub fn theme_mut(&mut self) -> &mut BaseTheme {
            self.parts.window.parts.look.edit_theme().base_mut()
        }

        /// The shown theme's `T`, as [`Self::theme_mut`]. Copy-on-write, so a part from
        /// [`Self::theme_part`] keeps its values.
        pub fn theme_part_mut<T: ThemePart>(&mut self) -> &mut T {
            self.parts.window.parts.look.edit_part()
        }

        pub const fn running_pass(&self) -> RecordPass {
            self.parts.window.parts.clock.record_pass()
        }

        pub const fn clear_focus(&mut self) {
            self.parts
                .window
                .parts
                .input
                .move_focus(None, FocusCause::Program);
        }

        pub const fn record_store(&self) -> &RecordStore {
            &self.parts.forest.record_store
        }

        pub const fn input_mut(&mut self) -> &mut Input {
            &mut self.parts.window.parts.input
        }

        pub fn tree(&self, plane: impl Into<Plane>) -> &Tree {
            &self.parts.forest.trees[plane.into()]
        }

        /// One plane's arranged columns; a `Layer` names its base plane. For the whole table use
        /// [`Self::layout`].
        pub fn plane_layout(&self, plane: impl Into<Plane>) -> &PlaneLayout {
            &self.parts.window.parts.input.arranged.layout[plane.into()]
        }

        /// The texts `node` holds itself, as they were shaped, in record order.
        pub fn node_texts(&self, plane: impl Into<Plane>, node: NodeId) -> Vec<ShapedText> {
            let plane = plane.into();
            self.plane_layout(plane).node_texts(self.tree(plane), node)
        }

        pub fn arranged_rect(&self, plane: impl Into<Plane>, node: NodeId) -> Rect {
            self.parts
                .window
                .parts
                .input
                .arranged
                .layout
                .arranged_rect(Endpoint {
                    plane: plane.into(),
                    node,
                })
        }

        pub const fn animation_mut(&mut self) -> &mut AnimationMap {
            &mut self.parts.window.parts.memory.animation
        }
    }
}
