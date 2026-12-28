//! [`PressEdit`]: the update of a widget whose value a press on it names and the arrow keys move.

use glam::Vec2;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::math::domain::vec2;
use crate::ui::edit::Edit;
use crate::ui::routing::handler::HandlerCtx;
use crate::ui::routing::widget_input::WidgetInput;
use crate::ui::window::Window;

/// A value a place on its widget stands for, with what decides which: a slider's range and step.
pub(crate) trait PointedValue: 'static {
    /// What the app holds, compared bit for bit where a NaN is one of its values.
    type Value: Copy + 'static;
    fn value(&self) -> Self::Value;
    fn set(&mut self, value: Self::Value);
    fn same(a: Self::Value, b: Self::Value) -> bool;
    /// The width of the centered knob that comes off each end of the widget; zero where the pointer
    /// is the position.
    fn band(&self) -> f32;
    /// Move the value to where `at` stands, a share of the widget from its top left.
    fn point(&mut self, at: Vec2);
    /// Move the value by `press`; a key that is none of the widget's does nothing.
    fn travel(&mut self, press: KeyPress);
}

/// Moves `value` as a press, a drag and the keys on the widget `id` say. A press writes at once and
/// on each step of its drag, and commits as it ends, by a release or cut off, where the value left
/// the one it found; a key that moves the value is a whole edit. A press that ends on a widget
/// disabled since commits nothing.
#[derive(Debug)]
pub(crate) struct PressEdit<P> {
    pub(crate) id: WidgetId,
    pub(crate) value: P,
}

/// The press that holds the value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Held<V> {
    /// What it found.
    start: V,
    /// What it last wrote, which the widget shows until the press ends.
    now: V,
}

impl<P: PointedValue> PressEdit<P> {
    /// Put in `value` what the press held on the widget `id` last wrote, for the widget to show: an
    /// app that takes the commits alone holds its own until then. Not for a widget disabled under the
    /// press, which commits nothing and shows the app's.
    pub(crate) fn show_held(window: &Window, id: WidgetId, value: &mut P) {
        if let Some(Some(held)) = window.state::<Option<Held<P::Value>>>(id) {
            value.set(held.now);
        }
    }

    fn point(&mut self, window: &Window, local: Vec2) {
        // A widget with no extent, as a collapsed one, names no place.
        let Some(rect) = window
            .layout_rect(self.id)
            .filter(|rect| !rect.is_paint_empty())
        else {
            return;
        };
        let band = Vec2::splat(self.value.band());
        let share = vec2::band_fraction(local, rect.size.into(), band);
        self.value.point(vec2::fraction_or(share, Vec2::ZERO));
    }

    pub(crate) fn update(
        &mut self,
        held: &mut Option<Held<P::Value>>,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Edit<P::Value>>,
    ) {
        let window = ctx.window;
        if input.ends() && window.is_disabled(self.id) {
            *held = None;
            return;
        }
        let before = match held {
            Some(held) => held.now,
            None => self.value.value(),
        };
        self.value.set(before);
        let ends = match input {
            WidgetInput::Press(PointerButton::Left, click) => {
                *held = Some(Held {
                    start: before,
                    now: before,
                });
                self.point(window, click.local);
                false
            }
            WidgetInput::Click(PointerButton::Left, click) if held.is_some() => {
                self.point(window, click.local);
                true
            }
            WidgetInput::Drag(PointerButton::Left, drag) => {
                self.point(window, drag.local);
                drag.ended()
            }
            WidgetInput::Release(PointerButton::Left) => true,
            // A held press owns the value: its next step would take the key's back.
            WidgetInput::Key(&press) if held.is_none() => {
                self.value.travel(press);
                let now = self.value.value();
                if !P::same(before, now) {
                    Edit::step(now, ctx.events);
                }
                return;
            }
            _ => return,
        };
        let now = self.value.value();
        if !P::same(before, now) {
            ctx.events.push(Edit::Changed(now));
        }
        if !ends {
            if let Some(held) = held {
                held.now = now;
            }
        } else if let Some(Held { start, .. }) = held.take()
            && !P::same(start, now)
        {
            ctx.events.push(Edit::Committed(now));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::host::harness::Harness;
    use crate::host::harness::test_internals::Moves;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::pointer::PointerButton;
    use crate::ui::edit::Edit;
    use crate::ui::edit::Edit::{Changed, Committed};
    use crate::widget_core::configure::Configure;
    use crate::widgets::slider::Slider;
    use glam::{UVec2, Vec2};

    /// The edit of an app that takes a value once it is final, as one that writes each to disk.
    #[derive(Debug, PartialEq)]
    struct Deferred(Edit<f64>);

    impl Moves<f64> for Deferred {
        fn apply(&self, value: &mut f64) {
            if let Committed(last) = self.0 {
                *value = last;
            }
        }
    }

    fn slider() -> WidgetId {
        WidgetId::from_hash("press-edit")
    }

    /// One frame of a slider whose track runs 100 px from x 9: x 59 is 0.5, 79 is 0.7, 89 is 0.8.
    fn frame(h: &mut Harness<Deferred>, value: &mut f64) -> Vec<Edit<f64>> {
        let edits = h.frame_over(value, |ui, &value| {
            Slider::new(value, 0.0..=1.0)
                .size((118.0, 18.0))
                .id(slider())
                .show(ui)
                .on_event(ui, Deferred);
        });
        edits.into_iter().map(|Deferred(edit)| edit).collect()
    }

    /// A drag gives each value it reaches once, and one commit, as it is let go, of the last: an app
    /// that takes only that holds its own value until then. A pointer held still gives nothing, nor
    /// does one that left the window, whose release has no position of its own.
    #[test]
    fn a_drag_commits_once_with_its_final_value() {
        let mut h = Harness::acting(UVec2::new(118, 18));
        let mut value = 0.0;
        frame(&mut h, &mut value);
        h.press(Vec2::new(59.0, 9.0), PointerButton::Left);
        assert_eq!(frame(&mut h, &mut value), [Changed(0.5)], "press");
        assert_eq!(frame(&mut h, &mut value), [], "held still");
        for (x, at) in [(79.0, 0.7), (89.0, 0.8)] {
            h.drag_to(Vec2::new(x, 9.0));
            assert_eq!(frame(&mut h, &mut value), [Changed(at)], "drag to {x}");
            assert_eq!(value, 0.0, "nothing is taken mid-drag");
        }
        h.pointer_left();
        assert_eq!(frame(&mut h, &mut value), [], "the pointer left");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h, &mut value), [Committed(0.8)], "release");
        assert_eq!(value, 0.8);
        assert_eq!(frame(&mut h, &mut value), [], "after it");
    }

    /// One `fn` for both rows is still two rows: the change comes with the press alone, and the
    /// commit with the release alone.
    #[test]
    fn one_fn_for_the_change_and_the_commit_runs_for_each_once() {
        let mut h = Harness::acting(UVec2::new(118, 18));
        let mut frame = |input: fn(&mut Harness<Option<f64>>)| {
            input(&mut h);
            h.frame(|ui| {
                Slider::new(0.0, 0.0..=1.0)
                    .size((118.0, 18.0))
                    .id(slider())
                    .show(ui)
                    .on_change(ui, Some)
                    .on_commit(ui, Some);
            });
            h.take_actions()
        };
        assert_eq!(frame(|_| ()), []);
        let press = |h: &mut Harness<_>| _ = h.press(Vec2::new(59.0, 9.0), PointerButton::Left);
        assert_eq!(frame(press), [Some(0.5)], "press");
        assert_eq!(frame(|_| ()), [], "held still");
        let release = |h: &mut Harness<_>| _ = h.release(PointerButton::Left);
        assert_eq!(frame(release), [Some(0.5)], "release");
    }

    /// A commit is of a change, as HTML's `change` event is: a click on the spot the value holds
    /// gives nothing, nor does a drag that ends where it began commit, nor a key toward the end the
    /// value is at.
    #[test]
    fn a_gesture_that_moves_nothing_commits_nothing() {
        let mut h = Harness::acting(UVec2::new(118, 18));
        let mut value = 1.0;
        frame(&mut h, &mut value);
        h.ui_mut().set_focus(slider());
        h.key(Key::ArrowRight);
        assert_eq!(frame(&mut h, &mut value), [], "a key at the bound");

        for edits in [&[Changed(0.5), Committed(0.5)][..], &[]] {
            h.click(Vec2::new(59.0, 9.0));
            assert_eq!(frame(&mut h, &mut value), edits, "a click at 0.5");
        }

        h.press(Vec2::new(59.0, 9.0), PointerButton::Left);
        h.drag_to(Vec2::new(79.0, 9.0));
        assert_eq!(frame(&mut h, &mut value), [Changed(0.7)], "there");
        h.hover(Vec2::new(59.0, 9.0));
        assert_eq!(frame(&mut h, &mut value), [Changed(0.5)], "and back");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h, &mut value), [], "back where it began");
    }

    /// The knob stands where the drag took it, though the app holds its own value until the commit; a
    /// slider disabled under the press shows the app's again.
    #[test]
    fn a_held_press_shows_the_value_it_reached() {
        let fill = |h: &Harness<Deferred>| h.rect(slider().with("fill")).unwrap().size.w;
        let mut h = Harness::acting(UVec2::new(118, 18));
        let mut value = 0.0;
        frame(&mut h, &mut value);
        h.press(Vec2::new(59.0, 9.0), PointerButton::Left);
        frame(&mut h, &mut value);
        assert_eq!((fill(&h), value), (50.0, 0.0), "the press");
        h.drag_to(Vec2::new(79.0, 9.0));
        frame(&mut h, &mut value);
        assert_eq!((fill(&h), value), (70.0, 0.0), "the drag");
        h.frame(|ui| {
            Slider::new(value, 0.0..=1.0)
                .size((118.0, 18.0))
                .id(slider())
                .disabled(true)
                .show(ui);
        });
        assert_eq!(fill(&h), 0.0, "disabled");
    }

    /// The press owns the value: an arrow under it is taken and moves nothing.
    #[test]
    fn an_arrow_under_a_held_press_moves_nothing() {
        let mut h = Harness::acting(UVec2::new(118, 18));
        let mut value = 0.0;
        frame(&mut h, &mut value);
        h.ui_mut().set_focus(slider());
        h.press(Vec2::new(59.0, 9.0), PointerButton::Left);
        frame(&mut h, &mut value);
        for key in [Key::ArrowUp, Key::ArrowRight] {
            h.key(key);
            assert_eq!(frame(&mut h, &mut value), [], "{key:?}");
        }
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h, &mut value), [Committed(0.5)]);
    }
}
