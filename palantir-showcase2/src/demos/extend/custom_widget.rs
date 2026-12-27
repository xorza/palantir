//! Custom widget: a dial, written on the stage from the parts every stock widget is made of.

use palantir::widget::Recorder;
use std::f32::consts::PI;

use crate::action::Ui;
use palantir::widget::Widget;
use palantir::{
    Align, Border, Chrome, Configure, Corners, Key, LineCap, Panel, Rect, Sense, Shape, Stroke,
    WidgetId, Window, fmt,
};

use crate::app_state::AppState;
use crate::demos::extend::stepper::Stepper;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Inspector, Number};
use crate::stage::{self, Demo, Preset};

#[derive(Debug)]
pub(crate) struct CustomWidget {
    size: f32,
    sweep: f32,
    step: i32,
    value: i32,
    /// The value as the drag began.
    grabbed: i32,
}

impl Default for CustomWidget {
    fn default() -> Self {
        Self {
            size: 140.0,
            sweep: 1.5,
            step: 5,
            value: 40,
            grabbed: 0,
        }
    }
}

impl Demo for CustomWidget {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[Page::Patchbay],
            apis: &[
                api!(Widget::leaf),
                api!(Widget::response),
                api!(Widget::shortcut_pressed as fn(&mut Widget, &mut Recorder, Key) -> bool),
                api!(type Configure),
                api!(Widget::record as fn(_, _, _, fn(&mut Ui))),
                api!(Window::is_focus_within),
                api!(Sense::DRAG),
            ],
        }),
        label: "Custom widget",
        blurb: "A node, what it senses and the shapes it adds: all that a stock widget is.",
        gestures: &[Gesture::Act("drag"), Gesture::Act("↑↓")],
        source: source!("src/demos/extend/custom_widget.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Dial",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Half turn",
            set: |d| {
                *d = Self {
                    size: 200.0,
                    sweep: 1.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Coarse steps",
            set: |d| {
                *d = Self {
                    step: 20,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        let size = Number {
            range: 60.0..=220.0,
            step: 4.0,
            unit: " px",
        };
        inspector.number("size", &mut self.size, size);
        let sweep = Number {
            range: 0.5..=1.8,
            step: 0.1,
            unit: " π",
        };
        inspector.number("sweep", &mut self.sweep, sweep);
        inspector.count("step", &mut self.step, 1..=25);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        beside(ui, |ui| {
            let mut dial = Widget::leaf()
                .id(dial_id())
                .size(self.size)
                .sense(Sense::DRAG)
                .focusable(true);
            let drag = dial.response(ui).left.drag;
            if drag.started() {
                self.grabbed = self.value;
            }
            if let Some(delta) = drag.delta() {
                // Up turns it up, two pixels to one.
                self.value = self.grabbed - (0.5 * delta.y) as i32;
            }
            if ui.is_focus_within(dial_id()) {
                let up = dial.shortcut_pressed(ui, Key::ArrowUp);
                let down = dial.shortcut_pressed(ui, Key::ArrowDown);
                self.value += self.step * (i32::from(up) - i32::from(down));
            }
            self.value = self.value.clamp(0, 100);
            let share = self.value as f32 / 100.0;
            let label = fmt!(ui, "{}", self.value);
            dial.record(ui, Some(&face(k, self.size)), |ui| {
                let arc = Rect::new(12.0, 12.0, self.size - 24.0, self.size - 24.0);
                let (from, all) = ((1.5 - 0.5 * self.sweep) * PI, self.sweep * PI);
                let ring = |ink| Stroke::new(ink, 8.0).with_cap(LineCap::Round);
                ui.add_shape(Shape::arc(from, all).at(arc), ring(k.t.border));
                ui.add_shape(Shape::arc(from, share * all).at(arc), ring(k.t.accent));
                let text = Shape::text(label, k.t.title().font());
                ui.add_shape(text.align(Align::CENTER), k.t.ink);
            });
            // The same as a type of its own, which chains every shared setter: `stepper.rs`.
            let stepper = Stepper::new(&mut self.value).range(0, 100).step(self.step);
            stepper.show(ui);
        });
    }
}

fn dial_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::dial")
}

/// The dial's face; the framework draws the focus ring on its corners.
fn face(k: Kit, size: f32) -> Chrome {
    Chrome::rounded(k.t.ground, Corners::all(0.5 * size))
        .with_border(Border::new(k.t.border, M.stroke.hairline))
}

fn beside(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .gap(M.space.xl)
        .child_align(Align::CENTER)
        .show(ui, body);
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::{UVec2, Vec2};
    use palantir::{Harness, Key, PointerButton};

    use crate::demos::extend::custom_widget::{CustomWidget, dial_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::demo;

    /// From 40: a drag of 30 px up adds 15, an arrow its step of 5, and a drag far down stops at 0.
    #[test]
    fn the_dial_turns_by_drag_and_by_arrow() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::CustomWidget, h.assets());
        h.frame_app(&mut shell);
        h.frame_app(&mut shell);
        let value = |shell: &mut Shell| demo::<CustomWidget, _>(shell, |dial| dial.value);
        let center = h.ui().response_for(dial_id()).layout_rect.unwrap().center();
        let pull = |h: &mut Harness<Action>, shell: &mut Shell, by: f32| {
            h.press(center, PointerButton::Left);
            h.frame_app(shell);
            h.hover(center + Vec2::new(0.0, by));
            h.frame_app(shell);
            h.release(PointerButton::Left);
            h.frame_app(shell);
        };
        pull(&mut h, &mut shell, -30.0);
        assert_eq!(value(&mut shell), 55);
        pull(&mut h, &mut shell, 300.0);
        assert_eq!(value(&mut shell), 0);
        h.ui_mut().set_focus(dial_id());
        h.frame_app(&mut shell);
        h.key(Key::ArrowUp);
        h.frame_app(&mut shell);
        assert_eq!(value(&mut shell), 5);
    }
}
