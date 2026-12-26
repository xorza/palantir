//! A change of the shown theme, blended frame by frame under `Theme::transition`.

use std::rc::Rc;
use std::time::Duration;

use glam::UVec2;

use crate::animation::animation_spec::AnimationSpec;
use crate::animation::easing::Easing;
use crate::host::harness::Harness;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::preference::Preference;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme::{self, Dark, Light};
use crate::ui::Ui;
use crate::ui::ui_preferences::UiPreferences;
use crate::widget_core::configure::Configure;
use crate::widgets::button::Button;

const SURFACE: UVec2 = UVec2::new(200, 100);

/// 125 ms, linear: a frame of 1/32 s is a quarter of it, each in exact binary fractions.
const SPEC: AnimationSpec = AnimationSpec::duration(Duration::from_millis(125), Easing::Linear);

const QUARTER: Duration = Duration::from_micros(31_250);

fn record(ui: &mut Ui) {
    Button::new().id_salt("apply").label("Apply").show(ui);
}

fn under(scheme: ColorScheme, transition: AnimationSpec) -> Rc<Theme> {
    Rc::new(Theme {
        transition,
        ..Theme::stock(scheme)
    })
}

/// A harness that ran no frame, its themes under [`SPEC`].
fn fresh() -> Harness {
    let mut h = Harness::mono(SURFACE);
    h.ui_mut()
        .set_scheme_theme(Dark, under(Dark, SPEC))
        .unwrap();
    h.ui_mut()
        .set_scheme_theme(Light, under(Light, SPEC))
        .unwrap();
    h
}

/// A [`fresh`] harness past its second frame, with the dark theme it shows.
fn running() -> (Harness, Rc<Theme>) {
    let mut h = fresh();
    h.prime(2, record);
    let dark = Rc::clone(h.ui().theme());
    (h, dark)
}

fn shows(h: &Harness, theme: &Rc<Theme>) -> bool {
    Rc::ptr_eq(h.ui().theme(), theme)
}

/// A stock theme runs [`AnimationSpec::THEME`], 300 ms `OutCubic`.
#[test]
fn the_default_is_300_ms_out_cubic() {
    assert_eq!(Theme::stock(Dark).transition, AnimationSpec::THEME);
    assert_eq!(Theme::stock(Light).transition, AnimationSpec::THEME);
    assert_eq!(
        AnimationSpec::THEME,
        AnimationSpec::duration(Duration::from_millis(300), Easing::OutCubic)
    );
}

/// The change keeps what the window shows until a frame moves it; each frame shows the lerp at
/// its phase, here ¼ a frame, and the fourth lands on the new theme and asks for no more.
#[test]
fn each_frame_shows_the_lerp_at_its_phase() {
    let (mut h, dark) = running();
    let light = under(Light, SPEC);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    assert_eq!(
        **h.ui().theme(),
        *dark,
        "the change's own frame keeps its theme"
    );

    let mut blend = None;
    for quarters in 1..4 {
        h.advance(QUARTER);
        let report = h.frame(record);
        blend.get_or_insert_with(|| Rc::as_ptr(h.ui().theme()));
        let t = quarters as f32 / 4.0;
        assert_eq!(
            **h.ui().theme(),
            Theme::lerp(&Theme::clone(&dark), &Theme::clone(&light), t),
            "{t}"
        );
        assert!(report.repaint_requested, "{t}: a blend owes the next frame");
    }
    h.advance(QUARTER);
    h.frame(record);
    assert!(shows(&h, &light));
    let report = h.frame(record);
    assert!(
        !report.repaint_requested,
        "a landed transition asks for nothing"
    );

    // The next run blends into the first run's buffer, so a window allocates for its first alone.
    h.ui_mut().set_scheme_theme(Dark, Rc::clone(&dark)).unwrap();
    h.advance(QUARTER).frame(record);
    assert_eq!(Some(Rc::as_ptr(h.ui().theme())), blend);
}

/// Turned back at ¼, a duration runs only the way it came, ¼ of its length: half that later it
/// shows ⅛, and then it lands on the theme it left.
#[test]
fn a_change_back_mid_way_runs_only_the_way_it_came() {
    let (mut h, dark) = running();
    let light = under(Light, SPEC);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.advance(QUARTER).frame(record);
    h.ui_mut().set_scheme_theme(Dark, Rc::clone(&dark)).unwrap();
    h.advance(QUARTER / 2).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&Theme::clone(&dark), &Theme::clone(&light), 0.125)
    );
    h.advance(QUARTER / 2).frame(record);
    assert!(shows(&h, &dark));
}

/// A run keeps its spec, and a turn takes the spec of the theme it heads for. Two quarters into
/// the 125 ms run to light it shows ½. The change back takes dark's 250 ms: the turn runs the ½ it
/// covered, 125 ms, so a quarter frame, 31.25 ms, later it shows `0.5 · (1 − 0.25) = 0.375`, where
/// 125 ms would show ¼.
#[test]
fn a_turn_takes_the_spec_of_the_theme_it_heads_for() {
    let mut h = Harness::mono(SURFACE);
    let dark = under(
        Dark,
        AnimationSpec::duration(Duration::from_millis(250), Easing::Linear),
    );
    h.ui_mut().set_scheme_theme(Dark, Rc::clone(&dark)).unwrap();
    h.prime(2, record);
    let light = under(Light, SPEC);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.advance(QUARTER).frame(record);
    h.advance(QUARTER).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&Theme::clone(&dark), &Theme::clone(&light), 0.5)
    );
    h.ui_mut().set_scheme_theme(Dark, Rc::clone(&dark)).unwrap();
    h.advance(QUARTER).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&Theme::clone(&dark), &Theme::clone(&light), 0.375)
    );
}

/// A theme set every frame trails its edit by a steady lag, in frames `(1 − e) / e` for the share
/// `e` a frame closes. At 60 Hz under 300 ms `OutCubic` a frame is 1/18 of the spec, so
/// `e = 1 − (17/18)³ = 919/5832`, and the lag is `4913/919 = 5.346` frames, 89 ms. The tolerance is
/// the sum's rounding in `f32` over the 240 frames that reach the steady lag.
#[test]
fn a_theme_set_every_frame_trails_by_a_steady_lag() {
    const STEP: f32 = 0.01;
    let mut h = Harness::mono(SURFACE);
    h.prime(2, record);
    let mut lag_frames = 0.0;
    for n in 1..=240u16 {
        let target = 1.0 + f32::from(n) * STEP;
        let mut theme = Theme::stock(Dark);
        theme.focus_ring.width = target;
        h.ui_mut().set_scheme_theme(Dark, theme).unwrap();
        h.advance(Duration::from_nanos(16_666_667)).frame(record);
        lag_frames = (target - h.ui().theme().focus_ring.width) / STEP;
    }
    assert!((lag_frames - 4913.0 / 919.0).abs() < 0.01, "{lag_frames}");
}

/// A turn of the scheme runs under the theme it turns to: a still light theme lands on the frame
/// that adopts it, and the turn back to a dark theme under [`SPEC`] blends.
#[test]
fn a_scheme_change_takes_the_spec_of_the_theme_it_turns_to() {
    let (mut h, dark) = running();
    let light = under(Light, AnimationSpec::SNAP);
    h.ui_mut()
        .set_scheme_theme(Light, Rc::clone(&light))
        .unwrap();
    h.set_system_color_scheme(Some(Light));
    h.advance(QUARTER).frame(record);
    assert!(shows(&h, &light));

    h.set_system_color_scheme(Some(Dark));
    h.advance(QUARTER).frame(record);
    assert!(shows(&h, &light), "no step yet");
    h.advance(QUARTER).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&Theme::clone(&light), &Theme::clone(&dark), 0.25)
    );
}

/// A theme that differs in its transition alone is a change: one under a moving spec runs, and one
/// under [`AnimationSpec::SNAP`] lands. An equal theme in a new handle changes nothing.
#[test]
fn a_change_of_the_transition_alone_is_a_change() {
    let (mut h, dark) = running();
    h.ui_mut()
        .set_scheme_theme(Dark, Theme::clone(&dark))
        .unwrap();
    assert!(!h.ui().window_theme.is_moving(), "an equal theme");

    let slower = under(
        Dark,
        AnimationSpec::duration(Duration::from_millis(250), Easing::Linear),
    );
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&slower))
        .unwrap();
    assert!(h.ui().window_theme.is_moving(), "a moving spec");

    let still = under(Dark, AnimationSpec::SNAP);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&still))
        .unwrap();
    assert!(!h.ui().window_theme.is_moving(), "no transition");
    assert!(shows(&h, &still));
}

/// A third theme mid-way starts from the blend shown: a quarter on, the lerp from that blend.
#[test]
fn a_third_theme_mid_way_starts_from_the_blend_shown() {
    let (mut h, dark) = running();
    let light = under(Light, SPEC);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.advance(QUARTER).frame(record);
    let blend = Theme::clone(h.ui().theme());
    let mut third = Theme::clone(&dark);
    third.focus_ring.width = 9.0;
    let third = Rc::new(third);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&third))
        .unwrap();
    assert_eq!(**h.ui().theme(), blend, "the change keeps the blend");
    h.advance(QUARTER).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&blend, &Theme::clone(&third), 0.25)
    );
    assert_ne!(**h.ui().theme(), *dark);
}

/// An app may hold the theme a run shows (`ui.theme().clone()`): a step, a third theme and the
/// run's end each write a buffer of the run's own, so every held handle keeps the theme it was
/// taken as, and none becomes a later run's buffer.
#[test]
fn a_held_blend_keeps_its_theme_through_the_run() {
    let (mut h, dark) = running();
    let dark_at_rest = Theme::clone(&dark);
    let light = under(Light, SPEC);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.advance(QUARTER).frame(record);
    let quarter = Rc::clone(h.ui().theme());
    let quarter_at = Theme::clone(&quarter);

    // A step writes past the held blend.
    h.advance(QUARTER).frame(record);
    assert!(!shows(&h, &quarter), "a step writes a buffer of its own");
    assert_eq!(*quarter, quarter_at, "the held blend keeps its theme");
    let half = Rc::clone(h.ui().theme());
    let half_at = Theme::clone(&half);
    assert_eq!(
        half_at,
        Theme::lerp(&dark_at_rest, &Theme::clone(&light), 0.5)
    );

    // A third theme starts from the held blend without writing it, or the start it left.
    let mut third = Theme::clone(&dark);
    third.focus_ring.width = 9.0;
    let third = Rc::new(third);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&third))
        .unwrap();
    assert_eq!(**h.ui().theme(), half_at, "the change keeps the blend");
    assert!(
        !shows(&h, &half),
        "shown from a copy, as the app holds the blend"
    );
    h.advance(QUARTER).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&half_at, &Theme::clone(&third), 0.25)
    );

    // The run's end shows the third theme and keeps no held handle for a later run.
    h.advance(QUARTER * 4).frame(record);
    assert!(shows(&h, &third));
    h.ui_mut().set_scheme_theme(Dark, Rc::clone(&dark)).unwrap();
    h.advance(QUARTER).frame(record);
    for held in [&quarter, &half, &dark] {
        assert!(!shows(&h, held), "a held theme is no run's buffer");
    }
    assert_eq!(*quarter, quarter_at);
    assert_eq!(*half, half_at);
    assert_eq!(*dark, dark_at_rest);
}

/// A scheme change starts at the theme shown: the frame that adopts the scheme shows the old
/// theme, and the next a quarter of the way.
#[test]
fn a_scheme_change_blends_from_the_next_frame() {
    let (mut h, dark) = running();
    h.set_system_color_scheme(Some(Light));
    h.advance(QUARTER).frame(record);
    assert_eq!(h.ui().color_scheme(), Light);
    assert!(shows(&h, &dark), "no step yet");
    h.advance(QUARTER).frame(record);
    let light = Rc::clone(h.ui().scheme_theme(Light));
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&Theme::clone(&dark), &Theme::clone(&light), 0.25)
    );

    // Two schemes that hold one theme change nothing: no run, so no frame is owed, and the theme
    // epoch stays, so nothing records again, whether the change would run or snap.
    for reduced in [false, true] {
        let (mut h, dark) = running();
        h.set_system_reductions(Reductions {
            motion: Reduction::of(reduced),
            ..Reductions::NONE
        });
        h.ui_mut()
            .set_scheme_theme(Light, Rc::clone(&dark))
            .unwrap();
        let epoch = h.ui().window_theme.epoch();
        h.set_system_color_scheme(Some(Light));
        let report = h.advance(QUARTER).frame(record);
        assert_eq!(h.ui().color_scheme(), Light);
        assert!(shows(&h, &dark));
        assert_eq!(h.ui().window_theme.epoch(), epoch, "reduced {reduced}");
        assert!(!report.repaint_requested, "reduced {reduced}: nothing runs");
    }
}

/// A scheme picked in the window's first frame, or answered by the system right after it, lands on
/// the second, which adopts it and asks for nothing. One picked in the second frame blends: the
/// third shows the dark theme it leaves, and the fourth a quarter of the way.
#[test]
fn a_scheme_picked_in_the_first_frame_lands() {
    let pick = |ui: &mut Ui| {
        ui.set_preferences(UiPreferences {
            scheme: Preference::Fixed(Light),
            ..ui.preferences()
        });
    };
    for by_system in [false, true] {
        let mut h = fresh();
        h.frame(|ui| {
            if !by_system {
                pick(ui);
            }
            record(ui);
        });
        if by_system {
            h.set_system_color_scheme(Some(Light));
        }
        let report = h.advance(QUARTER).frame(record);
        let light = Rc::clone(h.ui().scheme_theme(Light));
        assert!(shows(&h, &light), "by the system {by_system}");
        assert!(!report.repaint_requested, "by the system {by_system}");
    }

    let mut h = fresh();
    h.frame(record);
    h.advance(QUARTER).frame(|ui| {
        pick(ui);
        record(ui);
    });
    let [dark, light] = [Dark, Light].map(|scheme| Rc::clone(h.ui().scheme_theme(scheme)));
    let report = h.advance(QUARTER).frame(record);
    assert!(shows(&h, &dark), "no step yet");
    assert!(report.repaint_requested);
    h.advance(QUARTER).frame(record);
    assert_eq!(
        **h.ui().theme(),
        Theme::lerp(&Theme::clone(&dark), &Theme::clone(&light), 0.25)
    );
}

/// A change snaps before the window's second frame, to a theme under no transition, with motion
/// reduced since the last frame, and on a frame after a hidden span. A change to a theme under no
/// transition ends a running one at once, and reducing motion ends it where it heads on the next
/// frame.
#[test]
fn a_change_snaps_where_nothing_should_move() {
    let light = under(Light, SPEC);

    let mut fresh = Harness::mono(SURFACE);
    fresh
        .ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    assert!(shows(&fresh, &light), "before the first frame");

    let still = under(Light, AnimationSpec::SNAP);
    let (mut h, _) = running();
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&still))
        .unwrap();
    assert!(shows(&h, &still), "no transition");

    let (mut h, _) = running();
    h.set_system_reductions(Reductions {
        motion: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.frame(record);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    assert!(shows(&h, &light), "motion reduced");

    let (mut h, _) = running();
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.advance(QUARTER).frame(record);
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&still))
        .unwrap();
    assert!(shows(&h, &still), "no transition ends a running one");

    let (mut h, _) = running();
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.advance(QUARTER).frame(record);
    h.set_system_reductions(Reductions {
        motion: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.advance(QUARTER).frame(record);
    assert!(shows(&h, &light), "reduced mid-way");

    let (mut h, _) = running();
    h.ui_mut()
        .set_scheme_theme(Dark, Rc::clone(&light))
        .unwrap();
    h.ui_mut().host.window_frame.edges.shown_again = true;
    h.advance(QUARTER).frame(record);
    assert!(shows(&h, &light), "a frame after a hidden span");
}

/// An underdamped spring swings past its end, and the blend shows the end there, never past it:
/// a theme past one could hold a negative length.
#[test]
fn a_spring_swing_past_the_end_shows_the_end() {
    let (mut h, dark) = running();
    let mut wide = Theme::clone(&dark);
    wide.transition = AnimationSpec::spring(300.0, 10.0);
    wide.focus_ring.width = dark.focus_ring.width + 4.0;
    let wide = Rc::new(wide);
    h.ui_mut().set_scheme_theme(Dark, Rc::clone(&wide)).unwrap();
    let mut held_at_end = false;
    for _ in 0..240 {
        let report = h.advance(Duration::from_millis(16)).frame(record);
        let width = h.ui().theme().focus_ring.width;
        assert!(width <= wide.focus_ring.width, "{width}");
        held_at_end |= report.repaint_requested && width == wide.focus_ring.width;
    }
    assert!(held_at_end, "the swing passed the end while the spring ran");
    assert!(shows(&h, &wide));
}
