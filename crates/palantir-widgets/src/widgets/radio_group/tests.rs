use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::tests_kit::panics;
use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::widgets::block::Block;
use crate::widgets::edit::Edit;
use crate::widgets::panel::Panel;
use crate::widgets::radio_group::segment_option::coverage;
use crate::widgets::radio_group::segment_track::PillMemory;
use crate::widgets::radio_group::segment_track::SegmentTrack;
use crate::widgets::radio_group::segmented_theme::SegmentedTheme;
use crate::widgets::radio_group::{RadioGroup, RadioLook, option_id};
use crate::widgets::text::Text;
use palantir_core::{
    AnimationSpec, Axis, Brush, Configure, Easing, HAlign, IconTable, Key, Modifiers, Rect,
    Reduction, Reductions, Spacing, TextWrap, Visibility, WidgetId,
};
use palantir_host::Harness;
use palantir_render::DrawnPaint;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pick {
    A,
    B,
    C,
}

const PICKS: [Pick; 3] = [Pick::A, Pick::B, Pick::C];
const LOOKS: [RadioLook<'static>; 2] = [RadioLook::Pip(None), RadioLook::Segment(None)];

/// An icon of one color, for a test that reads no more of it than its rect.
const ONE_COLOR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="24" height="24" fill="#4080c0"/></svg>"##;

const GROUP: WidgetId = WidgetId::named("group");

fn option(idx: u32) -> WidgetId {
    option_id(GROUP, idx)
}

type Picking = Edit<Option<Pick>>;

/// A Tab stop, the group of the three picks in `look`, and another Tab stop, in record order.
fn record(ui: &mut Ui<Picking>, look: RadioLook<'_>, disabled: bool, cur: Option<Pick>) {
    Panel::vstack().auto_id().show(ui, |ui| {
        Block::new()
            .id(WidgetId::from_hash("before"))
            .focusable(true)
            .show(ui);
        RadioGroup::new(&cur)
            .id(GROUP)
            .axis(Axis::X)
            .look(look)
            .disabled(disabled)
            .show(ui, |ui, options| {
                for pick in PICKS {
                    options
                        .option(Some(pick))
                        .label(format!("{pick:?}"))
                        .show(ui);
                }
            })
            .on_event(ui, |edit| edit);
        Block::new()
            .id(WidgetId::from_hash("after"))
            .focusable(true)
            .show(ui);
    });
}

/// One frame of [`record`], and the edits the group gave ahead of it.
fn frame(h: &mut Harness<Picking>, look: RadioLook<'_>, cur: &mut Option<Pick>) -> Vec<Picking> {
    h.frame_moving(cur, |ui, cur| record(ui, look, false, *cur))
}

fn settled(look: RadioLook<'_>, cur: &mut Option<Pick>) -> Harness<Picking> {
    let mut h = harness_kit::acting(UVec2::new(400, 200));
    for _ in 0..2 {
        frame(&mut h, look, cur);
    }
    h
}

/// The edits of a pick, which commits at once.
const fn step(pick: Pick) -> [Picking; 2] {
    [Edit::Changed(Some(pick)), Edit::Committed(Some(pick))]
}

/// A click checks its option; a click on the checked one edits nothing.
#[test]
fn a_click_checks_its_option_in_each_look() {
    for look in LOOKS {
        let mut cur = Some(Pick::A);
        let mut h = settled(look, &mut cur);
        assert_eq!(frame(&mut h, look, &mut cur), [], "{look:?}: untouched");
        for pick in [Pick::B, Pick::C] {
            h.click(option(pick as u32));
            assert_eq!(frame(&mut h, look, &mut cur), step(pick), "{look:?}");
            assert_eq!(cur, Some(pick), "{look:?}");
        }
        h.click(option(2));
        assert_eq!(
            frame(&mut h, look, &mut cur),
            [],
            "{look:?}: the checked option latches"
        );
    }
}

/// Two picks one frame holds come in order, and the option checked is the one the first left: a click
/// on B and then on A, from A, ends on A.
#[test]
fn picks_of_one_frame_follow_each_other() {
    let look = LOOKS[0];
    let mut cur = Some(Pick::A);
    let mut h = settled(look, &mut cur);
    h.focus(option(0));
    frame(&mut h, look, &mut cur);
    h.key(Key::ArrowRight);
    h.key(Key::ArrowLeft);
    let edits = frame(&mut h, look, &mut cur);
    assert_eq!(edits, [step(Pick::B), step(Pick::A)].concat());
    assert_eq!(h.window().focused(), Some(option(0)));
}

/// The group is one Tab stop: Tab from the stop before lands on the checked option, or the first
/// while none is checked, and the next Tab leaves the group, as APG's radio group has it.
#[test]
fn the_group_is_one_tab_stop_on_its_checked_option() {
    for look in LOOKS {
        for (cur, lands) in [(Some(Pick::B), option(1)), (None, option(0))] {
            let mut cur = cur;
            let mut h = settled(look, &mut cur);
            h.focus(WidgetId::from_hash("before"));
            let mut walk = Vec::new();
            for _ in 0..2 {
                h.key(Key::Tab);
                frame(&mut h, look, &mut cur);
                walk.push(h.window().focused());
            }
            assert_eq!(
                walk,
                [Some(lands), Some(WidgetId::from_hash("after"))],
                "{look:?} from {cur:?}"
            );
            assert_eq!(
                cur.is_none(),
                lands == option(0),
                "{look:?}: Tab checks nothing"
            );
        }
    }
}

/// An arrow moves focus and the pick together, Right and Down forward, Left and Up back, wrapping
/// at both ends, and Home and End to the first and the last; the frame it lands in reports the
/// pick. A modified arrow moves nothing.
#[test]
fn arrows_move_focus_and_the_pick_together() {
    for look in LOOKS {
        let mut cur = Some(Pick::B);
        let mut h = settled(look, &mut cur);
        h.focus(option(1));
        frame(&mut h, look, &mut cur);
        for (key, want) in [
            (Key::ArrowRight, 2),
            (Key::ArrowDown, 0),
            (Key::ArrowLeft, 2),
            (Key::ArrowUp, 1),
            (Key::ArrowUp, 0),
            (Key::ArrowLeft, 2),
            (Key::Home, 0),
            (Key::End, 2),
        ] {
            h.key(key);
            let label = format!("{look:?} {key:?} to {want}");
            assert_eq!(frame(&mut h, look, &mut cur), step(PICKS[want]), "{label}");
            assert_eq!(h.window().focused(), Some(option(want as u32)), "{label}");
        }

        h.hold_modifiers(Modifiers::SHIFT);
        h.key(Key::ArrowRight);
        frame(&mut h, look, &mut cur);
        assert_eq!(cur, Some(Pick::C), "{look:?}: Shift+Right picks nothing");
    }
}

/// Space checks the focused option, as on the first one Tab lands on while none is checked.
#[test]
fn space_checks_the_focused_option() {
    for look in LOOKS {
        let mut cur = None;
        let mut h = settled(look, &mut cur);
        h.focus(option(0));
        frame(&mut h, look, &mut cur);
        h.key(Key::Char(' '));
        assert_eq!(frame(&mut h, look, &mut cur), step(Pick::A), "{look:?}");
    }
}

/// A disabled group answers no arrow and no click.
#[test]
fn a_disabled_group_moves_nothing() {
    for look in LOOKS {
        let mut cur = Some(Pick::A);
        let mut h = settled(look, &mut cur);
        let mut frame = |h: &mut Harness<Picking>| {
            h.frame_moving(&mut cur, |ui, cur| record(ui, look, true, *cur))
        };
        frame(&mut h);
        h.focus(option(0));
        h.key(Key::ArrowRight);
        assert_eq!(frame(&mut h), [], "{look:?}: an arrow");
        h.click(h.center(option(2)));
        assert_eq!(frame(&mut h), [], "{look:?}: a click");
    }
}

/// How a test takes an option out of the keys' reach.
#[derive(Clone, Copy, Debug)]
enum Out {
    Disabled,
    InDisabledPanel,
    Hidden,
    InHiddenPanel,
}

/// The three picks, those of `off` out of reach by `out`, and a Tab stop after the group.
fn record_out(ui: &mut Ui<Picking>, out: Out, off: [bool; 3], cur: Option<Pick>) {
    let picked = RadioGroup::new(&cur).id(GROUP).show(ui, |ui, options| {
        for (pick, off) in PICKS.into_iter().zip(off) {
            let panel = Panel::vstack().id_salt(format!("{pick:?}"));
            let panel = match out {
                Out::InDisabledPanel => panel.disabled(off),
                Out::InHiddenPanel if off => panel.visibility(Visibility::Hidden),
                Out::Disabled | Out::Hidden | Out::InHiddenPanel => panel,
            };
            panel.show(ui, |ui| {
                let option = options.option(Some(pick)).label(format!("{pick:?}"));
                let option = match out {
                    Out::Disabled => option.disabled(off),
                    Out::Hidden if off => option.visibility(Visibility::Hidden),
                    Out::Hidden | Out::InDisabledPanel | Out::InHiddenPanel => option,
                };
                option.show(ui);
            });
        }
    });
    picked.on_event(ui, |edit| edit);
    Block::new()
        .id(WidgetId::from_hash("after"))
        .focusable(true)
        .show(ui);
}

/// An arrow passes an option by, both ways, that is disabled or hidden, itself or by the panel it
/// sits in, and while no reachable option is checked Tab enters at the first reachable one, as APG's
/// radio group skips a disabled radio.
#[test]
fn arrows_and_tab_pass_a_disabled_option_by() {
    for out in [
        Out::Disabled,
        Out::InDisabledPanel,
        Out::Hidden,
        Out::InHiddenPanel,
    ] {
        let frames = |h: &mut Harness<Picking>, off: [bool; 3], cur: &mut Option<Pick>| {
            for _ in 0..2 {
                h.frame_moving(cur, |ui, cur| record_out(ui, out, off, *cur));
            }
        };
        let only_b = [false, true, false];
        let mut cur = Some(Pick::A);
        let mut h = harness_kit::acting(UVec2::new(400, 200));
        frames(&mut h, only_b, &mut cur);
        h.focus(option(0));
        frames(&mut h, only_b, &mut cur);
        for (key, want) in [
            (Key::ArrowRight, Pick::C),
            (Key::ArrowLeft, Pick::A),
            (Key::End, Pick::C),
            (Key::Home, Pick::A),
        ] {
            h.key(key);
            frames(&mut h, only_b, &mut cur);
            assert_eq!(cur, Some(want), "{out:?}: {key:?} passes B by");
        }

        // Home and End pass an end option by, too.
        for (off, key, from, want) in [
            ([true, false, false], Key::Home, Pick::C, Pick::B),
            ([false, false, true], Key::End, Pick::A, Pick::B),
        ] {
            let mut cur = Some(from);
            frames(&mut h, off, &mut cur);
            h.focus(option(from as u32));
            h.key(key);
            frames(&mut h, off, &mut cur);
            assert_eq!(cur, Some(want), "{out:?}: {key:?} with {off:?} out");
            assert_eq!(
                h.window().focused(),
                Some(option(want as u32)),
                "{out:?}: {key:?}"
            );
        }

        // With A and B out, C is the first option in reach, whether nothing is checked or A is,
        // which is no stop then.
        let a_and_b = [true, true, false];
        h.hold_modifiers(Modifiers::SHIFT);
        for checked in [None, Some(Pick::A)] {
            let mut cur = checked;
            frames(&mut h, a_and_b, &mut cur);
            h.focus(WidgetId::from_hash("after"));
            h.key(Key::Tab);
            frames(&mut h, a_and_b, &mut cur);
            assert_eq!(
                h.window().focused(),
                Some(option(2)),
                "{out:?}, checked {checked:?}: Shift+Tab enters at C"
            );
            assert_eq!(cur, checked, "{out:?}: entering checks nothing");
        }
    }
}

/// A group whose value the app clears has its Tab stop at once: the frame that clears it takes the
/// pass that moves the stop, and no frame after it does.
#[test]
fn a_cleared_group_keeps_a_tab_stop() {
    for look in LOOKS {
        let mut cur = Some(Pick::B);
        let mut h = harness_kit::acting(UVec2::new(400, 200));
        h.prime(3, |ui| record(ui, look, false, cur));
        let passes = |h: &mut Harness<Picking>, cur: Option<Pick>| {
            let mut passes = 0;
            h.frame(|ui| {
                passes += 1;
                record(ui, look, false, cur);
            });
            passes
        };
        assert_eq!(passes(&mut h, cur), 1, "{look:?}: a steady frame");
        cur = None;
        assert_eq!(passes(&mut h, cur), 2, "{look:?}: the clearing one");
        assert_eq!(passes(&mut h, cur), 1, "{look:?}: steady again");
        h.key(Key::Tab);
        passes(&mut h, cur);
        h.key(Key::Tab);
        passes(&mut h, cur);
        assert_eq!(h.window().focused(), Some(option(0)), "{look:?}");
    }
}

/// An option of the caller's id is reached by it: an arrow goes from an option of the group's id to
/// it, picks it, and on to the next one of the group's.
#[test]
fn an_option_of_the_callers_id_is_walked_as_any() {
    let own = WidgetId::from_hash("own");
    let mut h = harness_kit::acting(UVec2::new(400, 200));
    let mut cur = Some(Pick::A);
    let mut walk = |h: &mut Harness<Picking>| {
        h.frame_moving(&mut cur, |ui, cur| {
            RadioGroup::new(cur)
                .id(GROUP)
                .show(ui, |ui, options| {
                    options.option(Some(Pick::A)).show(ui);
                    options.option(Some(Pick::B)).id(own).show(ui);
                    options.option(Some(Pick::C)).show(ui);
                })
                .on_event(ui, |edit| edit);
        })
    };
    walk(&mut h);
    h.focus(option(0));
    for (pick, id) in [(Pick::B, own), (Pick::C, option(2)), (Pick::A, option(0))] {
        h.key(Key::ArrowDown);
        assert_eq!(walk(&mut h), step(pick));
        assert_eq!(h.window().focused(), Some(id), "{pick:?}");
    }
}

/// Each look reads the slot its variant carries, and the theme's while that is `None`: the pip's
/// gap between box and label, the segment track's inset before the first segment. The theme and
/// each override hold distinct values, so no look reads the wrong slot.
#[test]
fn each_look_reads_its_own_slot_over_the_themes() {
    let mut theme = harness_kit::theme();
    theme.widgets.radio.toggle.gap = 5.0;
    theme.widgets.segmented.track_padding = Spacing::all(3.0);
    let mut pip = theme.widgets.radio.clone();
    pip.toggle.gap = 17.0;
    let mut segment = theme.widgets.segmented.clone();
    segment.track_padding = Spacing::all(11.0);
    let mut h = harness_kit::themed(UVec2::new(400, 200), theme);

    let measure = |h: &mut Harness<Picking>, look: RadioLook<'_>| {
        frame(h, look, &mut Some(Pick::A));
        match look {
            RadioLook::Pip(_) => {
                let label = h.rect(option(0).with("label")).expect("label arranged");
                let pip = h.rect(option(0).with("box")).expect("box arranged");
                label.min.x - pip.max().x
            }
            RadioLook::Segment(_) => {
                let first = h.rect(option(0)).expect("segment arranged");
                first.min.x - h.rect(GROUP).expect("group arranged").min.x
            }
        }
    };
    assert_eq!(measure(&mut h, RadioLook::Pip(None)), 5.0);
    assert_eq!(measure(&mut h, RadioLook::Pip(Some(&pip))), 17.0);
    assert_eq!(measure(&mut h, RadioLook::Segment(None)), 3.0);
    assert_eq!(measure(&mut h, RadioLook::Segment(Some(&segment))), 11.0);
}

/// A segment track of the three picks along `axis` in `slot`, its labels of three lengths, a Hug
/// group so the shares are the layout's to make equal.
fn track(ui: &mut Ui<Picking>, slot: &SegmentedTheme, axis: Axis, cur: Option<Pick>) {
    RadioGroup::new(&cur)
        .id(GROUP)
        .axis(axis)
        .look(RadioLook::Segment(Some(slot)))
        .show(ui, |ui, options| {
            for (pick, label) in PICKS.into_iter().zip(["A", "A much longer label", "C"]) {
                options.option(Some(pick)).label(label).show(ui);
            }
        })
        .on_event(ui, |edit| edit);
}

fn pill() -> WidgetId {
    GROUP.with("pill")
}

/// The segments take equal shares of the track whatever their labels, along either axis, and the
/// pill lies exactly on the checked one.
#[test]
fn the_pill_lies_on_the_checked_segment_of_equal_shares() {
    for axis in [Axis::X, Axis::Y] {
        let mut h = harness_kit::acting(UVec2::new(600, 300));
        let slot = harness_kit::theme().widgets.segmented;
        let mut cur = Some(Pick::B);
        for _ in 0..2 {
            h.frame_moving(&mut cur, |ui, cur| track(ui, &slot, axis, *cur));
        }
        let rects = [0, 1, 2].map(|idx| h.rect(option(idx)).expect("segment arranged"));
        let extent = |r: Rect| match axis {
            Axis::X => r.size.w,
            Axis::Y => r.size.h,
        };
        assert_eq!(extent(rects[0]), extent(rects[1]), "{axis:?}");
        assert_eq!(extent(rects[1]), extent(rects[2]), "{axis:?}");
        assert_eq!(h.rect(pill()), Some(rects[1]), "{axis:?}");
    }
}

/// A segment with no glyph is one node, its label a shape centered on it along both axes and cut to
/// what its padding leaves, a third of the track less 30 px: as a `Text` cut to that width draws it,
/// which is whole in the wide track alone.
#[test]
fn a_segment_with_no_glyph_draws_its_label_on_its_own_node() {
    const LONG: &str = "Ten or so";
    let bare = WidgetId::from_hash("bare");
    let widths = [270.0, 810.0].map(|width| {
        let third = width / 3.0;
        let mut h = Harness::new(UVec2::new(900, 200));
        let mut slot = harness_kit::theme().widgets.segmented;
        slot.track_padding = Spacing::ZERO;
        slot.segment.defaults.padding = Spacing::xy(15.0, 5.0);
        h.frame(|ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                RadioGroup::new(&Pick::B)
                    .id(GROUP)
                    .look(RadioLook::Segment(Some(&slot)))
                    .axis(Axis::X)
                    .size((width, 50.0))
                    .show(ui, |ui, options| {
                        for (pick, label) in PICKS.into_iter().zip(["A", LONG, ""]) {
                            options.option(pick).label(label).show(ui);
                        }
                    });
                Text::new(LONG)
                    .id(bare)
                    .text_wrap(TextWrap::Truncate)
                    .width(third - 30.0)
                    .show(ui);
            });
        });
        for idx in 0..3 {
            let label = h.layout_rect(option(idx).with("label"));
            assert_eq!(label, None, "{width}: {idx}");
        }
        let texts: Vec<Rect> = [GROUP, bare]
            .into_iter()
            .flat_map(|id| h.drawn(id))
            .filter(|drawn| matches!(drawn.paint, DrawnPaint::Text { .. }))
            .map(|drawn| drawn.rect)
            .collect();
        // The empty label draws nothing.
        let [short, long, bare] = texts[..] else {
            panic!("{width}: {texts:?}");
        };
        assert_eq!(short.center(), Vec2::new(0.5 * third, 25.0), "{width}");
        assert_eq!(long.center(), Vec2::new(1.5 * third, 25.0), "{width}");
        assert_eq!(long.size, bare.size, "{width}");
        long.size.w
    });
    assert_ne!(widths[0], widths[1], "cut in the narrow track");
}

/// A pick slides the pill along the track under the slot's spec, here 100 ms linear: half way
/// after 50 ms, on the new segment after 100.
#[test]
fn a_pick_slides_the_pill_to_the_new_segment() {
    let mut h = harness_kit::acting(UVec2::new(600, 200));
    let mut slot = harness_kit::theme().widgets.segmented;
    slot.slide = AnimationSpec::duration(Duration::from_millis(100), Easing::Linear);
    let mut cur = Some(Pick::A);
    for _ in 0..2 {
        h.frame_moving(&mut cur, |ui, cur| track(ui, &slot, Axis::X, *cur));
    }
    let [a, c] = [0, 2].map(|idx| h.rect(option(idx)).expect("segment arranged"));
    assert_eq!(h.rect(pill()), Some(a), "premise: the pill rests on A");

    h.click(c.center());
    h.frame_moving(&mut cur, |ui, cur| track(ui, &slot, Axis::X, *cur));
    assert_eq!(cur, Some(Pick::C));
    assert_eq!(
        h.rect(pill()).map(|r| r.min.x),
        Some(a.min.x),
        "it starts from A"
    );
    h.advance(Duration::from_millis(50));
    h.frame_moving(&mut cur, |ui, cur| track(ui, &slot, Axis::X, *cur));
    let half = h.rect(pill()).expect("pill arranged").min.x;
    // Two shares of travel at half way: one share past A, where B starts.
    let b = h.rect(option(1)).expect("segment arranged");
    assert!((half - b.min.x).abs() < 1e-3, "{half} against {}", b.min.x);
    h.advance(Duration::from_millis(60));
    h.frame_moving(&mut cur, |ui, cur| track(ui, &slot, Axis::X, *cur));
    assert_eq!(h.rect(pill()), Some(c), "it lands on C");
}

/// A group that appears with a checked option draws its pill on that first frame, and none while
/// nothing is checked.
#[test]
fn a_track_draws_its_pill_on_its_first_frame() {
    let mut h = harness_kit::acting(UVec2::new(600, 200));
    let slot = harness_kit::theme().widgets.segmented;
    h.frame(|ui| {
        Block::new().id(WidgetId::from_hash("before")).show(ui);
    });
    let mut cur = Some(Pick::C);
    h.frame_moving(&mut cur, |ui, cur| track(ui, &slot, Axis::X, *cur));
    assert_eq!(h.rect(pill()), h.rect(option(2)));
    let mut none = None;
    h.frame_moving(&mut none, |ui, cur| track(ui, &slot, Axis::X, *cur));
    h.frame_moving(&mut none, |ui, cur| track(ui, &slot, Axis::X, *cur));
    assert_eq!(h.rect(pill()), None, "no option is checked");
}

/// An option added under a checked one moves the pill onto the new shares in the frame the count
/// changes.
#[test]
fn a_track_that_gains_an_option_moves_its_pill_that_frame() {
    let mut h = harness_kit::mono(UVec2::new(600, 200));
    let slot = harness_kit::theme().widgets.segmented;
    let record = |h: &mut Harness, count: usize| {
        h.frame(|ui| {
            RadioGroup::new(&Some(Pick::B))
                .id(GROUP)
                .axis(Axis::X)
                .look(RadioLook::Segment(Some(&slot)))
                .width(300.0)
                .show(ui, |ui, options| {
                    for pick in PICKS.into_iter().take(count) {
                        options
                            .option(Some(pick))
                            .label(format!("{pick:?}"))
                            .show(ui);
                    }
                });
        });
    };
    for _ in 0..2 {
        record(&mut h, 2);
    }
    let two = h.rect(option(1)).expect("segment arranged");
    assert_eq!(h.rect(pill()), Some(two), "premise: on B of two");
    record(&mut h, 3);
    let three = h.rect(option(1)).expect("segment arranged");
    assert_ne!(three, two, "a third option narrows the shares");
    assert_eq!(h.rect(pill()), Some(three), "and the pill follows them");
}

/// A label lights by the share of its segment the pill covers: a pill a quarter past B covers
/// three quarters of B and a quarter of C, nothing of A; one past the ends clamps; with no pill
/// the checked segment is whole.
#[test]
fn a_label_lights_by_the_share_the_pill_covers() {
    let lit = |at: f32| [0, 1, 2].map(|idx| coverage(Some(at), idx, false));
    assert_eq!(lit(1.25), [0.0, 0.75, 0.25]);
    assert_eq!(lit(0.5), [0.5, 0.5, 0.0]);
    assert_eq!(lit(2.0), [0.0, 0.0, 1.0]);
    assert_eq!(lit(-0.25), [0.75, 0.0, 0.0]);
    assert_eq!(coverage(None, 1, true), 1.0);
    assert_eq!(coverage(None, 1, false), 0.0);
}

/// While motion is reduced a pick moves the pill at once and fades it in there under the slide's
/// spec, here 100 ms linear: clear on the frame of the pick, half after 50 ms, whole after 100;
/// unreduced it stays whole as it slides.
#[test]
fn reduced_motion_fades_the_pill_in_at_the_new_segment() {
    for reduced in [true, false] {
        let mut h = harness_kit::mono(UVec2::new(600, 200));
        h.set_system_reductions(Reductions {
            motion: if reduced {
                Reduction::Reduced
            } else {
                Reduction::Unreduced
            },
            ..Reductions::NONE
        });
        let mut slot = harness_kit::theme().widgets.segmented;
        slot.slide = AnimationSpec::duration(Duration::from_millis(100), Easing::Linear);
        let mut memory = PillMemory::default();
        let shown = |h: &mut Harness, target: u32, memory: &mut PillMemory| {
            h.record_value(|ui| {
                let pill = SegmentTrack {
                    id: GROUP,
                    slot: &slot,
                    axis: Axis::X,
                }
                .pill(ui, memory, target, 3);
                let Brush::Solid(fill) = pill.chrome.paint.fill else {
                    panic!("the stock pill is solid");
                };
                (pill.at, fill.a)
            })
        };
        for _ in 0..2 {
            shown(&mut h, 0, &mut memory);
        }
        let accent = slot.pill.paint.fill.clone();
        let Brush::Solid(accent) = accent else {
            panic!("the stock pill is solid");
        };
        let picked = shown(&mut h, 2, &mut memory);
        h.advance(Duration::from_millis(50));
        let half = shown(&mut h, 2, &mut memory);
        h.advance(Duration::from_millis(60));
        let done = shown(&mut h, 2, &mut memory);
        if reduced {
            assert_eq!(picked, (2.0, 0.0));
            assert_eq!(half.0, 2.0);
            assert!((half.1 - 0.5 * accent.a).abs() < 1e-4, "{half:?}");
        } else {
            assert_eq!(picked, (0.0, accent.a));
            assert!((half.0 - 1.0).abs() < 1e-4, "{half:?}");
        }
        assert_eq!(done, (2.0, accent.a), "reduced {reduced}");
    }
}

/// An option's icon sits before its label, a text line square and a gap apart: the slot's gap in
/// a segment, the radio slot's in a pip row, after the box.
#[test]
fn an_option_shows_its_icon_before_its_label() {
    for look in LOOKS {
        let mut h = harness_kit::mono(UVec2::new(600, 200));
        let icons = h
            .assets()
            .load_icons(IconTable::from_svgs([("mark", ONE_COLOR)]).expect("the svg parses"));
        let mark = icons.by_name("mark").expect("registered");
        for _ in 0..2 {
            h.frame(|ui| {
                RadioGroup::new(&Some(Pick::A))
                    .id(GROUP)
                    .axis(Axis::X)
                    .look(look)
                    .show(ui, |ui, options| {
                        options
                            .option(Some(Pick::A))
                            .icon(mark)
                            .label("Auto")
                            .show(ui);
                    });
            });
        }
        let icon = h.rect(option(0).with("icon")).expect("icon arranged");
        let label = h.rect(option(0).with("label")).expect("label arranged");
        let line = h.window().theme().text.line_height();
        let theme = harness_kit::theme().widgets;
        let gap = match look {
            RadioLook::Pip(_) => theme.radio.toggle.gap,
            RadioLook::Segment(_) => theme.segmented.gap,
        };
        assert_eq!((icon.size.w, icon.size.h), (line, line), "{look:?}");
        assert_eq!(label.min.x - icon.max().x, gap, "{look:?}");
        if let RadioLook::Pip(_) = look {
            let pip = h.rect(option(0).with("box")).expect("box arranged");
            assert_eq!(icon.min.x - pip.max().x, gap, "after the box");
        }
    }
}

/// `show_with` paints an app's own glyph where an icon would sit, handed the label's resolved
/// style: a checked segment's glyph gets the ink the pill lights, `on_accent`, and an unchecked
/// pip's the resting ink, each a line tall.
#[test]
fn show_with_paints_a_glyph_in_the_labels_ink() {
    for (look, checked) in [
        (RadioLook::Segment(None), true),
        (RadioLook::Pip(None), false),
    ] {
        let mut h = harness_kit::mono(UVec2::new(600, 200));
        let cur = if checked {
            Some(Pick::A)
        } else {
            Some(Pick::B)
        };
        let mut handed = None;
        for _ in 0..2 {
            h.frame(|ui| {
                RadioGroup::new(&cur)
                    .id(GROUP)
                    .axis(Axis::X)
                    .look(look)
                    .show(ui, |ui, options| {
                        options
                            .option(Some(Pick::A))
                            .label("Auto")
                            .show_with(ui, |_, text| handed = Some(*text));
                        options.option(Some(Pick::B)).label("B").show(ui);
                    });
            });
        }
        let text = handed.expect("the glyph painted");
        let glyph = h.rect(option(0).with("icon")).expect("glyph arranged");
        assert_eq!(
            (glyph.size.w, glyph.size.h),
            (text.line_height(), text.line_height())
        );
        let theme = harness_kit::theme().widgets;
        let ink = match look {
            RadioLook::Segment(_) => theme.segmented.segment.selected.normal.text.color,
            RadioLook::Pip(_) => theme.radio.toggle.unchecked.normal.text.color,
        };
        let ambient = h.window().theme().text.color;
        assert_eq!(Some(text.color), ink.or(Some(ambient)), "{look:?}");
    }
}

/// An option paints one glyph, so an icon beside `show_with` is refused.
#[test]
fn an_option_refuses_an_icon_and_a_painted_glyph() {
    let mut h = harness_kit::mono(UVec2::new(200, 100));
    let icons = h
        .assets()
        .load_icons(IconTable::from_svgs([("mark", ONE_COLOR)]).expect("the svg parses"));
    let mark = icons.by_name("mark").expect("registered");
    panics::assert_with("a radio option paints one glyph", || {
        h.frame(|ui| {
            RadioGroup::new(&Some(Pick::A))
                .id(GROUP)
                .show(ui, |ui, options| {
                    options
                        .option(Some(Pick::A))
                        .icon(mark)
                        .show_with(ui, |_, _| {});
                });
        });
    });
}

/// The options stand the group's `gap` apart along its axis, none unless set; segments share one
/// track, which has none.
#[test]
fn a_group_spaces_its_options() {
    for (look, axis, gap, want) in [
        (RadioLook::Pip(None), Axis::X, 0.0, 0.0),
        (RadioLook::Pip(None), Axis::X, 7.0, 7.0),
        (RadioLook::Pip(None), Axis::Y, 7.0, 7.0),
        (RadioLook::Segment(None), Axis::X, 7.0, 0.0),
    ] {
        let mut h = harness_kit::mono(UVec2::new(400, 200));
        // Two, as a segment track takes the count of its options from the frame before.
        for _ in 0..2 {
            h.frame(|ui| {
                let options = RadioGroup::new(&0).id(GROUP).look(look);
                options.axis(axis).gap(gap).show(ui, |ui, options| {
                    for value in 0..2 {
                        options.option(value).label("ab").show(ui);
                    }
                });
            });
        }
        let [a, b] = [0, 1].map(|idx| h.rect(option_id(GROUP, idx)).expect("an option"));
        let apart = b.min - a.max();
        let apart = match axis {
            Axis::X => apart.x,
            Axis::Y => apart.y,
        };
        assert_eq!(apart, want, "{look:?} along {axis:?}, {gap} apart");
    }
}

/// Options of two widths, one below the other, start together unless the group aligns them.
#[test]
fn a_group_aligns_its_options() {
    for (align, right) in [(HAlign::Auto, false), (HAlign::Right, true)] {
        let mut h = harness_kit::mono(UVec2::new(400, 200));
        h.frame(|ui| {
            let options = RadioGroup::new(&0).id(GROUP).child_align(align);
            options.show(ui, |ui, options| {
                for (value, label) in ["wider", "ab"].into_iter().enumerate() {
                    options.option(value).label(label).show(ui);
                }
            });
        });
        let [wide, narrow] = [0, 1].map(|idx| h.rect(option_id(GROUP, idx)).expect("an option"));
        assert!(narrow.size.w < wide.size.w);
        assert_eq!(narrow.min.x == wide.min.x, !right, "{align:?}");
        assert_eq!(narrow.max().x == wide.max().x, right, "{align:?}");
    }
}
