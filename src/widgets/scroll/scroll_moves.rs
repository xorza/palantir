//! [`ScrollMoves`]: how the wheel, the keys and the bars move a scroll, ahead of the record.

use std::convert::Infallible;

use glam::Vec2;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag::Drag;
use crate::primitives::input::interaction::scroll_delta::page_step;
use crate::primitives::input::interaction::scroll_input::ScrollInput;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::axis::Axis;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widgets::axis_keys::{AxisEnd, AxisKeys, Travel};
use crate::widgets::scroll::PanZoom;
use crate::widgets::scroll::scroll_state::{ScrollState, ThumbTravel};
use crate::widgets::scroll::viewports::{Viewport, Viewports};
use crate::widgets::scroll::zoom_config::ZoomModifier;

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
    /// Take the wheel and the keys of the scroll of `viewport`.
    ///
    /// The keys are those no scope on the focus path claims, so a focused field or arrow group
    /// keeps its arrows. Refused: a scope of the scroll's own, which takes a key class whole and so
    /// would swallow an app's Alt+arrow chords whenever focus sat inside a scroll.
    pub(super) fn take_input(ui: &mut Recorder, viewport: Viewport) {
        let id = viewport.id;
        let moves = Self {
            viewport,
            part: Part::View,
        };
        ui.behave(id, id, moves);
        ui.behave_on_keys_within(AxisKeys::SCOPE, id, moves);
        if ui.is_focus_within(id) {
            for key in [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::PageUp,
                Key::PageDown,
                Key::Home,
                Key::End,
            ] {
                ui.watch_key(key);
            }
        }
    }

    /// Take the clicks of the track `track` and the drags of the thumb `thumb` on it, the bar along
    /// `axis`.
    pub(super) fn take_bar(
        ui: &mut Recorder,
        viewport: Viewport,
        axis: Axis,
        track: WidgetId,
        thumb: WidgetId,
    ) {
        for (id, part) in [(track, Part::Track(axis)), (thumb, Part::Thumb(axis))] {
            ui.behave(id, viewport.id, Self { viewport, part });
        }
    }

    /// Pan or zoom by the wheel, never both: a matching modifier turns notches into a zoom factor
    /// (positive `notches.y` zooms out) and suppresses the pan.
    fn scroll(&self, state: &mut ScrollState, window: &Window, input: ScrollInput) {
        // The line step for wheel to pixel conversion, from the theme's default text size.
        let line_px = window.theme().text.font().line_height;
        let geometry = self.viewport.frame.measure(window, self.viewport.id, state);
        let ScrollInput {
            delta, local, mods, ..
        } = input;
        let zooms = self.viewport.zoom.filter(|config| match config.modifier() {
            // `CTRL` is the primary command modifier: Cmd on macOS, Ctrl elsewhere.
            ZoomModifier::Ctrl => mods.contains(Modifiers::CTRL),
            ZoomModifier::Always => true,
            ZoomModifier::PinchOnly => false,
        });
        let (pan, wheel) = if let Some(config) = zooms {
            (Vec2::ZERO, delta.wheel_zoom(config.step(), line_px))
        } else {
            let view = geometry.bounds().map(|bounds| bounds.viewport);
            let pan = delta.pan(line_px, view.unwrap_or_default());
            (pan, ZoomFactor::ONE)
        };
        let asked = PanZoom {
            pan,
            zoom: delta.zoom.combine(wheel),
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
            Some(_) => AxisKeys::SCROLL_X,
            None => AxisKeys::SCROLL_X_ALONE,
        };
        let margins = bounds.content_margin.sums();
        let line_px = window.theme().text.font().line_height;
        let mut pan = Vec2::ZERO;
        for (axis, keys, owner) in [
            (Axis::X, sideways, owner(Axis::X)),
            (Axis::Y, AxisKeys::SCROLL_Y, down),
        ] {
            if owner != Some(id) {
                continue;
            }
            let travel = Travel::of(press, keys);
            let view = axis.main(bounds.viewport);
            let reach =
                (axis.main(bounds.content) + axis.main(margins)) * geometry.bars.zoom + view;
            let along = match travel.end {
                Some(AxisEnd::Start) => -reach,
                Some(AxisEnd::End) => reach,
                None => travel.steps as f32 * line_px + travel.pages as f32 * page_step(view),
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
            .filter(|_| !window.is_disabled(self.viewport.id))
            .map(ThumbTravel::of);
        state.apply_thumb_drag(axis, drag, travel, window.arranged_scale());
    }

    fn click_track(&self, state: &mut ScrollState, window: &Window, axis: Axis, at: Vec2) {
        let geometry = self.viewport.frame.measure(window, self.viewport.id, state);
        if let Some(thumb) = geometry.thumb(axis, state) {
            state.apply_track_page(axis, thumb, axis.main_v(at));
        }
    }
}

impl Behavior for ScrollMoves {
    type State = ScrollState;
    type Event = Infallible;

    fn update(
        &mut self,
        state: &mut ScrollState,
        input: WidgetInput<'_>,
        window: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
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
