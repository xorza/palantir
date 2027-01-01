//! [`ScrollMoves`]: how the wheel, the keys and the bars move a scroll, ahead of the record.

use std::convert::Infallible;

use glam::Vec2;

use crate::widgets::scroll::PanZoom;
use crate::widgets::scroll::scroll_state;
use crate::widgets::scroll::scroll_state::{ScrollState, ThumbTravel};
use crate::widgets::scroll::viewports::{Viewport, Viewports};
use crate::widgets::scroll::zoom_config::ZoomModifier;
use palantir_core::widget::{AxisKeys, HandlerCtx, KeyPair, On, Recorder, Travel, WidgetInput};
use palantir_core::{
    Axis, Drag, Key, KeyPress, Modifiers, PointerButton, Response, ScrollInput, WidgetId, Window,
    ZoomFactor,
};

/// A vertical scroll's keys, as a browser scrolls a page: Up and Down a line, Page Up and Down a
/// page, Home and End to either end.
const SCROLL_Y: AxisKeys = AxisKeys {
    steps: &[KeyPair {
        back: Key::ArrowUp,
        forward: Key::ArrowDown,
    }],
    page: Some(KeyPair {
        back: Key::PageUp,
        forward: Key::PageDown,
    }),
    ends: Some(KeyPair {
        back: Key::Home,
        forward: Key::End,
    }),
};

/// A horizontal scroll's keys beside a vertical one: Left and Right a line.
const SCROLL_X: AxisKeys = AxisKeys {
    ends: None,
    ..SCROLL_X_ALONE
};

/// A horizontal scroll's keys alone: Left and Right a line, Home and End to either end.
const SCROLL_X_ALONE: AxisKeys = AxisKeys {
    steps: &[KeyPair {
        back: Key::ArrowLeft,
        forward: Key::ArrowRight,
    }],
    page: None,
    ends: Some(KeyPair {
        back: Key::Home,
        forward: Key::End,
    }),
};

/// Moves the scroll of `viewport` by what reaches `part` of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScrollMoves {
    viewport: Viewport,
    part: Part,
}

#[derive(Clone, Copy, Debug)]
enum Part {
    /// The scroll itself: the wheel, a pinch, and the keys the widgets in it leave.
    View,
    Track(Axis),
    Thumb(Axis),
}

impl ScrollMoves {
    /// Take the wheel and the keys of `scroll`, whose viewport is `viewport`.
    ///
    /// The keys are those no scope on the focus path claims, so a focused field or arrow group
    /// keeps its arrows. Refused: a scope of the scroll's own, which takes a key class whole and so
    /// would swallow an app's Alt+arrow chords whenever focus sat inside a scroll.
    pub(super) fn take_input(ui: &mut Recorder, scroll: Response, viewport: Viewport) {
        let id = scroll.id;
        let moves = Self {
            viewport,
            part: Part::View,
        };
        scroll
            .handle(ui, On::Input(id), moves, Self::update)
            .handle(ui, On::Within(SCROLL_Y.scope(), id), moves, Self::update);
    }

    /// Take the clicks of the track `track` and the drags of the thumb `thumb` on it, the bar along
    /// `axis`.
    pub(super) fn take_bar(
        ui: &mut Recorder,
        scroll: Response,
        viewport: Viewport,
        axis: Axis,
        track: WidgetId,
        thumb: WidgetId,
    ) {
        for (id, part) in [(track, Part::Track(axis)), (thumb, Part::Thumb(axis))] {
            scroll.handle(ui, On::Input(id), Self { viewport, part }, Self::update);
        }
    }

    /// Pan or zoom by the wheel, never both: a matching modifier turns notches into a zoom factor
    /// (positive `notches.y` zooms out) and suppresses the pan.
    fn scroll(&self, state: &mut ScrollState, window: &Window, input: ScrollInput) {
        // The line step for wheel to pixel conversion, from the theme's default text size.
        let line_height = window.theme().text.font().line_height;
        let geometry = self.viewport.frame.measure(window, self.viewport.id, state);
        let ScrollInput {
            wheel,
            zoom,
            local,
            mods,
            ..
        } = input;
        let zooms = self.viewport.zoom.filter(|config| match config.modifier() {
            // `CTRL` is the primary command modifier: Cmd on macOS, Ctrl elsewhere.
            ZoomModifier::Ctrl => mods.contains(Modifiers::CTRL),
            ZoomModifier::Always => true,
            ZoomModifier::PinchOnly => false,
        });
        let (pan, wheel_zoom) = if let Some(config) = zooms {
            (Vec2::ZERO, wheel.wheel_zoom(config.step(), line_height))
        } else {
            let view = geometry
                .bounds()
                .map(|bounds| geometry.bars.clear_of(bounds.viewport));
            let pan = wheel.pan(line_height, view.unwrap_or_default());
            (pan, ZoomFactor::ONE)
        };
        let asked = PanZoom {
            pan,
            zoom: zoom.compose(wheel_zoom),
            pointer: Some(local),
        };
        self.viewport.apply(state, asked, geometry);
    }

    /// Pan by a key, along the axis this scroll is the one to move: a line a step, the wheel's
    /// line, a page a page, and the end keys past the farthest offset, which the clamp lands on. A
    /// page is Chromium's `ScrollableArea::PageStep`, the larger of 87.5 % of the view and the view
    /// less 40 px. Home and End go sideways only where nothing around focus moves up and down.
    fn key(&self, state: &mut ScrollState, window: &Window, press: KeyPress) {
        let Some(viewports) = window.singleton::<Viewports>() else {
            return;
        };
        let id = self.viewport.id;
        let geometry = self.viewport.frame.measure(window, id, state);
        let Some(bounds) = geometry.bounds() else {
            return;
        };
        let owner = |axis| viewports.key_owner(window, axis, id, state);
        let down = owner(Axis::Y);
        let sideways = match down {
            Some(_) => SCROLL_X,
            None => SCROLL_X_ALONE,
        };
        let margins = bounds.content_margin.sums();
        let clear = geometry.bars.clear_of(bounds.viewport);
        let line_px = window.theme().text.font().line_height;
        let mut pan = Vec2::ZERO;
        for (axis, keys, owner) in [
            (Axis::X, sideways, owner(Axis::X)),
            (Axis::Y, SCROLL_Y, down),
        ] {
            if owner != Some(id) {
                continue;
            }
            let Some(travel) = keys.travel(press) else {
                continue;
            };
            let view = axis.main(bounds.viewport);
            let reach =
                (axis.main(bounds.content) + axis.main(margins)) * geometry.bars.zoom + view;
            let along = match travel {
                Travel::Steps(steps) => steps as f32 * line_px,
                Travel::Pages(pages) => pages as f32 * scroll_state::page_step(axis.main(clear)),
                Travel::Start => -reach,
                Travel::End => reach,
            };
            pan += axis.compose_point(along, 0.0);
        }
        let asked = PanZoom {
            pan,
            zoom: ZoomFactor::ONE,
            pointer: None,
        };
        self.viewport.apply(state, asked, geometry);
    }

    fn drag_thumb(&self, state: &mut ScrollState, window: &Window, axis: Axis, drag: Drag) {
        let geometry = self.viewport.frame.measure(window, self.viewport.id, state);
        // A scroll disabled mid-drag drops it.
        let travel = geometry
            .thumb(axis, state)
            .filter(|_| !window.response_for(self.viewport.id).disabled)
            .map(ThumbTravel::of);
        state.apply_thumb_drag(axis, drag, travel, window.arranged_scale());
    }

    fn click_track(&self, state: &mut ScrollState, window: &Window, axis: Axis, at: Vec2) {
        let geometry = self.viewport.frame.measure(window, self.viewport.id, state);
        if let Some(thumb) = geometry.thumb(axis, state) {
            state.apply_track_page(axis, thumb, axis.main_v(at));
        }
    }

    fn update(
        &mut self,
        state: &mut ScrollState,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Infallible>,
    ) {
        let window = ctx.window;
        match (self.part, input) {
            (Part::View, WidgetInput::Scroll(input)) => self.scroll(state, window, input),
            (Part::View, WidgetInput::Key(&press)) => self.key(state, window, press),
            (Part::Thumb(axis), WidgetInput::Drag(PointerButton::Left, drag)) => {
                self.drag_thumb(state, window, axis, drag);
            }
            (Part::Track(axis), WidgetInput::Click(PointerButton::Left, click)) => {
                self.click_track(state, window, axis, click.local);
            }
            _ => {}
        }
    }
}
