//! The scrolling viewport: the widget, its retained offset and zoom ([`scroll_state`]), bar
//! geometry and drag handling ([`bars`]), and zoom policy ([`zoom_config`]).
//!
//! Every pass resolves against the arranged geometry of the one before ([`ScrollGeometry`]), and a
//! settled offset its own layout leaves out of reach takes another ([`ScrollHold`]).

pub(crate) mod bars;
pub(crate) mod scroll_state;
mod viewports;
pub(crate) mod zoom_config;

use crate::display::Display;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::scroll_delta::page_step;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::math::domain::{self, vec2};
use crate::primitives::paint::chrome::Chrome;
use crate::scene::node::Node;
use crate::scene::scrollbars_def::{BarGeometry, PanBand, ScrollBounds, ScrollbarsDef};
use crate::theme::scrollbar::ScrollbarTheme;
use crate::ui::layout_reads::ScrollHold;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::{AxisEnd, AxisKeys};
use crate::widgets::scroll::bars::{BarMode, Bars};
use crate::widgets::scroll::scroll_state::{ScrollState, WheelPan};
use crate::widgets::scroll::viewports::{Viewport, Viewports};
use crate::widgets::scroll::zoom_config::{ZoomConfig, ZoomModifier, ZoomPivot};
use glam::Vec2;

/// What a scroll authored that its geometry needs, and nothing measured.
#[derive(Copy, Clone, Debug)]
struct ScrollFrame {
    axes: ScrollAxes,
    reserve: Spacing,
    padding: Spacing,
    content_margin: Spacing,
    bar_thickness: f32,
    min_thumb: f32,
}

impl ScrollFrame {
    /// The geometry of the scroll `id` now, arranged at `outer` last frame: that frame's content,
    /// and the offset and zoom its state holds.
    fn measure(self, ui: &Recorder, id: WidgetId, outer: Option<Rect>) -> ScrollGeometry {
        let start = ui.state::<ScrollState>(id).copied().unwrap_or_default();
        let viewport_id = Scroll::viewport_id(id);
        ScrollGeometry {
            outer,
            content: ui.scroll_content(viewport_id),
            content_margin: self.content_margin,
            bars: ScrollbarsDef {
                content: viewport_id,
                offset: start.offset(),
                zoom: start.zoom(),
                axes: self.axes,
                reserve: self.reserve,
                padding: self.padding,
                bar_thickness: self.bar_thickness,
                min_thumb: self.min_thumb,
            },
        }
    }
}

/// What one scroll frame resolves against, read from last frame's layout before any input
/// applies, so pan, zoom and both bars agree on the box.
#[derive(Copy, Clone, Debug)]
struct ScrollGeometry {
    /// Where the scroll was arranged, `None` before its first layout.
    outer: Option<Rect>,
    content: Size,
    content_margin: Spacing,
    /// The bar overlay's definition at the frame's starting offset and zoom; its gutter and the
    /// user's padding deflate the viewport.
    bars: ScrollbarsDef,
}

impl ScrollGeometry {
    /// The box an offset is solved in, `None` where there is none to hold it: before the first
    /// layout, and while the scroll has no size on a panned axis, as a collapsed one.
    fn bounds(&self) -> Option<ScrollBounds> {
        self.bars
            .bounds(self.outer?.size, self.content, self.content_margin)
    }

    /// The layout-space corner of the content at offset 0, of a scroll that has [`Self::bounds`].
    fn corner(&self) -> Vec2 {
        let outer = self.outer.expect("bounds come from an arranged box");
        outer.min + self.bars.content_origin()
    }

    /// Where `rect`, in layout space, starts in the content scaled by the zoom.
    fn content_pos(&self, rect: Rect) -> Vec2 {
        (rect.min - self.corner()) * self.bars.zoom
    }

    /// The pan that brings `rect`, in layout space, into the viewport on each panned axis; none
    /// without a box.
    fn reveal_pan(&self, rect: Rect) -> Vec2 {
        let Some(ScrollBounds { viewport, .. }) = self.bounds() else {
            return Vec2::ZERO;
        };
        let ScrollbarsDef {
            offset, zoom, axes, ..
        } = self.bars;
        let pos = self.content_pos(rect);
        let along = |axis: Axis| {
            if !axes.pans(axis) {
                return 0.0;
            }
            let start = axis.main_v(pos);
            scroll_state::reveal_pan(
                start..start + axis.main(rect.size) * zoom,
                axis.main_v(offset),
                axis.main(viewport),
            )
        };
        Vec2::new(along(Axis::X), along(Axis::Y))
    }

    /// `rect`, in layout space, where the viewport shows it at `offset`.
    fn shown_at(&self, rect: Rect, offset: Vec2) -> Rect {
        Rect {
            min: self.corner() + self.content_pos(rect) - offset,
            size: rect.size.scaled_by(self.bars.zoom),
        }
    }

    const fn bars_at(&self, state: &ScrollState) -> ScrollbarsDef {
        ScrollbarsDef {
            offset: state.offset(),
            zoom: state.zoom(),
            ..self.bars
        }
    }

    fn content_inset(&self) -> Vec2 {
        let [left, top, _, _] = self.bars.padding.to_array();
        Vec2::new(left, top)
    }

    /// Whether `pointer`, in the scroll's own space, is inside the outer box.
    fn holds(&self, pointer: Vec2) -> bool {
        self.outer.is_some_and(|outer| {
            let own = Rect {
                min: Vec2::ZERO,
                size: outer.size,
            };
            own.contains(pointer)
        })
    }

    /// The viewport's center in the outer box, `None` before the scroll's first layout.
    fn viewport_center(&self) -> Option<Vec2> {
        let viewport = self.bars.viewport(self.outer?.size);
        Some(self.bars.content_origin() + Vec2::from(viewport) * 0.5)
    }

    fn thumb(&self, axis: Axis, state: &ScrollState) -> Option<BarGeometry> {
        self.bars_at(state)
            .thumb(axis, self.outer?.size, self.content)
    }
}

#[derive(Copy, Clone, Debug)]
struct ScrollInput {
    pan_delta: Vec2,
    zoom_delta: f32,
    pivot: Option<Vec2>,
}

/// The keys one scroll takes this frame, along each axis it is the one to move.
#[derive(Copy, Clone, Debug, Default)]
struct ScrollKeys {
    x: Option<AxisKeys>,
    y: Option<AxisKeys>,
}

impl ScrollKeys {
    /// The keys of the scroll `id`. Home and End go sideways only where nothing around focus moves
    /// up and down.
    fn of(ui: &Recorder, viewports: &Viewports, id: WidgetId) -> Self {
        if !ui.holds_keys(id) {
            return Self::default();
        }
        let down = viewports.key_owner(ui, Axis::Y);
        let sideways = match down {
            Some(_) => AxisKeys::SCROLL_X,
            None => AxisKeys::SCROLL_X_ALONE,
        };
        Self {
            x: (viewports.key_owner(ui, Axis::X) == Some(id)).then_some(sideways),
            y: (down == Some(id)).then_some(AxisKeys::SCROLL_Y),
        }
    }
}

/// The two `Widget`s a `Scroll` records: an outer `ZStack` (sizing, placement, interaction
/// flags) and an inner viewport (`Scroll` layout, padding, clip, panel knobs).
#[derive(Debug)]
struct ScrollWrappers {
    outer: Widget,
    inner: Widget,
}

impl ScrollWrappers {
    /// Split a user `Scroll` into outer/inner wrappers. The destructure is exhaustive, so a new
    /// `Node` field must be given a side. `Scroll::show` patches the per-frame inner fields and
    /// the ids.
    #[track_caller]
    fn split(widget: &Widget, axes: ScrollAxes) -> Self {
        let Node {
            mode: _,
            size,
            min_size,
            max_size,
            padding,
            margin,
            clip,
            gaps,
            justify,
            align,
            child_align,
            pos,
            grid,
            // Interaction only: an authored clip stays in `clip` until `Node::cols`.
            flags,
            visibility,
            transform,
            tab_idx,
        } = widget.node;
        assert!(
            transform == TranslateScale::IDENTITY,
            "a `Scroll` owns its descendants' transform: transform a parent instead",
        );

        let mut outer = Widget::zstack();
        outer.node = Node {
            size,
            min_size,
            max_size,
            margin,
            align,
            pos,
            grid,
            flags,
            visibility,
            tab_idx,
            ..outer.node
        };
        let mut inner = Widget::scroll(axes);
        inner.node = Node {
            size: Some(SizeSpec::new(Sizing::FILL, Sizing::FILL)),
            padding,
            clip,
            gaps,
            justify,
            child_align,
            ..inner.node
        };
        Self { outer, inner }
    }
}

/// Scroll viewport, built by [`Scroll::vertical`], [`Scroll::horizontal`] or [`Scroll::both`].
///
/// Panned axes measure as `INF` so children report their natural extent. Wheel input pans via a
/// record-time `transform` using the previous frame's clamp. The viewport senses the wheel only
/// on axes its content overflows, so the other axis reaches the container behind it; a
/// [`zoomable`](Self::zoomable) one senses both. Bar placement is chosen via [`BarMode`].
///
/// **A scroll owns its descendants' transform**, which is its pan and zoom. An authored
/// [`transform`](Configure::transform) is a contract violation: transform a parent instead.
///
/// **In a stack, a scroll gives way to its siblings.** A `Hug` scroll can shrink to nothing on
/// its panned axis. A `Fill` scroll also grows into space no sibling wants, except in a `Hug`
/// stack, where it is empty. A `Fixed` one keeps its size, and what does not fit overflows.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Scroll<'a> {
    widget: Widget,
    axes: ScrollAxes,
    style: Option<&'a ScrollbarTheme>,
    zoom: Option<ZoomConfig>,
    chrome: Option<Chrome>,
    bar_mode: BarMode,
    content_margin: Spacing,
    pan_request: Vec2,
    zoom_request: ZoomFactor,
    reveal: Option<WidgetId>,
    reveal_first: Option<WidgetId>,
}

impl<'a> Scroll<'a> {
    /// Scrolls up and down only.
    #[track_caller]
    pub fn vertical() -> Self {
        Self::with_axes(ScrollAxes::VERTICAL)
    }

    /// Scrolls left and right only.
    #[track_caller]
    pub fn horizontal() -> Self {
        Self::with_axes(ScrollAxes::HORIZONTAL)
    }

    /// Scrolls on both axes; required by [`Self::zoomable`].
    #[track_caller]
    pub fn both() -> Self {
        Self::with_axes(ScrollAxes::BOTH)
    }

    #[track_caller]
    fn with_axes(axes: ScrollAxes) -> Self {
        Self {
            widget: Widget::scroll(axes).sense(Sense::SCROLL),
            axes,
            style: None,
            zoom: None,
            chrome: None,
            bar_mode: BarMode::Reserved,
            content_margin: Spacing::default(),
            pan_request: Vec2::ZERO,
            zoom_request: ZoomFactor::ONE,
            reveal: None,
            reveal_first: None,
        }
    }

    /// Pan the viewport by `delta` logical pixels on the frame this is shown, through the wheel's
    /// clamp and rubber band. Reads no pointer or hover, and composes with a same-frame wheel and
    /// further calls.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `delta` are [offsets](crate::widget::domain::is_offset).
    #[track_caller]
    pub fn pan_by(mut self, delta: Vec2) -> Self {
        self.pan_request += vec2::offset(delta);
        self
    }

    /// Pan, on the frame this is shown, to bring `child`'s last-frame rect into the viewport on
    /// each panned axis, as the web's `scrollIntoView({block: "nearest"})` and Qt's
    /// `ensureWidgetVisible` do: none while it is in view or covers the viewport, else the edge
    /// it crosses aligns with the viewport's, or its other edge when it is longer than the
    /// viewport. Every scroll between this one and `child` pans as well, innermost first. Goes
    /// through [`Self::pan_by`]'s clamp, and does nothing before `child` has a rect.
    pub const fn reveal(mut self, child: WidgetId) -> Self {
        self.reveal = Some(child);
        self
    }

    /// [`Self::reveal`] of `child` once, on the first pass it has a rect, unless focus reveals
    /// another then; the scroll the user makes after it stays. Until then it asks for the pass that
    /// has one, so a scroll that opens paints first at `child`.
    pub(crate) const fn reveal_first(mut self, child: Option<WidgetId>) -> Self {
        self.reveal_first = child;
        self
    }

    /// Multiply the zoom by `factor` on the frame this is shown, through the wheel's
    /// clamp and [`ZoomPivot`]. Ignored without [`Self::zoomable`]; calls compose.
    pub fn zoom_by(mut self, factor: ZoomFactor) -> Self {
        self.zoom_request = self.zoom_request.combine(factor);
        self
    }

    /// Per-instance override of [`Theme::scrollbar`](crate::Theme::scrollbar).
    pub fn style(mut self, s: impl Into<Option<&'a ScrollbarTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Set the scrollbar layout mode; see [`BarMode`].
    pub const fn bar_mode(mut self, mode: BarMode) -> Self {
        self.bar_mode = mode;
        self
    }

    /// [`BarMode::Overlay`]: bars paint over content and reserve no gutter.
    pub const fn overlay_bars(self) -> Self {
        self.bar_mode(BarMode::Overlay)
    }

    /// [`BarMode::Hidden`]: no bars; pan, wheel and zoom still work.
    pub const fn hidden_bars(self) -> Self {
        self.bar_mode(BarMode::Hidden)
    }

    /// Extends the offset clamp on each side without changing the recorded `content` size:
    /// invisible overscroll, no gutter. `left`/`top` open a negative-offset band,
    /// `right`/`bottom` the positive one.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [length lane](crate::widget::domain::is_length_lane).
    #[track_caller]
    pub fn content_margin(mut self, m: impl Into<Spacing>) -> Self {
        let m = m.into();
        for edge in m.to_array() {
            domain::length(edge);
        }
        self.content_margin = m;
        self
    }

    /// Let the viewport zoom under a default [`ZoomConfig`]; shorthand for [`Self::zoom_config`].
    ///
    /// # Panics
    ///
    /// As [`Self::zoom_config`].
    #[track_caller]
    pub fn zoomable(self) -> Self {
        self.zoom_config(ZoomConfig::default())
    }

    /// Let the viewport zoom under `config`'s range, step, modifier and pivot.
    ///
    /// # Panics
    ///
    /// Panics unless the scroll pans on both axes ([`Scroll::both`]): content escaping
    /// across a single axis has no way back.
    #[track_caller]
    pub fn zoom_config(mut self, config: ZoomConfig) -> Self {
        assert!(
            self.axes.pans(Axis::X) && self.axes.pans(Axis::Y),
            "a zoomable scroll must pan on both axes",
        );
        self.zoom = Some(config);
        self.add_sense(Sense::PINCH)
    }

    /// The pan this frame's `keys` ask of a scroll with focus within it: along each axis a line a
    /// step, the wheel's line, a page a page, and the end keys past the farthest offset, which the
    /// clamp lands on. A page is Chromium's `ScrollableArea::PageStep`, the larger of 87.5 % of the
    /// view and the view less 40 px.
    ///
    /// Read as presses no scope on the focus path claims, so a focused field or arrow group keeps
    /// its arrows. Refused: a scope of the scroll's own, which takes a key class whole and so
    /// would swallow an app's Alt+arrow chords whenever focus sat inside a scroll.
    fn key_pan(
        &mut self,
        ui: &mut Recorder,
        keys: ScrollKeys,
        bounds: ScrollBounds,
        zoom: f32,
    ) -> Vec2 {
        let line_px = ui.theme().text.font().line_height;
        let margins = bounds.content_margin.sums();
        let mut pan = Vec2::ZERO;
        for (axis, keys) in [(Axis::X, keys.x), (Axis::Y, keys.y)] {
            let Some(keys) = keys else {
                continue;
            };
            let travel = keys.read(&mut self.widget, ui);
            let view = axis.main(bounds.viewport);
            let reach = (axis.main(bounds.content) + axis.main(margins)) * zoom + view;
            let along = match travel.end {
                Some(AxisEnd::Start) => -reach,
                Some(AxisEnd::End) => reach,
                None => travel.steps as f32 * line_px + travel.pages as f32 * page_step(view),
            };
            pan += axis.compose_point(along, 0.0);
        }
        pan
    }

    /// Route this frame's wheel / trackpad / pinch input into a pan delta and zoom step. The
    /// wheel pans or zooms, never both: a matching modifier turns notches into a zoom factor
    /// (positive `notches.y` zooms out) and suppresses the pan. `pivot` resolves only when a step
    /// lands, on the viewport center where the pointer is off the widget.
    fn read_input(
        &self,
        ui: &Recorder,
        response: &Response,
        geometry: ScrollGeometry,
    ) -> ScrollInput {
        // Line step for wheel to pixel conversion, from the theme's default text size.
        let line_px = ui.theme().text.font().line_height;
        let scroll = response.scroll;
        let viewport = geometry
            .bounds()
            .map_or(Size::ZERO, |bounds| bounds.viewport);
        let pan_raw = scroll.pan(line_px, viewport);
        // `CTRL` is the primary command modifier: Cmd on macOS, Ctrl elsewhere.
        let mods = ui.peek_modifiers();
        let wheel_zooms = self.zoom.is_some_and(|config| match config.modifier() {
            ZoomModifier::Ctrl => mods.contains(Modifiers::CTRL),
            ZoomModifier::Always => true,
            ZoomModifier::PinchOnly => false,
        });
        let (pan_delta, wheel_factor) = match self.zoom.filter(|_| wheel_zooms) {
            Some(config) => (Vec2::ZERO, scroll.wheel_zoom(config.step(), line_px)),
            None => (pan_raw, ZoomFactor::ONE),
        };
        // Authored requests join the pointer's; a zooming wheel leaves `pan_delta` zero.
        let pan_delta = pan_delta + self.pan_request;
        let zoom_delta = scroll.zoom.combine(wheel_factor).combine(self.zoom_request);

        let center = geometry.viewport_center();
        let zoom_changed = !domain::is_approx_zero(zoom_delta.get() - 1.0);
        let pivot = zoom_changed
            .then(
                || match self.zoom.map_or(ZoomPivot::Pointer, ZoomConfig::pivot) {
                    ZoomPivot::Pointer => response
                        .pointer_local
                        .filter(|&pointer| geometry.holds(pointer))
                        .or(center),
                    ZoomPivot::Center => center,
                },
            )
            .flatten();

        ScrollInput {
            pan_delta,
            zoom_delta: zoom_delta.get(),
            pivot,
        }
    }

    fn bars_theme<'u>(&'u self, ui: &'u Recorder) -> &'u ScrollbarTheme {
        self.style.unwrap_or_else(|| &ui.theme().scrollbar)
    }

    pub(crate) fn viewport_id(id: WidgetId) -> WidgetId {
        id.with("viewport")
    }

    fn frame(&self, ui: &Recorder) -> ScrollFrame {
        let theme = self.bars_theme(ui);
        ScrollFrame {
            axes: self.axes,
            reserve: self.bar_mode.gutter(self.axes, theme),
            padding: self.widget.authored().padding().unwrap_or(Spacing::ZERO),
            content_margin: self.content_margin,
            bar_thickness: theme.thickness,
            min_thumb: theme.min_thumb,
        }
    }

    /// The band this scroll's input pans in.
    const fn band(&self) -> PanBand {
        if self.zoom.is_some() {
            PanBand::ZoomRubberBand
        } else {
            PanBand::Natural
        }
    }

    /// Fold one frame of routed input into the retained offset and zoom. Order matters: the
    /// stored offset and zoom are brought inside what this frame authors first, then the
    /// pivot-anchored zoom moves the offset, so it runs before the pan. With no box to settle in,
    /// the offset is held as it is.
    fn apply_input(&self, state: &mut ScrollState, input: ScrollInput, geometry: ScrollGeometry) {
        state.coerce_axes(self.axes);
        state.coerce_zoom(self.zoom);
        if let (Some(config), Some(pivot)) = (self.zoom, input.pivot) {
            state.apply_zoom(
                config,
                pivot - geometry.bars.content_origin(),
                input.zoom_delta,
            );
        }
        let Some(bounds) = geometry.bounds() else {
            state.pan_boxless(self.axes, input.pan_delta);
            return;
        };
        let band = self.band();
        state.apply_wheel_pan(WheelPan {
            bounds,
            axes: self.axes,
            delta: input.pan_delta,
            band,
        });
        state.settle(bounds, band);
    }

    /// The outer/inner pair actually recorded. The gutter lives on `inner.margin`, not outer's
    /// padding, so the overlay can reach into it. [`ScrollWrappers::split`] routes the static
    /// half; this adds the per-frame half.
    fn wrappers(
        &self,
        scroll_id: WidgetId,
        geometry: ScrollGeometry,
        state: ScrollState,
        display: Display,
    ) -> ScrollWrappers {
        // Inner owns the clip, pan transform, padding and `Scroll` layout mode. A `Hug` panned
        // axis sets a fit bit so the scroll sizes to its content (capped by `max_size`/available);
        // `Fill`/`Fixed` stay content-independent.
        let user = self.widget.authored().size().unwrap_or_default();
        let axes = self.axes.fit_content(user);
        let ScrollWrappers { outer, inner } = ScrollWrappers::split(&self.widget, axes);
        let mut inner = inner.id(scroll_id);
        inner
            .configure()
            .margin(geometry.bars.reserve)
            .transform(state.transform(geometry.content_inset(), display));
        ScrollWrappers { outer, inner }
    }

    /// Record the viewport, its `body`, and the scrollbars. The response is for the caller's
    /// node, wrapping both surface and bars.
    ///
    /// # Panics
    ///
    /// Panics if the caller set a [`transform`](Configure::transform): a scroll owns its
    /// descendants' transform.
    #[track_caller]
    pub fn show<U: Recording, R>(
        mut self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<R> {
        self.widget.configure().default_clip(ClipMode::Rect);
        // The caller's salt names the outer wrapper but the arriving node is the viewport, and the
        // wrappers need the id first: resolve here, outer takes it later. Through
        // `Widget::response`, so a scroll disabled this frame reads no wheel.
        let response = self.widget.response(ui.recorder());
        let id = response.id;
        // Input routes by `Sense::SCROLL` on the outer ZStack, so wheel over the gutter pans.
        let scroll_id = Self::viewport_id(id);

        let frame = self.frame(ui.recorder());
        let geometry = frame.measure(ui.recorder(), id, response.layout_rect);
        let bounds = geometry.bounds();
        // Keyboard focus that moves to a descendant reveals it once, as GTK's `ScrolledWindow` and
        // WinUI's `BringIntoView` do, so Tab never lands on a widget out of view; a click that
        // focuses a widget half in view leaves the content where the pointer found it.
        let focus = ui
            .recorder()
            .focused()
            .filter(|&focused| focused != id && ui.recorder().is_focus_within(id));
        let last = ui
            .recorder()
            .state::<ScrollState>(id)
            .copied()
            .unwrap_or_default();
        if self.reveal.is_none() && focus != last.focus_seen && ui.recorder().is_focus_visible() {
            self.reveal = focus;
        }
        let mut first_revealed = last.first_revealed;
        if let Some(child) = self.reveal_first.filter(|_| !first_revealed) {
            first_revealed = response.layout_rect.is_some()
                && ui.recorder().response_for(child).layout_rect.is_some();
            if first_revealed {
                self.reveal.get_or_insert(child);
            } else {
                ui.recorder().request_relayout();
            }
        }
        let viewport = Viewport {
            id,
            frame,
            band: self.band(),
        };
        let keys = ui.with_singleton::<Viewports, _>(|ui, viewports| {
            viewports.note(ui.recorder().pass_stamp(), viewport);
            if let Some(child) = self.reveal
                && let Some(rect) = viewports.reveal_between(ui.recorder(), id, child)
            {
                self.pan_request += geometry.reveal_pan(rect);
            }
            ScrollKeys::of(ui.recorder(), viewports, id)
        });
        if !response.disabled
            && let Some(bounds) = bounds
        {
            let keyed = self.key_pan(ui.recorder(), keys, bounds, geometry.bars.zoom);
            self.pan_request += keyed;
        }
        let input = self.read_input(ui.recorder(), &response, geometry);
        let bars = (self.bar_mode != BarMode::Hidden).then(|| {
            let ui = ui.recorder();
            let theme = self.bars_theme(ui);
            Bars::read(ui, &response, theme)
        });

        let scale = ui.recorder().arranged_scale();
        let state = ui.with_state::<ScrollState, _>(id, |_, state| {
            state.focus_seen = focus;
            state.first_revealed = first_revealed;
            self.apply_input(state, input, geometry);
            if let Some(bars) = &bars {
                bars.drive(state, geometry, scale);
            }
            *state
        });
        if state.offset() != Vec2::ZERO {
            ui.recorder().hold_scroll(ScrollHold {
                outer: id,
                bars: geometry.bars_at(&state),
                content_margin: self.content_margin,
                band: self.band(),
            });
        }
        let pans = if let Some(bounds) = bounds {
            state.wheel_sense(bounds, self.axes, self.band())
        } else {
            // With no box to tell what overflows, every axis the scroll pans.
            let mut declared = Sense::NONE;
            for axis in [Axis::X, Axis::Y] {
                declared.set(ScrollState::sense_along(axis), self.axes.pans(axis));
            }
            declared
        };
        let sense = self.widget.authored().sense();
        self.widget
            .configure()
            .sense(sense.difference(Sense::SCROLL.difference(pans)));

        let ScrollWrappers { outer, inner } =
            self.wrappers(scroll_id, geometry, state, ui.recorder().display());
        let inner_chrome = self.chrome;
        let inner_value = outer.id(id).record(ui, None, |ui| {
            let inner_value = inner.record(ui, inner_chrome.as_ref(), body);
            if let Some(bars) = &bars {
                bars.record(ui.recorder(), geometry.bars_at(&state));
            }
            inner_value
        });

        InnerResponse {
            // Eager: the caller usually reads a field, and only `focused` can change in the body.
            response: Response {
                focused: ui.recorder().focused() == Some(id),
                ..response
            },
            inner: inner_value,
        }
    }
}

impl Scroll<'_> {
    /// Paint `chrome` as the inner surface's chrome, under children and bars. Unlike
    /// `Panel`/`Grid`/`Popup`, unset does not fall back to `theme.panel_chrome`.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub const fn chrome(mut self, chrome: Chrome) -> Self {
        chrome.validate();
        self.chrome = Some(chrome);
        self
    }
}

impl Scroll<'_> {
    /// Where the scroll with id `id` is panned to: the viewport's top-left in content
    /// pixels at its zoom. Zero before its first frame.
    pub fn offset(window: &Window, id: WidgetId) -> Vec2 {
        window
            .state::<ScrollState>(id)
            .map_or(Vec2::ZERO, ScrollState::offset)
    }

    /// Pan the scroll with id `id` to `offset`, read as [`Self::offset`] reads it, from its
    /// next frame. A scroll that does not zoom clamps it into the range its content allows, once it
    /// has a size to clamp in: one collapsed holds the offset, and clamps it the frame after it
    /// shows. One that zooms does so only where none of its content would show. An axis the scroll
    /// does not pan takes none.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `offset` are [offsets](crate::widget::domain::is_offset).
    #[track_caller]
    pub fn set_offset(ui: &mut Recorder, id: WidgetId, offset: Vec2) {
        let offset = vec2::offset(offset);
        ui.with_state::<ScrollState, _>(id, |_, state| state.set_offset(offset));
    }

    /// The zoom of the scroll with id `id`: one before its first frame, and for a scroll that
    /// does not zoom.
    pub fn zoom(window: &Window, id: WidgetId) -> f32 {
        window
            .state::<ScrollState>(id)
            .map_or(1.0, ScrollState::zoom)
    }

    /// Zoom the scroll with id `id` to `zoom`, read as [`Self::zoom`] reads it, holding the
    /// content point at the viewport's corner still. From its next frame the scroll clamps it
    /// into its [`ZoomConfig`]'s range, and one that does not zoom returns to 1. Until then a zoom
    /// under 1e-9 or over 1e9 is held at that bound.
    ///
    /// # Panics
    ///
    /// Panics unless `zoom` is [positive](crate::widget::domain::is_positive).
    #[track_caller]
    pub fn set_zoom(ui: &mut Recorder, id: WidgetId, zoom: f32) {
        let zoom = domain::positive(zoom);
        ui.with_state::<ScrollState, _>(id, |_, state| state.set_zoom(zoom));
    }
}

impl Configure for Scroll<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
