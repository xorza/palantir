//! The scrolling viewport: the widget, its retained offset and zoom ([`scroll_state`]), bar
//! geometry and drag handling ([`bars`]), and zoom policy ([`zoom_config`]).
//!
//! Input moves the offset ahead of the record ([`scroll_moves`]), in the box the last frame
//! arranged. Every pass resolves against the arranged geometry of the one before
//! ([`ScrollGeometry`]), and a settled offset its own layout leaves out of reach takes another
//! ([`Viewport::rests_at`]).

pub(crate) mod scrollbar_theme;

pub(crate) mod bars;
pub(crate) mod pan_axes;
mod scroll_moves;
pub(crate) mod scroll_state;
pub(crate) mod scrollbars_def;
mod viewports;
pub(crate) mod zoom_config;

use std::convert::Infallible;

use crate::layouts::stack::Stack;
use glam::{BVec2, Vec2};

use crate::domain;
use crate::domain::vec2;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::scroll::bars::{BarMode, Bars};
use crate::widgets::scroll::pan_axes::PanAxes;
use crate::widgets::scroll::scroll_moves::ScrollMoves;
use crate::widgets::scroll::scroll_state::{Asked, AskedReveal, ScrollState};
use crate::widgets::scroll::scrollbar_theme::ScrollbarTheme;
use crate::widgets::scroll::scrollbars_def::{BarGeometry, ScrollBounds, ScrollbarsDef};
use crate::widgets::scroll::viewports::{Viewport, Viewports};
use crate::widgets::scroll::zoom_config::ZoomConfig;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Widget, WidgetLayout};
use palantir_core::{
    Align, Axis, Chrome, ClipMode, Configure, Layers, Recording, Rect, Response, Sense, Size,
    Sizing, Spacing, TranslateScale, UiCommands, WidgetId, Window, ZoomFactor,
};

/// What a scroll authored that its geometry needs, and nothing measured.
#[derive(Copy, Clone, Debug)]
struct ScrollFrame {
    axes: PanAxes,
    reserve: Spacing,
    padding: Spacing,
    inset: Spacing,
    content_margin: Spacing,
    bar_thickness: f32,
    min_thumb: f32,
}

/// Whether the layout holds a scroll and `child` of it, so that the one can pan to the other.
fn are_placed(&(scroll, child): &(WidgetId, WidgetId), window: &Window) -> bool {
    window.layout_rect(scroll).is_some() && window.layout_rect(child).is_some()
}

impl ScrollFrame {
    /// The geometry of the scroll `id` as `window` last arranged it, with the offset and the zoom
    /// `state` holds.
    fn measure(self, window: &Window, id: WidgetId, state: &ScrollState) -> ScrollGeometry {
        ScrollGeometry {
            outer: window.layout_rect(id),
            content: window
                .scroll_content(Scroll::viewport_id(id))
                .unwrap_or(Size::ZERO),
            content_margin: self.content_margin,
            bars: ScrollbarsDef {
                offset: state.offset(),
                zoom: state.zoom(),
                axes: self.axes,
                reserve: self.reserve,
                padding: self.padding,
                inset: self.inset,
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
    /// What the bars are placed from at the frame's starting offset and zoom; its gutter and the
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

    /// The pan that brings `rect`, in layout space, into the uncovered part of the viewport on each
    /// panned axis; none without a box.
    fn reveal_pan(&self, rect: Rect) -> Vec2 {
        let Some(ScrollBounds { viewport, .. }) = self.bounds() else {
            return Vec2::ZERO;
        };
        let ScrollbarsDef {
            offset, zoom, axes, ..
        } = self.bars;
        let pos = self.content_pos(rect);
        let from = offset + self.bars.clear_origin();
        let clear = self.bars.clear_of(viewport);
        let along = |axis: Axis| {
            if !axes.pans(axis) {
                return 0.0;
            }
            let start = axis.main_v(pos);
            scroll_state::reveal_pan(
                start..start + axis.main(rect.size) * zoom,
                axis.main_v(from),
                axis.main(clear),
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

    /// The center of the viewport's uncovered part in the outer box, `None` before the scroll's
    /// first layout.
    fn viewport_center(&self) -> Option<Vec2> {
        let clear = self.bars.clear_of(self.bars.viewport(self.outer?.size));
        let origin = self.bars.content_origin() + self.bars.clear_origin();
        Some(origin + Vec2::from(clear) * 0.5)
    }

    fn thumb(&self, axis: Axis, state: &ScrollState) -> Option<BarGeometry> {
        self.bars_at(state)
            .thumb(axis, self.outer?.size, self.content)
    }
}

/// The view [`Scroll::held_at`] shows.
#[derive(Copy, Clone, Debug)]
struct HeldView {
    offset: Vec2,
    zoom: f32,
}

/// What input or the app asks of a scroll at once: a zoom, and a pan after it.
#[derive(Copy, Clone, Debug)]
struct PanZoom {
    pan: Vec2,
    zoom: ZoomFactor,
    /// The pointer in the scroll's own space, which a zoom may pivot on.
    pointer: Option<Vec2>,
}

/// Scroll viewport, built by [`Scroll::vertical`], [`Scroll::horizontal`] or [`Scroll::both`].
///
/// Panned axes measure as `INF` so children report their natural extent. The wheel, the keys and
/// the bars pan ahead of the record, in the range the last frame's layout gives. The viewport
/// senses the wheel only on axes its content overflows, so the other axis reaches the container
/// behind it; one with a [`zoom_config`](Self::zoom_config) senses both. Bar placement is chosen via
/// [`BarMode`].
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
    axes: PanAxes,
    /// Between the children, where it pans one axis.
    gap: f32,
    child_align: Align,
    style: Option<&'a ScrollbarTheme>,
    zoom: Option<ZoomConfig>,
    chrome: Option<Chrome>,
    bar_mode: BarMode,
    inset: Spacing,
    content_margin: Spacing,
    held: Option<HeldView>,
    reveal: Option<WidgetId>,
    reveal_first: Option<WidgetId>,
}

impl<'a> Scroll<'a> {
    /// Scrolls up and down only.
    #[track_caller]
    pub fn vertical() -> Self {
        Self::over(PanAxes::Vertical)
    }

    /// Scrolls left and right only.
    #[track_caller]
    pub fn horizontal() -> Self {
        Self::over(PanAxes::Horizontal)
    }

    /// Scrolls on both axes; required by [`Self::zoom_config`].
    #[track_caller]
    pub fn both() -> Self {
        Self::over(PanAxes::Both)
    }

    #[track_caller]
    fn over(axes: PanAxes) -> Self {
        let pans = BVec2::new(axes.pans(Axis::X), axes.pans(Axis::Y));
        Self {
            widget: Widget::new().pans(pans).sense(Sense::SCROLL),
            axes,
            gap: 0.0,
            child_align: Align::default(),
            style: None,
            zoom: None,
            chrome: None,
            bar_mode: BarMode::Reserved,
            inset: Spacing::ZERO,
            content_margin: Spacing::default(),
            held: None,
            reveal: None,
            reveal_first: None,
        }
    }

    /// Show the content from `offset`, read as [`Self::offset`] reads it, at `zoom`, whatever the
    /// person or the app moved the scroll to since, clamped as [`Self::set_offset`] and
    /// [`Self::set_zoom`] clamp. For a view that follows something else, as one that fits its
    /// content to a viewport that changes; an app that lets go at the first wheel [hears
    /// it](palantir_core::Response::on_scroll). As egui's
    /// [`ScrollArea::scroll_offset`](https://docs.rs/egui/latest/egui/containers/scroll_area/struct.ScrollArea.html#method.scroll_offset).
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `offset` are [offsets](palantir_core::widget::domain::is_offset)
    /// and `zoom` is [positive](palantir_core::widget::domain::is_positive).
    #[track_caller]
    pub const fn held_at(mut self, offset: Vec2, zoom: f32) -> Self {
        self.held = Some(HeldView {
            offset: vec2::offset(offset),
            zoom: domain::positive(zoom),
        });
        self
    }

    /// [`Self::reveal`] of `child` by this record, for a widget whose own record finds what to
    /// show.
    pub(crate) const fn revealing(mut self, child: Option<WidgetId>) -> Self {
        self.reveal = child;
        self
    }

    /// [`Self::revealing`] `child` once, on the first pass it has a rect, unless focus reveals
    /// another then; the scroll the user makes after it stays. Until then it asks for the pass that
    /// has one, so a scroll that opens paints first at `child`.
    pub(crate) const fn reveal_first(mut self, child: Option<WidgetId>) -> Self {
        self.reveal_first = child;
        self
    }

    /// Per-instance override of [`WidgetsTheme::scrollbar`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a ScrollbarTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Space between siblings, which stand one after another along the axis it pans.
    /// [`Self::both`] lays them over each other, with no gap between.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.gap = domain::length(gap);
        self
    }

    /// Where a child stands on an axis its own [`align`](palantir_core::Configure::align) leaves
    /// `Auto`: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.child_align = align.into();
        self
    }

    /// Set the scrollbar layout mode; see [`BarMode`].
    pub const fn bar_mode(mut self, mode: BarMode) -> Self {
        self.bar_mode = mode;
        self
    }

    /// Extends the offset clamp on each side without changing the recorded `content` size:
    /// invisible overscroll, no gutter. `left`/`top` open a negative-offset band,
    /// `right`/`bottom` the positive one.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [length lane](palantir_core::widget::domain::is_length_lane).
    #[track_caller]
    pub fn content_margin(mut self, m: impl Into<Spacing>) -> Self {
        let m = m.into();
        for edge in m.to_array() {
            domain::length(edge);
        }
        self.content_margin = m;
        self
    }

    /// How much of the viewport something floating over it covers, a bar of glass at its top say.
    /// The content starts past `inset` and scrolls through it, while a reveal, keyboard focus, a
    /// page and the scrollbars keep to the part left clear. As Compose's
    /// [`contentPadding`](https://developer.android.com/develop/ui/compose/lists#content-padding)
    /// and CSS's [`scroll-padding`](https://developer.mozilla.org/en-US/docs/Web/CSS/scroll-padding)
    /// together. A [`padding`](Configure::padding) instead clips the content at its edge.
    ///
    /// The room is a part of the content, so
    /// [`Window::scroll_content`](palantir_core::Window::scroll_content) counts it, and a zoom
    /// scales it.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [length lane](palantir_core::widget::domain::is_length_lane).
    #[track_caller]
    pub fn inset(mut self, inset: impl Into<Spacing>) -> Self {
        let inset = inset.into();
        for edge in inset.to_array() {
            domain::length(edge);
        }
        self.inset = inset;
        self
    }

    /// Let the viewport zoom under `config`'s range, step, modifier and pivot;
    /// [`ZoomConfig::default`] for the usual ones.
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
        self
    }

    pub(crate) fn viewport_id(id: WidgetId) -> WidgetId {
        id.with("viewport")
    }

    fn frame(&self, theme: &ScrollbarTheme) -> ScrollFrame {
        ScrollFrame {
            axes: self.axes,
            reserve: self.bar_mode.gutter(self.axes, theme),
            padding: self.widget.authored().padding().unwrap_or(Spacing::ZERO),
            inset: self.inset,
            content_margin: self.content_margin,
            bar_thickness: theme.thickness,
            min_thumb: theme.min_thumb,
        }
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
    ) -> Response<Infallible, R> {
        assert!(
            self.widget.authored().transform() == TranslateScale::IDENTITY,
            "a `Scroll` owns its descendants' transform: transform a parent instead",
        );
        self.widget.configure().default_clip(ClipMode::Rect);
        // Here and not in the setter, so a `sense` set after it keeps the zoom.
        if self.zoom.is_some() {
            let sense = self.widget.authored().sense().union(Sense::PINCH);
            self.widget.configure().sense(sense);
        }
        // Through `Widget::response`, so a scroll disabled this frame reads no wheel.
        let mut response = self.widget.response(ui.recorder());
        let id = response.id;
        // Input routes by `Sense::SCROLL` on the outer frame, so wheel over the gutter pans.
        let scroll_id = Self::viewport_id(id);

        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let theme = self.style.unwrap_or(&theme.scrollbar);
        let frame = self.frame(theme);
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
        let geometry = frame.measure(ui.recorder(), id, &last);
        if self.reveal.is_none() && focus != last.focus_seen && ui.recorder().is_focus_visible() {
            self.reveal = focus;
        }
        let mut first_revealed = last.first_revealed;
        if let Some(child) = self.reveal_first.filter(|_| !first_revealed) {
            first_revealed = ui.recorder().tracked((id, child), are_placed);
            if first_revealed {
                self.reveal.get_or_insert(child);
            }
        }
        let mut asked = last.asked;
        if let Some(ask) = &mut asked.reveal {
            if ui.recorder().tracked((id, ask.child), are_placed) || ask.waited {
                self.reveal = Some(ask.child);
                asked.reveal = None;
            } else {
                ask.waited = true;
            }
        }
        let viewport = Viewport {
            id,
            frame,
            zoom: self.zoom,
        };
        ui.with_singleton::<Viewports, _>(|ui, viewports| {
            viewports.note(ui.recorder().record_frame_idx(), viewport);
            if let Some(child) = self.reveal
                && let Some(rect) = viewports.reveal_between(ui.recorder(), id, child)
            {
                asked.pan += geometry.reveal_pan(rect);
            }
        });
        let state = ui.with_state::<ScrollState, _>(id, |_, state| {
            state.focus_seen = focus;
            state.first_revealed = first_revealed;
            state.asked = Asked {
                reveal: asked.reveal,
                ..Asked::default()
            };
            if let Some(held) = self.held {
                state.set_zoom(held.zoom);
                state.set_offset(held.offset);
                (asked.pan, asked.zoom) = (Vec2::ZERO, ZoomFactor::ONE);
            }
            let asked = PanZoom {
                pan: asked.pan,
                zoom: asked.zoom,
                pointer: response.pointer_local,
            };
            viewport.apply(state, asked, geometry);
            *state
        });
        ScrollMoves::take_input(ui.recorder(), response, viewport);
        let bars = (self.bar_mode != BarMode::Hidden)
            .then(|| Bars::read(ui.recorder(), &response, theme.clone()));
        if let Some(bars) = &bars {
            bars.take_input(ui.recorder(), response, viewport);
        }
        if state.offset() != Vec2::ZERO {
            ui.recorder().tracked((viewport, state), Viewport::rests_at);
        }
        let pans = if let Some(bounds) = geometry.bounds() {
            state.wheel_sense(bounds, self.axes, viewport.band())
        } else {
            // With no box to tell what overflows, every axis the scroll pans.
            let mut declared = Sense::NONE;
            for axis in [Axis::X, Axis::Y] {
                declared.set(ScrollState::sense_along(axis), self.axes.pans(axis));
            }
            declared
        };
        self.widget.limit_scroll(pans);

        // The frame takes the wheel and holds the viewport beside the bars. The bars' room is the
        // viewport's margin and not the frame's padding, so the bars reach into it.
        let mut view = self.widget.split_body(scroll_id);
        view.configure()
            .margin(geometry.bars.reserve)
            .transform(state.transform(geometry.content_inset(), ui.recorder().display()));
        let chrome = self.chrome.as_ref();
        let inner_value = self.widget.record(ui, None, Layers::new(), |ui| {
            let along = match self.axes {
                PanAxes::Horizontal => Some(Stack::row()),
                PanAxes::Vertical => Some(Stack::col()),
                PanAxes::Both => None,
            };
            let inner_value = if let Some(stack) = along {
                let stack = stack.gap(self.gap).child_align(self.child_align);
                record_past(self.inset, view, ui, chrome, stack, body)
            } else {
                let layers = Layers::new().child_align(self.child_align);
                record_past(self.inset, view, ui, chrome, layers, body)
            };
            if let Some(bars) = &bars {
                bars.record(ui.recorder(), scroll_id, geometry.bars_at(&state));
            }
            inner_value
        });

        // Eager: the caller usually reads a field, and only `focused` can change in the body.
        response.focused = ui.recorder().focused() == Some(id);
        response.with_inner(inner_value)
    }
}

/// Record `view` with `body` laid out by `layout` in what `inset` leaves of it.
fn record_past<U: Recording, R>(
    inset: Spacing,
    view: Widget,
    ui: &mut U,
    chrome: Option<&Chrome>,
    layout: impl WidgetLayout,
    body: impl FnOnce(&mut U) -> R,
) -> R {
    if inset == Spacing::ZERO {
        return view.record(ui, chrome, layout, body);
    }
    view.record(ui, chrome, Layers::new(), |ui| {
        let content = Widget::new().id_salt("inset").size(Sizing::FILL);
        content.margin(inset).record(ui, None, layout, body)
    })
}

impl Scroll<'_> {
    /// Paint `chrome` as the inner surface's chrome, under children and bars. Unlike
    /// `Panel`/`Grid`/`Popup`, unset does not fall back to `theme.panel_chrome`.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        valid::style(&chrome);
        self.chrome = Some(chrome);
        self
    }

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
    /// Panics unless both axes of `offset` are [offsets](palantir_core::widget::domain::is_offset).
    #[track_caller]
    pub fn set_offset(commands: &mut UiCommands, id: WidgetId, offset: Vec2) {
        let offset = vec2::offset(offset);
        commands.change_state::<ScrollState>(id, move |state| state.set_offset(offset));
    }

    /// Pan the scroll with id `id` by `delta` logical pixels as it next records, through the
    /// wheel's clamp and rubber band. Several of these add up, and add to the wheel.
    ///
    /// # Panics
    ///
    /// Panics unless both axes of `delta` are [offsets](palantir_core::widget::domain::is_offset).
    #[track_caller]
    pub fn pan_by(commands: &mut UiCommands, id: WidgetId, delta: Vec2) {
        let delta = vec2::offset(delta);
        commands.change_state::<ScrollState>(id, move |state| state.asked.pan += delta);
    }

    /// Pan the scroll with id `id`, as it next records, to bring `child` into the viewport, clear of
    /// its [`inset`](Self::inset), on each panned axis, as the web's `scrollIntoView({block: "nearest"})` and Qt's
    /// `ensureWidgetVisible` do: none while it is in view or covers the viewport, else the edge it
    /// crosses aligns with the viewport's, or its other edge when it is longer than the viewport.
    /// Every scroll between this one and `child` pans as well, innermost first. A `child` that
    /// records first with that record is revealed in the same frame; one that does not record is no
    /// reveal.
    pub fn reveal(commands: &mut UiCommands, id: WidgetId, child: WidgetId) {
        commands.change_state::<ScrollState>(id, move |state| {
            state.asked.reveal = Some(AskedReveal {
                child,
                waited: false,
            });
        });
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
    /// Panics unless `zoom` is [positive](palantir_core::widget::domain::is_positive).
    #[track_caller]
    pub fn set_zoom(commands: &mut UiCommands, id: WidgetId, zoom: f32) {
        let zoom = domain::positive(zoom);
        commands.change_state::<ScrollState>(id, move |state| state.set_zoom(zoom));
    }

    /// Multiply the zoom of the scroll with id `id` by `factor` as it next records, through the
    /// wheel's clamp and [`ZoomPivot`](crate::ZoomPivot). Several of these compose; a scroll that
    /// does not zoom takes none.
    pub fn zoom_by(commands: &mut UiCommands, id: WidgetId, factor: ZoomFactor) {
        commands.change_state::<ScrollState>(id, move |state| {
            state.asked.zoom = state.asked.zoom.compose(factor);
        });
    }
}

impl Configure for Scroll<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
