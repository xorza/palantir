use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use glam::{UVec2, Vec2};

use crate::widgets::checkbox::Checkbox;
use crate::widgets::edit::Edit;
use crate::widgets::panel::Panel;
use crate::widgets::radio_group::{self, RadioGroup};
use crate::widgets::switch::Switch;
use palantir_core::{Configure, Rect, Sizing, Spacing, WidgetId};
use palantir_host::Harness;

/// Each toggle lays its row out from its own slot: `padding`, `margin` and `gap` reach the row,
/// and the box centers on the cross axis; an explicit padding, margin or alignment wins.
///
/// Spacing differs on every side and per toggle, so no lane, axis or slot swap passes. A row that
/// hugs its label, the taller of the two, is the label and its padding, and its parent the row and
/// its margin. In a row 120 tall a box `h` tall sits `(120 - pad.top - pad.bottom - h) / 2` below
/// the padding.
#[test]
fn theme_spacing_reaches_every_toggle_row_and_explicit_wins() {
    let sides = |n: f32| Spacing::new(n, n + 1.0, n + 2.0, n + 3.0);
    let mut theme = harness_kit::theme();
    let widgets = &mut theme.widgets;
    let kinds = [
        (Toggle::Checkbox, &mut widgets.checkbox.toggle, 3.0),
        (Toggle::Radio, &mut widgets.radio.toggle, 13.0),
        (Toggle::Switch, &mut widgets.switch.toggle, 23.0),
    ]
    .map(|(kind, slot, n)| {
        let (padding, margin, gap) = (sides(n), sides(n + 4.0), n + 8.0);
        slot.defaults.padding = padding;
        slot.defaults.margin = margin;
        slot.gap = gap;
        // Under the label, which so sets the height of a row that hugs.
        slot.box_size = 10.0;
        (kind, padding, margin, gap)
    });
    let mut h: Harness = harness_kit::themed(UVec2::new(400, 300), theme);

    let around = WidgetId::from_hash("around");
    for (kind, padding, margin, gap) in kinds {
        for explicit in [false, true] {
            let id = WidgetId::from_hash(("row", explicit));
            let row_id = row_id(kind, id);
            let (padding, margin) = if explicit {
                (Spacing::ZERO, Spacing::ZERO)
            } else {
                (padding, margin)
            };
            for height in [Sizing::HUG, Sizing::fixed(120.0)] {
                h.frame(|ui| {
                    Panel::hstack().id(around).show(ui, |ui| {
                        record_spaced(ui, kind, id, height, explicit);
                    });
                });
                let rect = |id| h.layout_rect(id).expect("arranged");
                let (row, boxed) = (rect(row_id), rect(row_id.with("box")));
                let text = rect(row_id.with("label"));
                let label = format!("{kind:?} {height:?} explicit {explicit}");
                assert_eq!(text.min.x - boxed.max().x, gap, "{label}: gap");
                assert_eq!(insets(rect(around), row), margin, "{label}: margin");
                let [_, top, _, bottom] = padding.to_array();
                if height == Sizing::HUG {
                    let content = Rect::new(
                        boxed.min.x,
                        text.min.y,
                        text.max().x - boxed.min.x,
                        text.size.h,
                    );
                    assert_eq!(insets(row, content), padding, "{label}: padding");
                } else {
                    let below = (120.0 - top - bottom - boxed.size.h) / 2.0;
                    assert_eq!(boxed.min.y - row.min.y - top, below, "{label}: child align");
                }
            }
        }
    }
}

/// How far `inner` lies inside each side of `outer`.
fn insets(outer: Rect, inner: Rect) -> Spacing {
    Spacing::new(
        inner.min.x - outer.min.x,
        inner.min.y - outer.min.y,
        outer.max().x - inner.max().x,
        outer.max().y - inner.max().y,
    )
}

fn record_spaced(ui: &mut Ui, kind: Toggle, id: WidgetId, height: Sizing, explicit: bool) {
    let spaced = Spaced { height, explicit };
    match kind {
        Toggle::Checkbox => {
            spaced.on(Checkbox::new(false).label("t")).id(id).show(ui);
        }
        Toggle::Radio => {
            RadioGroup::new(&false).id(id).show(ui, |ui, options| {
                spaced.on(options.option(true).label("t")).show(ui);
            });
        }
        Toggle::Switch => {
            spaced.on(Switch::new(false).label("t")).id(id).show(ui);
        }
    }
}

/// How a row of the spacing test is configured.
#[derive(Clone, Copy, Debug)]
struct Spaced {
    height: Sizing,
    /// Whether it names its own padding and margin, none.
    explicit: bool,
}

impl Spaced {
    fn on<C: Configure>(self, row: C) -> C {
        let row = row.height(self.height);
        if self.explicit {
            row.padding(Spacing::ZERO).margin(Spacing::ZERO)
        } else {
            row
        }
    }
}

fn row_id(kind: Toggle, id: WidgetId) -> WidgetId {
    match kind {
        Toggle::Radio => radio_group::option_id(id, 0),
        Toggle::Checkbox | Toggle::Switch => id,
    }
}

#[derive(Clone, Copy, Debug)]
enum Toggle {
    Checkbox,
    Radio,
    Switch,
}

fn record_toggle(ui: &mut Ui<Edit<bool>>, kind: Toggle, value: bool, disabled: bool) {
    let id = WidgetId::from_hash("toggle");
    let toggle = match kind {
        Toggle::Checkbox => Checkbox::new(value)
            .id(id)
            .label("t")
            .disabled(disabled)
            .show(ui),
        Toggle::Switch => Switch::new(value)
            .id(id)
            .label("t")
            .disabled(disabled)
            .show(ui),
        Toggle::Radio => {
            RadioGroup::new(&value)
                .id(id)
                .disabled(disabled)
                .show(ui, |ui, options| {
                    options.option(true).label("t").show(ui);
                })
        }
    };
    toggle.on_event(ui, |edit| edit);
}

/// The edits of a click that makes the value `on`: a pick commits at once.
const fn step(on: bool) -> [Edit<bool>; 2] {
    [Edit::Changed(on), Edit::Committed(on)]
}

/// Two clicks per toggle, enabled and disabled. Checkbox and switch flip every click; radio
/// latches, so its second click edits nothing. A disabled toggle moves nothing.
#[test]
fn toggles_answer_clicks_and_ignore_them_disabled() {
    let at = Vec2::new(8.0, 8.0);
    for kind in [Toggle::Checkbox, Toggle::Switch, Toggle::Radio] {
        for disabled in [false, true] {
            let mut h = harness_kit::acting(UVec2::new(300, 100));
            let mut value = false;
            let mut frame = |h: &mut Harness<Edit<bool>>| {
                h.frame_moving(&mut value, |ui, &value| {
                    record_toggle(ui, kind, value, disabled);
                })
            };
            frame(&mut h);
            assert_eq!(
                h.hit_at(at),
                Some(row_id(kind, WidgetId::from_hash("toggle"))),
                "{kind:?} disabled {disabled}: the click lands",
            );
            let want = match (disabled, kind) {
                (true, _) => [vec![], vec![]],
                (false, Toggle::Radio) => [step(true).to_vec(), vec![]],
                (false, Toggle::Checkbox | Toggle::Switch) => {
                    [step(true).to_vec(), step(false).to_vec()]
                }
            };
            for (n, edits) in want.into_iter().enumerate() {
                h.click(at);
                assert_eq!(
                    frame(&mut h),
                    edits,
                    "{kind:?} disabled {disabled}: click {n}"
                );
            }
            assert_eq!(frame(&mut h), [], "{kind:?}: the edits are one-shot");
        }
    }
}

/// Space activates a focused toggle as a click and commits; an unfocused one ignores it. A focused
/// toggle takes Space alone from the app's scope around it: Enter, which WAI-ARIA leaves to the
/// form, and a letter move none and reach the app.
#[test]
fn space_activates_a_focused_toggle() {
    use palantir_core::{Key, KeyFilter};

    /// What the app's own row gives; the toggle steps to `true` alone.
    const APPS: Edit<bool> = Edit::Committed(false);

    for kind in [Toggle::Checkbox, Toggle::Switch, Toggle::Radio] {
        for (key, focused, acts) in [
            (Key::Char(' '), true, true),
            (Key::Char(' '), false, false),
            (Key::Enter, true, false),
            (Key::Char('f'), true, false),
        ] {
            let mut h = harness_kit::acting(UVec2::new(300, 100));
            let mut value = false;
            let mut frame = |h: &mut Harness<Edit<bool>>| {
                h.frame_moving(&mut value, |ui, &value| {
                    Panel::vstack()
                        .id(WidgetId::from_hash("app"))
                        .input_scope(KeyFilter::ALL)
                        .show(ui, |ui| {
                            record_toggle(ui, kind, value, false);
                            ui.on_key(key, |_| APPS);
                        });
                })
            };
            frame(&mut h);
            if focused {
                h.focus(row_id(kind, WidgetId::from_hash("toggle")));
            }
            h.key(key);
            let want = if acts {
                step(true).to_vec()
            } else {
                vec![APPS]
            };
            assert_eq!(
                frame(&mut h),
                want,
                "{kind:?} {key:?} focused {focused}: the toggle's edits or the app's key"
            );
        }
    }
}

/// Space held on a focused toggle flips it once: the press does, its repeats do not.
#[test]
fn a_held_space_flips_a_toggle_once() {
    use palantir_core::{InputEvent, Key, KeyText};

    let kind = Toggle::Checkbox;
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut value = false;
    let mut frame = |h: &mut Harness<Edit<bool>>| {
        h.frame_moving(&mut value, |ui, &value| {
            record_toggle(ui, kind, value, false);
        })
    };
    frame(&mut h);
    h.focus(row_id(kind, WidgetId::from_hash("toggle")));
    for (repeat, want) in [(false, &step(true)[..]), (true, &[]), (true, &[])] {
        h.on_input(InputEvent::KeyDown {
            key: Key::Char(' '),
            repeat,
            physical: Key::Char(' '),
            text: KeyText::from_char(' '),
        });
        assert_eq!(frame(&mut h), want, "repeat {repeat}");
    }
}
