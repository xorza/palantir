use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::align::VAlign;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::ui::edit::Edit;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::radio_group::{self, RadioGroup};
use crate::widgets::switch::Switch;

/// Each toggle lays its row out from its own slot: `padding`, `margin` and `gap` reach the row,
/// and the box centers on the cross axis; an explicit builder value wins each.
///
/// Spacing is asymmetric and distinct per toggle, so no lane, axis or slot swap passes. The row is
/// 120 tall, so a centered box `h` tall sits `(120 - pad.top - pad.bottom - h) / 2` below the
/// padding, and a top-aligned one at the padding.
#[test]
fn theme_spacing_reaches_every_toggle_row_and_explicit_wins() {
    let spacing = |n: f32| {
        (
            Spacing::xy(n, n + 2.0),
            Spacing::xy(n + 4.0, n + 6.0),
            n + 8.0,
        )
    };
    let mut h = Harness::mono(UVec2::new(400, 300));
    let theme = h.ui_mut().theme_mut();
    let kinds = [
        (Toggle::Checkbox, &mut theme.checkbox.toggle, spacing(7.0)),
        (Toggle::Radio, &mut theme.radio.toggle, spacing(23.0)),
        (Toggle::Switch, &mut theme.switch.toggle, spacing(41.0)),
    ]
    .map(|(kind, slot, (padding, margin, gap))| {
        slot.defaults.padding = padding;
        slot.defaults.margin = margin;
        slot.gap = gap;
        (kind, padding, margin, gap)
    });

    for (kind, padding, margin, gap) in kinds {
        for explicit in [false, true] {
            let id = WidgetId::from_hash(("row", explicit));
            h.frame(|ui| {
                record_spaced(ui, kind, id, explicit);
            });
            let (padding, margin, gap, center) = if explicit {
                (Spacing::ZERO, Spacing::ZERO, 0.0, false)
            } else {
                (padding, margin, gap, true)
            };
            let id = row_id(kind, id);
            let node = h.ui().forest().node_for_widget_id(Layer::Main, id);
            let layout = h.ui().tree(Layer::Main).records.layout()[node.idx()];
            let label = format!("{kind:?} explicit {explicit}");
            assert_eq!(layout.padding, padding, "{label}: padding");
            assert_eq!(layout.margin, margin, "{label}: margin");

            let row = h.layout_rect(id);
            let boxed = h.layout_rect(id.with("box"));
            let text = h.layout_rect(id.with("label"));
            assert_eq!(
                text.unwrap().min.x - boxed.unwrap().max().x,
                gap,
                "{label}: gap"
            );
            let [_, top, _, bottom] = padding.to_array();
            let content_h = 120.0 - top - bottom;
            let below = if center {
                (content_h - boxed.unwrap().size.h) / 2.0
            } else {
                0.0
            };
            assert_eq!(
                boxed.unwrap().min.y - row.unwrap().min.y - top,
                below,
                "{label}: child align"
            );
        }
    }
}

fn record_spaced(ui: &mut Ui, kind: Toggle, id: WidgetId, explicit: bool) {
    fn spaced<C: Configure>(row: C, explicit: bool) -> C {
        let row = row.size((Sizing::HUG, Sizing::fixed(120.0)));
        if explicit {
            row.padding(Spacing::ZERO)
                .margin(Spacing::ZERO)
                .gap(0.0)
                .child_align(VAlign::Top)
        } else {
            row
        }
    }
    match kind {
        Toggle::Checkbox => {
            spaced(Checkbox::new(false).label("t"), explicit)
                .id(id)
                .show(ui);
        }
        Toggle::Radio => {
            RadioGroup::new(&false).id(id).show(ui, |ui, options| {
                spaced(options.option(true).label("t"), explicit).show(ui);
            });
        }
        Toggle::Switch => {
            spaced(Switch::new(false).label("t"), explicit)
                .id(id)
                .show(ui);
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
    toggle.on_event(ui, |edit| *edit);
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
            let mut h = Harness::acting(UVec2::new(300, 100));
            let mut value = false;
            let mut frame = |h: &mut Harness<Edit<bool>>| {
                h.frame_over(&mut value, |ui, &value| {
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
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::keyboard::key::Key;
    use crate::widgets::panel::Panel;

    /// What the app's own row gives; the toggle steps to `true` alone.
    const APPS: Edit<bool> = Edit::Committed(false);

    for kind in [Toggle::Checkbox, Toggle::Switch, Toggle::Radio] {
        for (key, focused, acts) in [
            (Key::Char(' '), true, true),
            (Key::Char(' '), false, false),
            (Key::Enter, true, false),
            (Key::Char('f'), true, false),
        ] {
            let mut h = Harness::acting(UVec2::new(300, 100));
            let mut value = false;
            let mut frame = |h: &mut Harness<Edit<bool>>| {
                h.frame_over(&mut value, |ui, &value| {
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
                h.ui_mut()
                    .set_focus(row_id(kind, WidgetId::from_hash("toggle")));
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
    use crate::primitives::input::input_event::InputEvent;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_text::KeyText;

    let kind = Toggle::Checkbox;
    let mut h = Harness::acting(UVec2::new(300, 100));
    let mut value = false;
    let mut frame = |h: &mut Harness<Edit<bool>>| {
        h.frame_over(&mut value, |ui, &value| {
            record_toggle(ui, kind, value, false);
        })
    };
    frame(&mut h);
    h.ui_mut()
        .set_focus(row_id(kind, WidgetId::from_hash("toggle")));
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
