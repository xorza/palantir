//! `Tooltip` tests: fake pointer hover and the `Ui` frame clock over several frames.

use crate::primitives::layout::anchor::Anchor;
use crate::ui::frame_report::FrameProcessing;

use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::paint::chrome::Chrome;
use crate::scene::layer::Layer;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::slider::Slider;
use crate::widgets::tooltip::{LastTooltip, Tooltip, TooltipState};
use glam::{UVec2, Vec2};
use std::time::Duration;

impl TooltipState {
    const fn is_visible(&self) -> bool {
        matches!(self, Self::Visible)
    }

    const fn hover_started_at(&self) -> Option<Duration> {
        match self {
            Self::Hovering { since } => Some(*since),
            Self::Idle | Self::Visible | Self::Dismissed => None,
        }
    }
}

const SURFACE: UVec2 = UVec2::new(400, 300);

/// The response of a trigger at `rect` with the pointer over it.
fn hovered(id: WidgetId, rect: Rect) -> Response {
    Response {
        rect: Some(rect),
        pointer_over: true,
        ..Response::idle(id)
    }
}

#[test]
fn tooltip_near_right_edge_keeps_natural_width() {
    const TEXT: &str = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda";
    let reference = visible_tooltip_at(40.0, TEXT);
    let ui = visible_tooltip_at(350.0, TEXT);
    let bubble_id = Tooltip::bubble_id(WidgetId::from_hash("edge-trigger"));
    let reference_bubble = reference
        .ui()
        .response_for(bubble_id)
        .rect
        .expect("reference tooltip bubble");
    let bubble = ui
        .ui()
        .response_for(bubble_id)
        .rect
        .expect("edge tooltip bubble");

    assert_eq!(bubble.size.w, reference_bubble.size.w);
    assert_eq!(bubble.max().x, SURFACE.x as f32);
}

#[test]
fn content_growth_and_shrink_reposition_without_input_or_settling() {
    let short = String::from("tip");
    let long = String::from(
        "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron",
    );

    let mut h = Harness::mono(SURFACE);
    let trigger_id = WidgetId::from_hash("dynamic-tooltip-trigger");
    let trigger = Rect::new(350.0, 250.0, 40.0, 24.0);
    let snapshot = hovered(trigger_id, trigger);
    let bubble_id = Tooltip::bubble_id(trigger_id);
    let frame = |h: &mut Harness, text: &str| {
        let report = h.frame_recorded(|ui| {
            Tooltip::on(&snapshot, text).delay(Duration::ZERO).show(ui);
        });
        assert_eq!(
            report.processing,
            FrameProcessing::SingleLayout,
            "tooltip placement must be single-pass"
        );
        h.rect(bubble_id).expect("tooltip bubble arranged")
    };

    let small = frame(&mut h, &short);
    let large = frame(&mut h, &long);
    let shrunk = frame(&mut h, &short);
    let above_edge = trigger.min.y - h.ui().theme().tooltip.gap;

    assert_eq!(small.max().y, above_edge);
    assert_eq!(large.max().y, above_edge);
    // Mono at 12 px: 6 px a char, 14.40625 px a line (14.4 snapped to 1/64), a block rounded up
    // to whole pixels, inside 12 + 12 by 4 + 4 padding and a 1 px border. "tip" is one 18 px
    // line, a 15 px block; the long text wraps at 280 - 26 = 254 (42 chars) between words, onto
    // two lines of 40, a block of 28.8125 rounded up to 29.
    assert_eq!(small.size, Size::new(18.0 + 26.0, 15.0 + 10.0));
    assert_eq!(large.size, Size::new(240.0 + 26.0, 29.0 + 10.0));
    assert_eq!(large.max().x, SURFACE.x as f32);
    assert_eq!(
        shrunk, small,
        "shrinking must restore placement immediately"
    );
}

#[test]
fn tooltip_breaks_long_tokens_inside_bubble() {
    let ui = visible_tooltip_at(
        40.0,
        "averylongtooltiptokenwithoutanybreakpointsaverylongtooltiptoken",
    );
    let bubble_id = Tooltip::bubble_id(WidgetId::from_hash("edge-trigger"));
    let bubble = ui.rect(bubble_id).expect("tooltip bubble");
    let shaped = ui
        .ui()
        .plane_layout(Layer::Tooltip)
        .text_shapes
        .first()
        .expect("tooltip text shaped");
    // Forty-two 6 px chars a line, broken mid-token, inside 26 px of padding and border; two
    // 14.40625 px lines, a block of 28.8125 rounded up to 29.
    assert_eq!(shaped.extent.size, Size::new(252.0, 29.0));
    assert_eq!(bubble.size.w, 252.0 + 26.0);
    assert!(
        shaped.extent.size.w <= bubble.size.w - ui.ui().theme().tooltip.padding.sums().w,
        "text width {} must fit inside bubble width {}",
        shaped.extent.size.w,
        bubble.size.w,
    );
}

/// The bubble's text names only its 12 px size, so the leading is `Theme::text`'s, set after the
/// theme was built: "tip" at 2x leads at 12 * 2 = 24 px, not the stock 14.40625, and stays
/// 3 * 6 wide.
#[test]
fn tooltip_text_inherits_the_ambient_leading() {
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().text.line_height_factor = 2.0;
    let snapshot = hovered(
        WidgetId::from_hash("leading-trigger"),
        Rect::new(40.0, 40.0, 40.0, 24.0),
    );
    h.frame(|ui| {
        Tooltip::on(&snapshot, "tip").delay(Duration::ZERO).show(ui);
    });
    let shaped = h
        .ui()
        .plane_layout(Layer::Tooltip)
        .text_shapes
        .first()
        .expect("tooltip text shaped");
    assert_eq!(shaped.extent.size, Size::new(18.0, 24.0));
}

/// The bubble takes its box from [`Configure`] like any widget (so it has `margin`). Its id
/// derives from the trigger, but an explicit `.id(...)` wins, as explicit spacing beats the theme.
#[test]
fn configure_reaches_the_bubble_and_explicit_id_beats_the_derived_one() {
    let trigger_id = WidgetId::from_hash("unbounded-tooltip-trigger");
    let snapshot = hovered(trigger_id, Rect::new(40.0, 40.0, 40.0, 24.0));

    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        Tooltip::on(&snapshot, "tip")
            .chrome(Chrome::NONE)
            .padding(Spacing::ZERO)
            .margin(Spacing::all(7.0))
            .max_size(Size::INF)
            .delay(Duration::ZERO)
            .show(ui);
    });

    let derived = Tooltip::bubble_id(trigger_id);
    let bubble = h.node_of(derived).expect("tooltip bubble node");
    assert_eq!(bubble.plane.layer, Layer::Tooltip);
    let tree = h.ui().tree(Layer::Tooltip);
    let idx = bubble.node.idx();
    assert_eq!(tree.records.layout()[idx].padding, Spacing::ZERO);
    assert_eq!(tree.records.layout()[idx].margin, Spacing::all(7.0));
    assert_eq!(tree.bounds(bubble.node).max_size, Size::INF);

    // Same trigger, caller-set id: the derived one must not appear.
    let explicit = WidgetId::from_hash("my-own-bubble");
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        Tooltip::on(&snapshot, "tip")
            .id(explicit)
            .delay(Duration::ZERO)
            .show(ui);
    });
    assert_eq!(
        h.node_of(explicit).map(|at| at.plane.layer),
        Some(Layer::Tooltip),
        "an explicit id must reach the recorded bubble",
    );
    assert_eq!(
        h.node_of(derived),
        None,
        "the trigger-derived id must not also be recorded",
    );
}

fn visible_tooltip_at(trigger_x: f32, text: &'static str) -> Harness {
    let mut h = Harness::mono(SURFACE);
    let trigger_id = WidgetId::from_hash("edge-trigger");
    let snapshot = hovered(trigger_id, Rect::new(trigger_x, 40.0, 40.0, 24.0));
    for why in [
        "measured placement resolves in the layout pass",
        "a measured tooltip stays single-pass",
    ] {
        let report = h.frame_recorded(|ui| {
            Tooltip::on(&snapshot, text).delay(Duration::ZERO).show(ui);
        });
        assert_eq!(report.processing, FrameProcessing::SingleLayout, "{why}");
    }
    h
}

/// An empty label never becomes active: no state row turns visible and the layer stays empty.
/// The fixture is the visible cases', which makes the empty layer meaningful.
#[test]
fn empty_label_records_no_bubble() {
    let empty = visible_tooltip_at(20.0, "");
    let baseline = empty.ui().tree(Layer::Tooltip).records.len();
    assert!(
        !empty
            .ui()
            .state::<TooltipState>(WidgetId::from_hash("edge-trigger"))
            .is_some_and(TooltipState::is_visible),
        "an empty tooltip must never become visible",
    );

    let shown = visible_tooltip_at(20.0, "tip");
    assert!(
        shown
            .state::<TooltipState>(WidgetId::from_hash("edge-trigger"))
            .unwrap()
            .is_visible(),
        "control: the same fixture with text turns its row visible",
    );
    assert_eq!(
        shown.ui().tree(Layer::Tooltip).records.len(),
        baseline + 3,
        "the same fixture with text records the bubble, the frame its material draws in, and its \
         label beyond the empty one ({baseline} records)",
    );
}

/// The bubble shows at its delay and no sooner, after an uptime where an `f32` second would lose
/// the milliseconds, and the first hovering frame asks for the frame that shows it. A delay
/// shortened mid-hover asks for the sooner one: 100 ms after a start 50 ms ago, not 250.
#[test]
fn tooltip_delay_keeps_subsecond_precision_after_long_uptime() {
    let ms = Duration::from_millis;
    let trigger_id = WidgetId::from_hash("long-uptime-trigger");
    let snapshot = hovered(trigger_id, Rect::new(40.0, 40.0, 40.0, 24.0));
    let record_at = |h: &mut Harness, time: Duration, delay: Duration| {
        h.set_time(time)
            .frame(|ui| {
                Tooltip::on(&snapshot, "tip").delay(delay).show(ui);
            })
            .repaint_at
    };
    let state = |h: &Harness| *h.ui().state::<TooltipState>(trigger_id).unwrap();
    let started_at = Duration::from_secs(1 << 24);

    let mut h = Harness::mono(SURFACE);
    let wake = record_at(&mut h, started_at, ms(250));
    assert_eq!(wake, Some(started_at + ms(250)));
    assert_eq!(state(&h).hover_started_at(), Some(started_at));

    record_at(&mut h, started_at + ms(249), ms(250));
    assert!(!state(&h).is_visible());

    record_at(&mut h, started_at + ms(250), ms(250));
    assert!(state(&h).is_visible());

    let mut h = Harness::mono(SURFACE);
    record_at(&mut h, started_at, ms(250));
    let wake = record_at(&mut h, started_at + ms(50), ms(100));
    assert_eq!(wake, Some(started_at + ms(100)));
}

#[test]
fn tooltip_state_is_swept_with_trigger_while_global_state_persists() {
    let mut h = Harness::mono(SURFACE);
    let trigger_id = WidgetId::from_hash("transient-trigger");
    let root_id = WidgetId::from_hash("root");
    let record = |ui: &mut Ui| {
        Panel::vstack().id(root_id).show(ui, |ui| {
            let trigger = Button::new().id(trigger_id).label("hi").show(ui);
            Tooltip::on(&trigger, "tip").show(ui);
        });
    };

    h.frame(record);
    assert!(
        h.ui().state::<TooltipState>(trigger_id).is_none(),
        "an idle trigger must not materialize a state row",
    );
    assert!(
        h.ui().singleton::<LastTooltip>().is_none(),
        "nothing has been visible yet, so the singleton holds no value either",
    );

    // Hover lands a frame late (the response reads the previous frame's cascade), so the timer
    // starts on the second frame and the 500 ms delay elapses on the third.
    h.hover(trigger_id);
    h.frame(record);
    h.advance(Duration::from_millis(600)).frame(record);

    assert!(h.ui().state::<TooltipState>(trigger_id).is_some());
    assert!(
        h.ui()
            .state::<TooltipState>(trigger_id.with("tooltip"))
            .is_none(),
        "per-trigger state must not use an unrecorded synthetic id",
    );
    assert!(
        h.ui().singleton::<LastTooltip>().is_some(),
        "the intentional global singleton must exist",
    );

    h.advance(Duration::from_millis(16)).frame(|ui| {
        Panel::vstack().id(root_id).show(ui, |_ui| {});
    });

    assert!(h.ui().state::<TooltipState>(trigger_id).is_none());
    assert!(h.ui().singleton::<LastTooltip>().is_some());
}

/// Hovering throughout, over frames of a fixed dt: invisible until `time >= delay`, then visible;
/// moving off the trigger hides it.
#[test]
fn delay_gates_visibility() {
    let mut h = Harness::mono(SURFACE);

    let mut captured: Option<WidgetId> = None;
    let record_at_secs = |h: &mut Harness, secs: f32, captured: &mut Option<WidgetId>| {
        h.set_time(Duration::from_secs_f32(secs)).frame(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    let r = Button::new()
                        .id(WidgetId::from_hash("trig"))
                        .label("hi")
                        .show(ui);
                    *captured = Some(r.id);
                    Tooltip::on(&r, "tip")
                        .delay(Duration::from_millis(300))
                        .show(ui);
                });
        });
    };

    record_at_secs(&mut h, 0.0, &mut captured);
    let trigger_id = captured.expect("button id");

    h.hover(trigger_id);
    record_at_secs(&mut h, 0.05, &mut captured);
    h.hover(trigger_id);
    record_at_secs(&mut h, 0.1, &mut captured);
    let early = *h.state::<TooltipState>(trigger_id).unwrap();
    assert!(
        !early.is_visible(),
        "tooltip must stay hidden before delay elapses"
    );
    assert_eq!(
        early.hover_started_at(),
        Some(Duration::from_secs_f32(0.05)),
        "the hover begins on the frame the pointer first reached the trigger",
    );

    // Tick past the delay, advancing 0.1 s a frame from 0.2 s. The delay ends at
    // 0.05 + 0.3 = 0.35 s: the 0.3 s frame is 250 ms in (hidden); the 0.4 s frame,
    // tick 2, is 350 ms in and first shows.
    let mut t = 0.1_f32;
    let mut first_visible = None;
    for tick in 0..20 {
        t += 0.1;
        h.hover(trigger_id);
        record_at_secs(&mut h, t, &mut captured);
        if first_visible.is_none() && h.state::<TooltipState>(trigger_id).unwrap().is_visible() {
            first_visible = Some(tick);
        }
    }
    assert_eq!(
        first_visible,
        Some(2),
        "the first visible frame is the 0.4 s one"
    );
    assert!(h.state::<TooltipState>(trigger_id).unwrap().is_visible());
    assert_eq!(
        h.ui().tree(Layer::Tooltip).records.len(),
        3,
        "the Tooltip layer holds the bubble, the frame its material draws in, and its label",
    );

    h.ui_mut().theme_mut().tooltip.warmup = Duration::ZERO;
    t += 0.1;
    h.hover(Vec2::new(350.0, 250.0));
    record_at_secs(&mut h, t, &mut captured);
    assert!(
        !h.ui()
            .state::<TooltipState>(trigger_id)
            .unwrap()
            .is_visible()
    );

    t += 0.1;
    h.hover(trigger_id);
    record_at_secs(&mut h, t, &mut captured);
    assert!(
        !h.ui()
            .state::<TooltipState>(trigger_id)
            .unwrap()
            .is_visible(),
        "zero warmup must not bypass the delay on a new hover",
    );
}

/// A tooltip on a trigger inside a popup body must record into the `Tooltip` layer without
/// tripping the layer-nesting assert (the overlay scope is claimed while the scope is `Popup`).
#[test]
fn tooltip_inside_popup_records_without_panic() {
    use crate::widget_core::click_outside::ClickOutside;
    use crate::widgets::popup::Popup;

    let mut h = Harness::mono(SURFACE);

    let popup_anchor = Vec2::new(40.0, 40.0);
    let mut captured: Option<WidgetId> = None;
    let record_at_secs = |h: &mut Harness, secs: f32, captured: &mut Option<WidgetId>| {
        h.set_time(Duration::from_secs_f32(secs)).frame(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Popup::new()
                        .anchor(Anchor::at_point(popup_anchor))
                        .id(WidgetId::from_hash("popup"))
                        .click_outside(ClickOutside::Dismiss)
                        .padding(4.0)
                        .show(ui, |ui| {
                            let r = Button::new()
                                .id(WidgetId::from_hash("trig"))
                                .label("hi")
                                .show(ui);
                            *captured = Some(r.id);
                            Tooltip::on(&r, "tip")
                                .delay(Duration::from_millis(300))
                                .show(ui);
                        });
                });
        });
    };

    record_at_secs(&mut h, 0.0, &mut captured);
    record_at_secs(&mut h, 0.01, &mut captured);
    let trigger_id = captured.expect("button id");
    // Each frame re-hovers and advances Ui-time 0.1 s; hover lags a frame.
    let mut t = 0.01_f32;
    for _ in 0..20 {
        t += 0.1;
        h.hover(trigger_id);
        record_at_secs(&mut h, t, &mut captured);
    }

    let state = *h.state::<TooltipState>(trigger_id).unwrap();
    assert!(
        state.is_visible(),
        "tooltip on a popup-nested trigger must become visible after the delay ({state:?})",
    );

    // The bubble records into the Tooltip layer, a root distinct from the Popup.
    assert_eq!(
        h.ui().tree(Layer::Tooltip).records.len(),
        3,
        "the Tooltip layer holds the bubble raised inside the popup, the frame its material draws \
         in, and its label",
    );
}

/// `when_disabled` must reach a disabled trigger, observing the pointer over a widget that can
/// do nothing with it. Off by default: the same fixture without it shows nothing.
#[test]
fn when_disabled_reaches_a_disabled_trigger() {
    let visible_after_hover = |allow: bool| {
        let mut h = Harness::mono(SURFACE);
        let trigger_id = WidgetId::from_hash("disabled-trigger");
        let record = |h: &mut Harness, secs: f32| {
            h.set_time(Duration::from_secs_f32(secs)).frame_value(|ui| {
                Panel::vstack()
                    .id(WidgetId::from_hash("root"))
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| {
                        let r = Button::new()
                            .id(trigger_id)
                            .label("save")
                            .disabled(true)
                            .show(ui);
                        Tooltip::on(&r, "nothing to save yet")
                            .when_disabled(allow)
                            .delay(Duration::from_millis(300))
                            .show(ui);
                        r.disabled
                    })
                    .inner
            })
        };

        assert!(record(&mut h, 0.0), "fixture: the trigger is disabled");
        let mut t = 0.0_f32;
        for _ in 0..10 {
            t += 0.1;
            h.hover(trigger_id);
            record(&mut h, t);
        }
        // No row is the off answer: a never-activating tooltip stores nothing. The
        // `true` row is the control that the id is the one a visible tooltip writes.
        h.ui()
            .state::<TooltipState>(trigger_id)
            .is_some_and(TooltipState::is_visible)
    };

    assert!(
        visible_after_hover(true),
        "the flag reaches a disabled trigger"
    );
    assert!(
        !visible_after_hover(false),
        "and off by default it does not"
    );
}

/// The stock `max_size` (280 wide) is a default, so an authored `min_size` above it raises the
/// bound instead of panicking.
#[test]
fn an_authored_min_above_the_themed_max_width_wins() {
    let mut h = Harness::mono(SURFACE);
    let trigger_id = WidgetId::from_hash("wide-tip-trigger");
    let snapshot = hovered(trigger_id, Rect::new(20.0, 40.0, 40.0, 24.0));
    h.prime(2, |ui| {
        Tooltip::on(&snapshot, "wide")
            .delay(Duration::ZERO)
            .min_size((300.0, 0.0))
            .show(ui);
    });
    let bubble = h.rect(Tooltip::bubble_id(trigger_id)).unwrap();
    assert_eq!(bubble.size.w, 300.0);
}

/// A press or Escape hides a shown bubble, and it stays hidden while the pointer rests on the
/// trigger; once the pointer leaves, a return shows it again. Under a zero delay each case shows
/// the bubble on its first frame.
#[test]
fn a_press_or_escape_dismisses_until_the_pointer_leaves() {
    let trigger_id = WidgetId::from_hash("dismissed-trigger");
    let snapshot = |pointer_over: bool| Response {
        rect: Some(Rect::new(100.0, 100.0, 40.0, 24.0)),
        pointer_over,
        ..Response::idle(trigger_id)
    };
    let show = |h: &mut Harness, pointer_over: bool| {
        let shown = snapshot(pointer_over);
        let mut visible = false;
        h.frame(|ui| {
            visible = Tooltip::on(&shown, "tip")
                .delay(Duration::ZERO)
                .show(ui)
                .visible;
        });
        visible
    };
    for dismiss in ["press", "escape"] {
        let mut h = Harness::mono(SURFACE);
        assert!(show(&mut h, true), "{dismiss}: shown");
        if dismiss == "press" {
            h.press(Vec2::new(120.0, 112.0), PointerButton::Left);
        } else {
            h.key(Key::Escape);
        }
        assert!(!show(&mut h, true), "{dismiss}: hidden");
        assert!(
            !show(&mut h, true),
            "{dismiss}: still hidden on the trigger"
        );
        assert!(!show(&mut h, false), "{dismiss}: the pointer left");
        assert!(show(&mut h, true), "{dismiss}: shown on the return");
    }
}

/// Escape hides the bubble of the hovered button wherever it is granted: with no focus, with it on
/// either button, and from a panel with a scope of its own beside another with one.
#[test]
fn escape_hides_a_tooltip_over_any_scope() {
    let ids = ["escape-a", "escape-b"].map(WidgetId::from_hash);
    for scoped in [false, true] {
        for focus in [None, Some(ids[0]), Some(ids[1])] {
            for hovered in ids {
                let record = |ui: &mut Ui| {
                    let mut panel = Panel::hstack().auto_id().gap(20.0);
                    if scoped {
                        panel = panel.input_scope(KeyFilter::ESCAPE);
                    }
                    panel.show(ui, |ui| {
                        for id in ids {
                            let trigger = Button::new().id(id).label("x").show(ui);
                            Tooltip::on(&trigger, "tip").delay(Duration::ZERO).show(ui);
                        }
                    });
                };
                let shown = |h: &Harness| h.rect(Tooltip::bubble_id(hovered)).is_some();
                let mut h = Harness::mono(SURFACE);
                h.frame(record);
                if let Some(focus) = focus {
                    h.ui_mut().set_focus(focus);
                }
                h.hover(hovered);
                h.prime(2, record);
                assert!(shown(&h), "premise");
                h.key(Key::Escape);
                h.frame(record);
                assert!(!shown(&h), "scoped {scoped}, {focus:?}, over {hovered:?}");
            }
        }
    }
}

/// A slider dragged off itself and back shows no bubble over the value it drags, nor as the button
/// lifts there: the pointer leaves first. A press in the frame the pointer arrives holds the bubble
/// back too, past its delay.
#[test]
fn a_held_trigger_shows_no_tooltip() {
    let ms = Duration::from_millis;
    let id = WidgetId::from_hash("held-slider");
    let [on, off] = [Vec2::new(60.0, 9.0), Vec2::new(60.0, 200.0)];
    let frame = |h: &mut Harness, delay: Duration| {
        let mut value = 0.5;
        h.frame_value(|ui| {
            let slider = Slider::new(&mut value, 0.0..=1.0)
                .id(id)
                .size((200.0, 18.0))
                .show(ui);
            Tooltip::on(&slider.response, "tip")
                .delay(delay)
                .show(ui)
                .visible
        })
    };
    let zero = Duration::ZERO;
    let mut h = Harness::mono(SURFACE);
    frame(&mut h, zero);
    h.hover(on);
    assert!(frame(&mut h, zero), "premise");
    h.press(on, PointerButton::Left);
    assert!(!frame(&mut h, zero), "pressed");
    h.drag_to(off);
    assert!(!frame(&mut h, zero), "off");
    h.hover(on);
    assert!(!frame(&mut h, zero), "back");
    h.release(PointerButton::Left);
    assert!(!frame(&mut h, zero), "released");
    h.hover(off);
    assert!(!frame(&mut h, zero), "left");
    h.hover(on);
    assert!(frame(&mut h, zero), "returned");

    let mut h = Harness::mono(SURFACE);
    frame(&mut h, ms(500));
    h.press(on, PointerButton::Left);
    h.release(PointerButton::Left);
    for at in [16, 600, 1200] {
        h.set_time(ms(at));
        assert!(!frame(&mut h, ms(500)), "at {at} ms");
    }
}

/// A tooltip stays warm from the frame that hides it, however long it was read: the next trigger
/// shows its own at once, recorded before the last one or after it, and for the theme's second of
/// warmup after the pointer left for empty space. A trigger that left the tree while its tooltip
/// showed, or stays with no tooltip attached, warms nothing.
#[test]
fn a_tooltip_read_for_long_keeps_the_next_one_warm() {
    let ms = Duration::from_millis;
    let [a, b] = ["warm-a", "warm-b"].map(WidgetId::from_hash);
    let empty = Vec2::new(350.0, 250.0);
    let record_some = |ui: &mut Ui, ids: &[WidgetId], attached: &[WidgetId]| {
        Panel::hstack().auto_id().gap(20.0).show(ui, |ui| {
            for &id in ids {
                let trigger = Button::new().id(id).label("x").show(ui);
                if attached.contains(&id) {
                    Tooltip::on(&trigger, "tip").show(ui);
                }
            }
        });
    };
    let record = |ui: &mut Ui, ids: &[WidgetId]| record_some(ui, ids, ids);
    let visible = |h: &Harness, id: WidgetId| {
        h.ui()
            .state::<TooltipState>(id)
            .is_some_and(TooltipState::is_visible)
    };
    // `a`'s tooltip on show since 0.5 s, with no frame after it.
    let shown = |ids: &[WidgetId]| {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| record(ui, ids));
        h.hover(a);
        h.frame(|ui| record(ui, ids));
        h.set_time(ms(500)).frame(|ui| record(ui, ids));
        assert!(visible(&h, a), "premise");
        h
    };
    for ids in [[a, b], [b, a]] {
        let mut h = shown(&ids);
        h.hover(b);
        h.set_time(ms(3000)).frame(|ui| record(ui, &ids));
        assert_eq!([a, b].map(|id| visible(&h, id)), [false, true]);
        assert_eq!(
            h.ui().singleton(),
            Some(&LastTooltip::Shown {
                trigger: b,
                bubble: Tooltip::bubble_id(b)
            }),
            "the one it left does not take the claim back"
        );

        for (back, want) in [(3900, true), (4100, false)] {
            let mut h = shown(&ids);
            h.hover(empty);
            h.set_time(ms(3000)).frame(|ui| record(ui, &ids));
            h.hover(b);
            h.set_time(ms(back)).frame(|ui| record(ui, &ids));
            assert_eq!(visible(&h, b), want, "back at {back} ms");
        }
    }

    let mut h = shown(&[a, b]);
    h.set_time(ms(3000)).frame(|ui| record(ui, &[b]));
    h.hover(b);
    h.set_time(ms(3016)).frame(|ui| record(ui, &[b]));
    assert!(!visible(&h, b), "the trigger that showed it is gone");

    let mut h = shown(&[a, b]);
    let detached = |ui: &mut Ui| record_some(ui, &[a, b], &[b]);
    h.set_time(ms(3000)).frame(detached);
    h.hover(b);
    for (at, want) in [(5000, false), (5499, false), (5500, true)] {
        h.set_time(ms(at)).frame(detached);
        assert_eq!(visible(&h, b), want, "over a tooltip detached, at {at} ms");
    }
}
