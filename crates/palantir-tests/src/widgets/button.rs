//! The effect a press leaves on a button, by the parameters the renderer takes.

use std::time::Duration;

use glam::{UVec2, Vec2};

use palantir_core::internals::{PressList, Ui};
use palantir_core::parts::{EffectId, PlacedBox, PlacedClosed};
use palantir_core::{
    AnimationSpec, Configure, Corners, EffectName, Key, PointerButton, PressEffect, PressParams,
    Rect, Reduction, Reductions, RgbaF32, WidgetId,
};
use palantir_host::Harness;
use palantir_render::internals::PaintCall;
use palantir_render::parts::FrameScene;
use palantir_widgets::{Button, Theme, WidgetsTheme};

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

const RIPPLE_ID: EffectId = EffectId(0);
const SPARKLE_ID: EffectId = EffectId(1);
const COLOR: RgbaF32 = RgbaF32::new(0.25, 0.5, 0.75, 0.125);
const HIGHLIGHT: RgbaF32 = RgbaF32::new(0.5, 0.25, 0.125, 0.75);

#[derive(Debug, PartialEq)]
struct PressDraw {
    effect: EffectId,
    time: f32,
    rect: Rect,
    corners: Corners,
    input: PressParams,
}

fn press_draws(h: &Harness) -> Vec<PressDraw> {
    let scene = FrameScene::of(h.ui());
    let words = &scene.forest.record_store.effect_params;
    h.encode_paint()
        .calls
        .iter()
        .filter_map(|call| match call {
            PaintCall::Effect(p, _) => {
                let PlacedClosed::Box(PlacedBox { rect, corners }) = p.geometry else {
                    panic!("a press effect paints its button's rect");
                };
                Some(PressDraw {
                    effect: p.paint.effect,
                    time: p.paint.time,
                    rect,
                    corners,
                    input: bytemuck::pod_read_unaligned(bytemuck::cast_slice(
                        &words[p.paint.params.range()],
                    )),
                })
            }
            _ => None,
        })
        .collect()
}

/// A window whose buttons press with `effect` in Material's times, 0.225 s in and 0.15 s
/// out, and the button it records, 80 × 30 at the top left; one frame shown at 0.
fn pressing(effect: EffectName<PressParams>) -> (Harness, impl FnMut(&mut Ui)) {
    let mut h = Harness::mono(UVec2::new(200, 80));
    let scheme = h.ui().color_scheme();
    let mut theme = Theme::stock(scheme);
    theme.base.transition = AnimationSpec::SNAP;
    theme.widgets.button.defaults.press = Some(PressEffect {
        effect,
        color: COLOR,
        highlight: HIGHLIGHT,
        enter: ms(225),
        exit: ms(150),
    });
    h.set_scheme_theme(scheme, theme).unwrap();
    let id = WidgetId::from_hash("button");
    let record = move |ui: &mut Ui| {
        Button::unlabeled().id(id).size((80.0, 30.0)).show(ui);
    };
    let mut record = record;
    h.frame(&mut record);
    (h, record)
}

fn input(released: f32) -> PressParams {
    PressParams {
        color: COLOR,
        highlight: HIGHLIGHT,
        point: Vec2::new(30.0, 10.0),
        released_seconds: released,
        enter_seconds: 0.225,
        exit_seconds: 0.15,
        seed: 1.0,
        pad0: 0.0,
        pad1: 0.0,
    }
}

/// A press draws its ripple over the button's rect and inside its corners, from the point it
/// landed at, its time running from the press: 0 at the press, 0.1 s later 0.1, held at the
/// enter's 0.225 while the button stays down. The release at 1.3 s, 0.3 s in, fades over 0.15
/// s from itself, as the enter ran: 0.4 at 1.4 s. A press 1 s in seeds 1 s mod 64 = 1.
#[test]
fn a_press_draws_its_effect_timed_from_the_press() {
    let (mut h, mut record) = pressing(EffectName::RIPPLE);
    assert_eq!(press_draws(&h), [], "no press, no draw");
    let id = WidgetId::from_hash("button");
    let rect = h.ui().response_for(id).rect.unwrap();
    let corners = h
        .ui_mut()
        .theme_part::<WidgetsTheme>()
        .button
        .unselected
        .active
        .chrome
        .corners;
    h.set_time(ms(1000));
    h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
    let draw = |time: f32, released: f32| PressDraw {
        effect: RIPPLE_ID,
        time,
        rect,
        corners,
        input: input(released),
    };
    for (at, time) in [(1000, 0.0), (1100, 0.1), (1300, 0.225)] {
        h.set_time(ms(at)).frame(&mut record);
        assert_eq!(press_draws(&h), [draw(time, -1.0)], "held, at {at} ms");
    }
    h.release(PointerButton::Left);
    h.set_time(ms(1300)).frame(&mut record);
    assert_eq!(press_draws(&h), [draw(0.3, 0.3)], "released");
    h.set_time(ms(1400)).frame(&mut record);
    assert_eq!(press_draws(&h), [draw(0.4, 0.3)], "fading");
    h.set_time(ms(1450)).frame(&mut record);
    assert_eq!(press_draws(&h), [], "a record at its end, 1.45 s, drops it");
    assert!(
        h.ui().state::<PressList>(id).is_none(),
        "no live press, no row"
    );
}

/// A button no one pressed holds no press row. A press held when the button turns disabled
/// ends at that frame, as a disabled state reads no button: disabled at 1.1 s, 0.1 s in, it
/// fades from the enter's end, so it reads 0.1 with `released` 0.1, not a ripple held on.
#[test]
fn a_press_ends_where_its_widget_turns_disabled() {
    let (mut h, mut record) = pressing(EffectName::RIPPLE);
    let id = WidgetId::from_hash("button");
    assert!(h.ui().state::<PressList>(id).is_none(), "never pressed");
    h.set_time(ms(1000));
    h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
    h.frame(&mut record);
    let mut disabled = |ui: &mut Ui| {
        Button::unlabeled()
            .id(id)
            .size((80.0, 30.0))
            .disabled(true)
            .show(ui);
    };
    h.set_time(ms(1100)).frame(&mut disabled);
    let read: Vec<(f32, f32)> = press_draws(&h)
        .iter()
        .map(|draw| (draw.time, draw.input.released_seconds))
        .collect();
    assert_eq!(read, [(0.1, 0.1)]);
}

/// A press whose release lands under a theme that draws none ends there: the theme that draws
/// presses, set again 40 ms later, fades nothing out.
#[test]
fn a_press_that_ends_under_a_theme_with_none_is_gone() {
    let (mut h, mut record) = pressing(EffectName::RIPPLE);
    let id = WidgetId::from_hash("button");
    let scheme = h.ui().color_scheme();
    let drawing = h.ui().shown_theme().clone();
    let mut plain = WidgetsTheme::clone(&drawing.part().unwrap());
    plain.button.defaults.press = None;
    let plain = drawing.clone().with(plain);
    h.set_time(ms(1000));
    h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
    h.frame(&mut record);
    assert_eq!(press_draws(&h).len(), 1, "premise: held");
    h.set_scheme_theme(scheme, plain).unwrap();
    h.set_time(ms(1020)).frame(&mut record);
    assert_eq!(press_draws(&h), [], "the theme draws none");
    h.release(PointerButton::Left);
    h.set_time(ms(1040)).frame(&mut record);
    assert!(h.ui().state::<PressList>(id).is_none(), "the press is gone");
    h.set_scheme_theme(scheme, drawing).unwrap();
    h.set_time(ms(1060)).frame(&mut record);
    assert_eq!(press_draws(&h), []);
}

/// The activation key on a focused button taps it: a press at its center, (40, 15), released
/// in its own frame, so it reads 0 with `released` 0.
#[test]
fn an_activation_key_taps_the_center() {
    let (mut h, mut record) = pressing(EffectName::RIPPLE);
    let id = WidgetId::from_hash("button");
    h.ui_mut().focus(id);
    h.frame(&mut record);
    h.set_time(ms(1000));
    h.key(Key::Char(' '));
    h.frame(&mut record);
    let read: Vec<(Vec2, f32, f32)> = press_draws(&h)
        .iter()
        .map(|draw| (draw.input.point, draw.time, draw.input.released_seconds))
        .collect();
    assert_eq!(read, [(Vec2::new(40.0, 15.0), 0.0, 0.0)]);
}

/// Under reduced motion a press shows its end at once, as any decorative pass does: held, the
/// grown ripple at the enter's 0.225; released at 1.1 s, 0.1 s in, its end, max(0.1, 0.225)
/// + 0.15 = 0.375, where the effect paints nothing.
#[test]
fn reduced_motion_shows_a_press_at_its_end() {
    let (mut h, mut record) = pressing(EffectName::RIPPLE);
    h.set_system_reductions(Reductions {
        motion: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.set_time(ms(1000));
    h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
    h.frame(&mut record);
    let times = |h: &Harness| -> Vec<(f32, f32)> {
        press_draws(h)
            .iter()
            .map(|draw| (draw.time, draw.input.released_seconds))
            .collect()
    };
    assert_eq!(times(&h), [(0.225, -1.0)], "held");
    h.release(PointerButton::Left);
    h.set_time(ms(1100)).frame(&mut record);
    assert_eq!(times(&h), [(0.375, 0.1)], "released");
}

/// Under the power saver the sparkle ripple paints the flat one its source names, with the
/// same press: id 1 at full power, id 0 saved.
#[test]
fn the_power_saver_swaps_the_sparkle_for_the_flat_ripple() {
    let (mut h, mut record) = pressing(EffectName::SPARKLE);
    h.set_time(ms(1000));
    h.press(Vec2::new(30.0, 10.0), PointerButton::Left);
    h.frame(&mut record);
    let effects =
        |h: &Harness| -> Vec<EffectId> { press_draws(h).iter().map(|draw| draw.effect).collect() };
    assert_eq!(effects(&h), [SPARKLE_ID]);
    h.set_system_reductions(Reductions {
        power: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.set_time(ms(1050)).frame(&mut record);
    assert_eq!(effects(&h), [RIPPLE_ID]);
}
