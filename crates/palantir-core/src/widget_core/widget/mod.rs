//! The one authoring entity: a layout record with an identity, which a widget
//! configures, reads its last-frame state through, and records. Identity resolves
//! on first contact with [`Ui`](crate::Ui) and stays put unless an identity setter replaces it.

use bytemuck::NoUninit;
use std::panic::Location;

use glam::{BVec2, Vec2};

use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_slot::AnimationSlot;
use crate::panels::layout::Layout;
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::press_params::PressParams;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::press_edge::PressEdge;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::track::Track;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::error::assert_paint;
use crate::primitives::paint::material::Material;
use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
use crate::scene::node::Node;
use crate::scene::node::node_mode::NodeMode;
use crate::scene::seen_ids::ResolvedId;
use crate::shape::Shape;
use crate::shape::effect_paint::EffectPaint;
use crate::shape::paint_animation::{PaintAnimation, PaintRepeat};
use crate::theme::look::animated_look::AnimatedLook;
use crate::theme::look::look_plan::LookPlan;
use crate::theme::look::slot_defaults::SlotDefaults;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::routing::handler::Handler;
use crate::ui::routing::on::On;
use crate::widget_core::activation::Activation;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::press_list::PressList;

/// A widget's identity: the recipe it was given, until first contact with `Ui` resolves it, then
/// the id it resolved to, kept because resolution is not pure (`SeenIds` bumps a raw id another
/// widget opened).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Ident {
    Recipe(IdRecipe),
    Resolved(ResolvedId),
    /// Resolved by a [`Widget::wear`] that took a press effect, which [`Widget::record`] draws
    /// from the widget's [`PressList`]. A variant rather than a flag, so the builder costs no byte.
    Pressed(ResolvedId),
}

/// What a widget records: its identity, and the node the tree reads. Every widget builder owns
/// one, chains the [`Configure`] setters on it, and hands it to [`Self::record`] in its `show`.
///
/// 1. **Create and configure.** The constructor's `#[track_caller]` gives the default identity.
/// 2. **Read** (optional). [`Self::resolve`] fixes the id; [`Self::response`] is the usual read.
/// 3. **Record.** [`Self::record`] takes `self`, so a second record is a compile error, not a
///    duplicate-endpoint panic; hence no `Copy` or `Clone`.
///
/// Identity resolves against the most recently opened node in the current layer, so resolve and
/// record in the same body.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show` or `record`"]
pub struct Widget {
    pub(crate) ident: Ident,
    pub(crate) node: Node,
}

impl Widget {
    /// The slot [`Self::wear`] animates the look in, on the widget's id.
    const LOOK_SLOT: AnimationSlot = AnimationSlot::new("look");

    /// Paint/layout leaf for custom widget content.
    #[track_caller]
    pub fn leaf() -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::Leaf))
    }

    /// Horizontal stack container for custom widgets.
    #[track_caller]
    pub fn hstack() -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::Stack(Axis::X)))
    }

    /// Vertical stack container for custom widgets.
    #[track_caller]
    pub fn vstack() -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::Stack(Axis::Y)))
    }

    /// Stack container along `axis`, for a direction picked at run time.
    #[track_caller]
    pub fn stack(axis: Axis) -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::Stack(axis)))
    }

    /// Wrapping horizontal stack container for custom widgets.
    #[track_caller]
    pub fn wrap_hstack() -> Self {
        Self::wrap_stack(Axis::X)
    }

    /// Wrapping vertical stack container for custom widgets.
    #[track_caller]
    pub fn wrap_vstack() -> Self {
        Self::wrap_stack(Axis::Y)
    }

    /// Wrapping stack container along `axis`, for a direction picked at run time.
    #[track_caller]
    pub fn wrap_stack(axis: Axis) -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::WrapStack(axis)))
    }

    /// Layered stack container for custom widgets.
    #[track_caller]
    pub fn zstack() -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::ZStack))
    }

    /// Absolute-positioned container for custom widgets.
    #[track_caller]
    pub fn canvas() -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::Canvas))
    }

    /// Grid container for custom widgets. Its tracks arrive through
    /// [`Self::grid_tracks`]; recording without them panics.
    #[track_caller]
    pub fn grid() -> Self {
        Self::new(NodeMode::PendingGrid)
    }

    /// A viewport over children stacked along `axis`, which it pans: they measure unbounded on it,
    /// and [`Window::scroll_content`](crate::Window::scroll_content) reads their extent back next
    /// frame. One that hugs the axis fits its content, up to its maximum and the room it is given;
    /// it reports no minimum there, so it shrinks and scrolls.
    ///
    /// It moves nothing itself: pan with a [`transform`](Configure::transform) of the negated offset
    /// and clip with [`ClipMode::Rect`], as `Scroll` does.
    #[track_caller]
    pub fn scroll(axis: Axis) -> Self {
        Self::viewport(ScrollAxes::along(axis))
    }

    /// [`Self::scroll`] over children in layers, as in a [`Self::zstack`], which it pans along
    /// `axes`. Each takes its place in the viewport by its own alignment, on a panned axis too.
    #[track_caller]
    pub fn scroll_layers(axes: BVec2) -> Self {
        Self::viewport(ScrollAxes::layered(axes))
    }

    #[track_caller]
    pub(crate) fn viewport(axes: ScrollAxes) -> Self {
        Self::new(NodeMode::Resolved(LayoutMode::Scroll(axes)))
    }

    /// A widget whose children go where the [`Layout`] of its [`Self::place_by`] puts them: a panel
    /// of your own, or what stands at a share of a size, as a scroll's thumb does. It hugs what
    /// [`Layout::measure`] answers, nothing unless the layout writes it, so give it a size then.
    ///
    /// Each child is arranged in the rect the layout gives it, whatever its own size says;
    /// [`PlacedChildren::fit`] answers the one its settings ask for. One given no
    /// rect is gone with all in it, as a collapsed one, and keeps its id and its state, so a child
    /// that comes and goes records in every frame.
    ///
    /// [`PlacedChildren::fit`]: crate::widget::PlacedChildren::fit
    ///
    /// ```
    /// # use bytemuck::NoUninit;
    /// # use palantir_core::{Configure, Rect, SizeSpec, WidgetId};
    /// # use palantir_core::widget::{Layout, PlaceCtx, Recorder, Widget};
    /// #[repr(C)]
    /// #[derive(Clone, Copy, NoUninit)]
    /// struct LeadingShare(f32);
    ///
    /// /// The one child over the leading share of the widget.
    /// impl Layout for LeadingShare {
    ///     type List = ();
    ///     type Kept = ();
    ///     type Work = ();
    ///
    ///     fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
    ///         let children = ctx.children;
    ///         let size = children.size;
    ///         children.place(0, Rect::new(0.0, 0.0, size.w * self.0, size.h));
    ///     }
    /// }
    ///
    /// # fn record(ui: &mut Recorder, id: WidgetId, fill: Widget) {
    /// let mut track = Widget::placed().id(id).size(SizeSpec::FILL);
    /// track.place_by(ui, None, LeadingShare(0.4));
    /// track.record(ui, None, |ui| fill.record(ui, None, |_| ()));
    /// # }
    /// ```
    #[track_caller]
    pub fn placed() -> Self {
        Self::new(NodeMode::PendingPlacing)
    }

    #[track_caller]
    fn new(mode: NodeMode) -> Self {
        Self {
            ident: Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Auto(Location::caller()))),
            node: Node::new(mode),
        }
    }

    /// Whether the caller set no id: no [`Configure::id`], [`Configure::id_salt`] or resolve yet.
    pub(crate) const fn has_auto_id(&self) -> bool {
        matches!(
            self.ident,
            Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Auto(_)))
        )
    }

    /// The id this widget records under, resolved on the first call and kept because a bump
    /// of a raw id a sibling already opened isn't repeatable. Call it before `record` to read
    /// last frame's state ([`Recorder::response_for`], [`Recorder::with_state`]), key an animation slot, or
    /// derive child ids ([`WidgetId::with`]).
    ///
    /// An auto call-site id and an `id_salt` hash resolve to `parent.with(id)`, so identity
    /// tracks tree position; an explicit `.id(id)` resolves verbatim.
    pub fn resolve(&mut self, ui: &mut Recorder) -> WidgetId {
        self.resolved(ui).id()
    }

    /// [`Self::resolve`], keeping the id table entry that [`Self::record`] hands to the open.
    fn resolved(&mut self, ui: &mut Recorder) -> ResolvedId {
        match self.ident {
            Ident::Resolved(resolved) | Ident::Pressed(resolved) => resolved,
            Ident::Recipe(recipe) => {
                let resolved = ui.resolve_ident(recipe);
                self.ident = Ident::Resolved(resolved);
                if self.node.flags.take_autofocus() {
                    ui.focus_if_new(resolved.id());
                }
                resolved
            }
        }
    }

    /// This frame's [`Response`], resolving the identity if needed. `disabled` is what this frame
    /// says of the widget and of what is around it.
    pub fn response(&mut self, ui: &mut Recorder) -> Response {
        let id = self.resolve(ui);
        ui.response_here(id, self.node.flags.is_disabled())
    }

    /// [`Self::response`], with `handler` to take the widget's input from here on: what it does with
    /// it, ahead of the record that shows it. The events `E` it makes are what the response's
    /// [rows](Response::on_event) hand the app.
    ///
    /// ```
    /// # use palantir_core::widget::{HandlerCtx, Recorder, Widget, WidgetInput};
    /// # use palantir_core::{Key, Response};
    /// struct Counter { count: i32 }
    ///
    /// impl Counter {
    ///     fn show(self, widget: &mut Widget, ui: &mut Recorder) -> Response<i32> {
    ///         widget.respond(ui, self, Self::update)
    ///     }
    ///
    ///     fn update(
    ///         &mut self,
    ///         (): &mut (),
    ///         input: WidgetInput<'_>,
    ///         ctx: &mut HandlerCtx<'_, i32>,
    ///     ) {
    ///         if let WidgetInput::Key(press) = input
    ///             && press.key == Key::ArrowUp
    ///         {
    ///             self.count += 1;
    ///             ctx.events.push(self.count);
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// The window runs it once for each edge that reaches the widget, in the order they came, after
    /// the app's rows for the edge and ahead of those for each event it made. `props` is what the
    /// widget was shown with, as a slider's range, step and value: the handler moves the value on,
    /// so two keys in one frame add up. One that makes no event says so: `HandlerCtx<'_,
    /// Infallible>`.
    ///
    /// `S` is what the widget keeps from frame to frame, under the id it was recorded by, `()` for
    /// nothing. While the handler holds it, a read of it by [`Window::state`](crate::Window::state)
    /// panics.
    pub fn respond<P: 'static, S: Default + 'static, E: 'static>(
        &mut self,
        ui: &mut Recorder,
        props: P,
        handler: Handler<P, S, E>,
    ) -> Response<E> {
        let response = self.response(ui);
        let on = On::Input(response.id);
        response.making().handle(ui, on, props, handler)
    }

    /// [`Self::response`] of a widget that `activation`'s keys left-click while it is focused, so a
    /// row of its click runs for the pointer and the keyboard alike. Only those keys'
    /// classes ([`KeyFilter::SPACE`], and [`KeyFilter::ENTER`] for a button) join the
    /// [`input_scope`](Configure::input_scope), so letter shortcuts still reach an enclosing
    /// scope, as a Qt or GTK button accepts only the keys it acts on. A held key activates once, as
    /// Qt's buttons act where `!e->isAutoRepeat()`
    /// ([`qabstractbutton.cpp`](https://github.com/qt/qtbase/blob/dev/src/widgets/widgets/qabstractbutton.cpp)).
    /// Refused: what browsers do for a held Enter on a button, as here the repeat runs the first row
    /// of the menu the press opened.
    ///
    /// A widget whose caller took the click sense away takes no activation key either, so the key
    /// and the pointer agree and an enclosing scope reads the key; it may stay a Tab stop.
    /// Refused: a key that clicks where the pointer does not.
    pub fn activation_response(&mut self, ui: &mut Recorder, activation: Activation) -> Response {
        if !self.authored().sense().contains(Sense::CLICK) {
            return self.response(ui);
        }
        let keys = match activation {
            Activation::Button => KeyFilter::SPACE.union(KeyFilter::ENTER),
            Activation::Toggle => KeyFilter::SPACE,
        };
        let scope = self.authored().input_scope().union(keys);
        self.configure().input_scope(scope);
        let response = self.response(ui);
        ui.activate_on(keys, response.id);
        response
    }

    /// Fills the padding and margin the builder left unset from `plan`, tracks the slot's
    /// [`PressEffect`](crate::PressEffect) presses for [`Self::record`] to draw, then animates
    /// toward the look. The look is returned, not stashed: a widget that wears it whole passes
    /// `Some(&look.chrome)` to [`Self::record`]; one that paints a part in it records that part.
    // Forced inline across the theme/widget codegen-unit boundary: left outlined, the resolver cost
    // 3.9% self-time in the frame bench.
    #[inline(always)]
    #[track_caller]
    pub fn wear(&mut self, ui: &mut Recorder, plan: LookPlan) -> AnimatedLook {
        let LookPlan {
            target,
            key,
            defaults:
                SlotDefaults {
                    padding,
                    margin,
                    transition,
                    press,
                },
            press: edge,
        } = plan;
        self.configure()
            .default_padding(padding)
            .default_margin(margin);
        let resolved = self.resolved(ui);
        let id = resolved.id();
        match press {
            Some(press) => {
                let list = match ui.remove_state::<PressList>(id) {
                    Some(list) => Some(list),
                    None if edge.starts() => Some(PressList::new(press)),
                    None => None,
                };
                if let Some(mut list) = list {
                    list.note(edge, ui.now(), press);
                    if !list.is_empty() {
                        ui.set_state(id, list);
                        self.ident = Ident::Pressed(resolved);
                    }
                }
            }
            // The list missed this edge, so a theme that draws presses again would play it late.
            None if !matches!(edge, PressEdge::Idle) => {
                ui.remove_state::<PressList>(id);
            }
            None => {}
        }
        let mut request = AnimationRequest::new(id, Self::LOOK_SLOT, target).with_key(key);
        // Settled or not, the value is in the request; `animate_in_place` owes the repaint.
        let _ = ui.animate_in_place(&mut request, transition);
        request.target
    }

    const fn take_presses(&mut self) -> Option<WornPresses> {
        let Ident::Pressed(resolved) = self.ident else {
            return None;
        };
        self.ident = Ident::Resolved(resolved);
        Some(WornPresses(resolved.id()))
    }

    /// Open this widget's node, run its body, and close it; the crate's one opener.
    /// `chrome` is `None` for chrome-less widgets.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` is valid, as [`Chrome`]'s setters check it; this is the door every
    /// chrome passes.
    #[track_caller]
    pub fn record<U: Recording, R>(
        mut self,
        ui: &mut U,
        chrome: Option<&Chrome>,
        body: impl FnOnce(&mut U) -> R,
    ) -> R {
        if let Some(chrome) = chrome {
            assert_paint(chrome.validate());
        }
        let resolved = self.resolved(ui.recorder());
        ui.recorder().open_node(resolved, &self.node, chrome);
        if let Some(worn) = self.take_presses() {
            worn.draw(
                ui.recorder(),
                chrome.map_or(Corners::ZERO, |chrome| chrome.corners),
            );
        }
        let r = body(ui);
        ui.recorder().close_node();
        r
    }

    /// [`Self::record`], with `material` under `chrome` where there is one: a
    /// [frame](Self::split_frame) places the widget and draws the chrome's paint over the material as
    /// one shape, and the widget, padded by the chrome's border, fills it and holds the body, whose
    /// ids scope to the widget as they do without a material.
    ///
    /// # Panics
    ///
    /// Unless the chrome and the material hold their kinds.
    #[track_caller]
    pub fn record_material<U: Recording, R>(
        mut self,
        ui: &mut U,
        chrome: Option<&Chrome>,
        material: Option<&Material>,
        body: impl FnOnce(&mut U) -> R,
    ) -> R {
        let Some(material) = material else {
            return self.record(ui, chrome, body);
        };
        let chrome = chrome.unwrap_or(&Chrome::NONE);
        // Here, as the closure below names no caller.
        assert_paint(chrome.validate());
        assert_paint(material.validate());
        let id = self.resolve(ui.recorder());
        let frame = self.split_frame(id.with("frame"));
        let paint = chrome.paint.clone().with_material(material.clone());
        // The border's room and the corners the content clips to, painting nothing.
        let inset = Chrome::rounded(
            Border::new(RgbaF32::TRANSPARENT, chrome.paint.border.width),
            chrome.corners,
        );
        frame.record(ui, None, |ui| {
            ui.recorder()
                .add_shape(Shape::rect().corners(chrome.corners), paint);
            self.record(ui, Some(&inset), body)
        })
    }

    /// Split off a frame named `id`, which places and sizes this widget in its parent; the widget
    /// fills it. For a widget that paints more than its chrome takes, under its children or around
    /// them: record the frame, and the widget last in its body.
    ///
    /// The frame, a z-stack, takes the size and its bounds, margin, alignment, position, grid cell
    /// and visibility. The widget keeps what lays out its children (its kind of panel, padding,
    /// clip, gaps, justify, child alignment, transform), its id and its input. Set all of these and
    /// [resolve](Self::resolve) the id ahead of the split: an id by call site or salt is scoped to
    /// what records around the widget, which the frame then is.
    ///
    /// ```
    /// # use palantir_core::widget::{Recorder, Widget};
    /// # use palantir_core::{Configure, RgbaF32, Shape};
    /// # fn show(mut widget: Widget, ui: &mut Recorder) {
    /// let id = widget.resolve(ui);
    /// widget.split_frame(id.with("frame")).record(ui, None, |ui| {
    ///     ui.add_shape(Shape::rect(), RgbaF32::BLACK);
    ///     widget.record(ui, None, |_| {});
    /// });
    /// # }
    /// ```
    pub fn split_frame(&mut self, id: WidgetId) -> Self {
        Self::part(id, self.node.split_frame())
    }

    /// Split off a body named `id`, which fills this widget and lays out its children. For a widget
    /// with something beside its children, as a scroll its bars.
    ///
    /// The two take what they do in [`Self::split_frame`], with the id and the input kept by this
    /// widget, the frame here.
    pub fn split_body(&mut self, id: WidgetId) -> Self {
        Self::part(id, self.node.split_body())
    }

    const fn part(id: WidgetId, node: Node) -> Self {
        Self {
            ident: Ident::Recipe(IdRecipe::Verbatim(id)),
            node,
        }
    }

    /// This kind of panel, with all else as `from` has it: its id, place, size, input and what it
    /// sets for its children. For a widget that picks its panel as it shows, after its caller
    /// configured it.
    pub const fn configured_as(self, mut from: Self) -> Self {
        from.node.mode = self.node.mode;
        from
    }

    /// [`Self::response`], then [`Self::record`], for decorative widgets; the response is read
    /// before the body resolves ids of its own.
    ///
    /// # Panics
    ///
    /// As [`Self::record`].
    #[track_caller]
    pub fn show<U: Recording, R>(
        mut self,
        ui: &mut U,
        chrome: Option<&Chrome>,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<R> {
        let response = self.response(ui.recorder());
        let inner = self.record(ui, chrome, body);
        InnerResponse { response, inner }
    }

    /// What the caller authored on this widget, for a widget whose default depends on whether
    /// the caller spoke. A view of its own, so its getters shadow no [`Configure`] setter.
    #[inline]
    pub const fn authored(&self) -> Authored<'_> {
        Authored { node: &self.node }
    }

    /// Install this grid's tracks, interned into the tree this widget records in. A layout mode
    /// packs into 16 bits, so this needs the `Ui` and can't be a [`Configure`] setter.
    ///
    /// # Panics
    ///
    /// Panics on a widget that is not a [`Self::grid`].
    #[track_caller]
    pub fn grid_tracks(&mut self, ui: &mut Recorder, rows: &[Track], cols: &[Track]) {
        let id = ui.push_grid_def(rows, cols);
        self.node.set_mode(LayoutMode::Grid(id));
    }

    /// Have `layout` put the children of this [`Self::placed`], in the size the widget gets. With a
    /// `viewport`, a [`Self::scroll`] recorded before it in the same parent, there or deeper, it
    /// also reads the extent of the content there, as this frame's layout has it.
    ///
    /// # Panics
    ///
    /// Panics on a widget that is no [`Self::placed`], and unless `viewport` names a
    /// [`Self::scroll`] or a [`Self::scroll_layers`] recorded earlier in the frame on this layer.
    /// Recording the widget panics outside a parent that holds the viewport, and with no `place_by`
    /// at all. The frame panics as it lays out where `layout` gives a rect that is not finite, or
    /// whose size is negative past what a negative margin of the child takes off it, and as
    /// [`Layout::measure`] says.
    #[track_caller]
    pub fn place_by<L: Layout<List = ()>>(
        &mut self,
        ui: &mut Recorder,
        viewport: Option<WidgetId>,
        layout: L,
    ) {
        let id = ui.push_placing(viewport, layout, []);
        self.node.set_mode(LayoutMode::Placed(id));
    }

    /// [`Self::place_by`] for a `layout` that reads a [`Layout::List`]: the entries of `list`, in
    /// their order, copied, so that the caller keeps no list for it.
    ///
    /// # Panics
    ///
    /// As [`Self::place_by`] does.
    #[track_caller]
    pub fn place_by_list<L: Layout<List = [T]>, T: NoUninit>(
        &mut self,
        ui: &mut Recorder,
        viewport: Option<WidgetId>,
        layout: L,
        list: impl IntoIterator<Item = T>,
    ) {
        let id = ui.push_placing(viewport, layout, list);
        self.node.set_mode(LayoutMode::Placed(id));
    }
}

impl Configure for Widget {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self
    }
}

/// What a caller authored on a [`Widget`], from [`Widget::authored`]: each setting as set, and
/// `None` or the setting's default where the caller stayed silent.
#[derive(Clone, Copy, Debug)]
pub struct Authored<'a> {
    node: &'a Node,
}

impl Authored<'_> {
    /// The size the caller set, or `None`.
    #[inline]
    pub const fn size(self) -> Option<SizeSpec> {
        self.node.size
    }

    /// The lower size bound the caller set, or `None`.
    #[inline]
    pub const fn min_size(self) -> Option<Size> {
        self.node.min_size
    }

    /// The upper size bound the caller set, or `None`.
    #[inline]
    pub const fn max_size(self) -> Option<Size> {
        self.node.max_size
    }

    /// The padding the caller set, or `None`.
    #[inline]
    pub const fn padding(self) -> Option<Spacing> {
        self.node.padding
    }

    /// The margin the caller set, or `None`.
    #[inline]
    pub const fn margin(self) -> Option<Spacing> {
        self.node.margin
    }

    /// The paint transform the caller authored; identity if none.
    #[inline]
    pub const fn transform(self) -> TranslateScale {
        self.node.transform
    }

    /// The `Canvas`-parent position the caller authored; `Vec2::ZERO` if none.
    #[inline]
    pub const fn pos(self) -> Vec2 {
        self.node.pos
    }

    /// The grid slot the caller named; a default [`GridCell`] means none.
    #[inline]
    pub const fn grid_cell(self) -> GridCell {
        self.node.grid
    }

    /// The sibling gap the caller set, or `None`.
    #[inline]
    pub const fn gap(self) -> Option<f32> {
        self.node.gaps.gap()
    }

    /// The line gap the caller set, or `None`.
    #[inline]
    pub const fn line_gap(self) -> Option<f32> {
        self.node.gaps.line_gap()
    }

    /// The main-axis distribution the caller set, or `None`.
    #[inline]
    pub const fn justify(self) -> Option<Justify> {
        self.node.justify
    }

    /// How the caller aligned this widget in its parent; `Auto` per axis if silent.
    #[inline]
    pub const fn align(self) -> Align {
        self.node.align
    }

    /// The child alignment the caller authored; `Auto` per axis if silent.
    #[inline]
    pub const fn child_align(self) -> Align {
        self.node.child_align
    }

    /// What the caller made this widget sense.
    #[inline]
    pub const fn sense(self) -> Sense {
        self.node.flags.sense()
    }

    /// Whether the caller disabled this widget.
    #[inline]
    pub const fn disabled(self) -> bool {
        self.node.flags.is_disabled()
    }

    /// Whether the caller made this widget focusable.
    #[inline]
    pub const fn focusable(self) -> bool {
        self.node.flags.is_focusable()
    }

    /// Whether the caller kept this widget a Tab stop ([`Configure::tab_stop`]).
    #[inline]
    pub const fn tab_stop(self) -> bool {
        self.node.flags.is_tab_stop()
    }

    /// The arrow-group axis the caller set, or `None`.
    #[inline]
    pub const fn arrow_focus(self) -> Option<Axis> {
        self.node.flags.arrow_focus()
    }

    /// The caller's Tab order key. See [`Configure::tab_idx`].
    #[inline]
    pub const fn tab_idx(self) -> i16 {
        self.node.tab_idx
    }

    /// The input scope the caller declared; empty if none.
    #[inline]
    pub const fn input_scope(self) -> KeyFilter {
        self.node.flags.key_filter()
    }

    /// The visibility the caller set; [`Visibility::Visible`] if silent.
    #[inline]
    pub const fn visibility(self) -> Visibility {
        self.node.visibility
    }

    /// The clip mode the caller set, or `None`.
    #[inline]
    pub const fn clip(self) -> Option<ClipMode> {
        self.node.clip
    }
}

/// The span [`PressParams::seed`] wraps in, seconds: the sparkle ripple reads it as a noise phase
/// in ms, which an f32 then holds to 1/128 ms.
const SEED_PERIOD_S: f64 = 64.0;

/// The live presses of a widget, by the id of the [`PressList`] row they stay in, to draw once.
#[derive(Debug)]
struct WornPresses(WidgetId);

impl WornPresses {
    /// Draw each press over what the open node painted so far, inside `corners`.
    fn draw(self, ui: &mut Recorder, corners: Corners) {
        let Self(id) = self;
        let presses = ui
            .remove_state::<PressList>(id)
            .expect("a widget that wore a live press holds its list");
        let press = presses.effect();
        for live in presses.iter() {
            let released = live
                .released_at
                .map_or(-1.0, |at| (at - live.pressed_at).as_secs_f32());
            let period = live
                .ends_at(&press)
                .map_or(press.enter, |end| end - live.pressed_at);
            let input = PressParams {
                color: press.color,
                highlight: press.highlight,
                point: live.point,
                released_seconds: released,
                enter_seconds: press.enter.as_secs_f32(),
                exit_seconds: press.exit.as_secs_f32(),
                seed: (live.pressed_at.as_secs_f64() % SEED_PERIOD_S) as f32,
                pad0: 0.0,
                pad1: 0.0,
            };
            if let Some(shape) = ui.add_shape(
                Shape::rect().corners(corners),
                EffectPaint::new(press.effect, input),
            ) {
                shape.animate(PaintAnimation::clock().with_period(period).with_repeat(
                    PaintRepeat::Once {
                        started_at: live.pressed_at,
                    },
                ));
            }
        }
        ui.set_state(id, presses);
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::input::key_class::KeyFilter;
    use crate::scene::id_recipe::IdRecipe;
    use crate::widget_core::configure::Configure;
    use crate::widget_core::widget::{Ident, Widget};

    /// How `widget`, which no contact with `Ui` resolved yet, takes its id.
    pub fn id_recipe(widget: &Widget) -> IdRecipe {
        match widget.ident {
            Ident::Recipe(recipe) => recipe,
            Ident::Resolved(resolved) | Ident::Pressed(resolved) => {
                panic!("{:?} is resolved already", resolved.id())
            }
        }
    }

    /// Make `widget` an overlay's claim on its layer, as `OverlayScope::claim` makes a root: a scope
    /// that takes every key and cuts the planes below off.
    pub fn claim_layer(widget: &mut Widget) {
        widget
            .configure()
            .input_scope(KeyFilter::ALL)
            .node
            .flags
            .set_blocks_below(true);
    }
}

#[cfg(test)]
mod tests;
