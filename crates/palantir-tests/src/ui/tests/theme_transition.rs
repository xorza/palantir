//! A change of the shown theme, blended frame by frame under `BaseTheme::transition`.

use std::rc::Rc;
use std::time::Duration;

use glam::UVec2;

use palantir_core::ColorScheme::{Dark, Light};
use palantir_core::internals::Ui;
use palantir_core::parts::{WindowParts, reduction};
use palantir_core::suite_internals::Under;
use palantir_core::{
    AnimationSpec, BaseTheme, ColorScheme, Configure, Easing, Preference, Reduction, Reductions,
    ThemeSet, WindowSettings,
};
use palantir_host::Harness;
use palantir_widgets::{Button, Theme, WidgetsTheme};

const SURFACE: UVec2 = UVec2::new(200, 100);

/// 125 ms, linear: a frame of 1/32 s is a quarter of it, each in exact binary fractions.
const SPEC: AnimationSpec = AnimationSpec::duration(Duration::from_millis(125), Easing::Linear);

const QUARTER: Duration = Duration::from_micros(31_250);

fn record(ui: &mut Ui) {
    Button::new().id_salt("apply").label("Apply").show(ui);
}

fn under(scheme: ColorScheme, transition: AnimationSpec) -> ThemeSet {
    edited(scheme, |base| base.transition = transition)
}

/// The stock theme of `scheme` under [`SPEC`], its base edited by `edit`.
fn edited(scheme: ColorScheme, edit: impl FnOnce(&mut BaseTheme)) -> ThemeSet {
    let mut theme = Theme::stock(scheme);
    theme.base.transition = SPEC;
    edit(&mut theme.base);
    theme.into()
}

/// The whole theme the window shows, the stock widgets' part known.
fn shown(h: &mut Harness) -> ThemeSet {
    h.ui_mut().theme_part::<WidgetsTheme>();
    h.ui().shown_theme().clone()
}

/// A harness that ran no frame, its themes under [`SPEC`].
fn fresh() -> Harness {
    let mut h = Harness::mono(SURFACE);
    h.set_scheme_theme(Dark, under(Dark, SPEC)).unwrap();
    h.set_scheme_theme(Light, under(Light, SPEC)).unwrap();
    h
}

/// A [`fresh`] harness past its second frame, with the dark theme it shows.
fn running() -> (Harness, ThemeSet) {
    let mut h = fresh();
    h.prime(2, record);
    let dark = shown(&mut h);
    (h, dark)
}

/// Where the shown stock widgets' part lies.
fn part_at(h: &mut Harness) -> *const WidgetsTheme {
    Rc::as_ptr(&h.ui_mut().theme_part())
}

fn shows(h: &mut Harness, theme: &ThemeSet) -> bool {
    shown(h) == *theme
}

/// A stock theme runs [`AnimationSpec::THEME`], 300 ms `OutCubic`.
#[test]
fn the_default_is_300_ms_out_cubic() {
    assert_eq!(BaseTheme::stock(Dark).transition, AnimationSpec::THEME);
    assert_eq!(BaseTheme::stock(Light).transition, AnimationSpec::THEME);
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
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    assert_eq!(
        shown(&mut h),
        dark,
        "the change's own frame keeps its theme"
    );

    let mut blend = None;
    for quarters in 1..4 {
        h.advance(QUARTER);
        let report = h.frame(record);
        blend.get_or_insert_with(|| part_at(&mut h));
        let t = quarters as f32 / 4.0;
        assert_eq!(shown(&mut h), ThemeSet::blend_of(&dark, &light, t), "{t}");
        assert!(report.repaint_requested, "{t}: a blend owes the next frame");
    }
    h.advance(QUARTER);
    h.frame(record);
    assert!(shows(&mut h, &light));
    let report = h.frame(record);
    assert!(
        !report.repaint_requested,
        "a landed transition asks for nothing"
    );

    // The next run blends into the first run's buffer, so a window allocates for its first alone.
    h.set_scheme_theme(Dark, dark).unwrap();
    h.advance(QUARTER).frame(record);
    assert_eq!(Some(part_at(&mut h)), blend);
}

/// Turned back at ¼, a duration runs only the way it came, ¼ of its length: half that later it
/// shows ⅛, and then it lands on the theme it left.
#[test]
fn a_change_back_mid_way_runs_only_the_way_it_came() {
    let (mut h, dark) = running();
    let light = under(Light, SPEC);
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    h.advance(QUARTER).frame(record);
    h.set_scheme_theme(Dark, dark.clone()).unwrap();
    h.advance(QUARTER / 2).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&dark, &light, 0.125));
    h.advance(QUARTER / 2).frame(record);
    assert!(shows(&mut h, &dark));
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
    h.set_scheme_theme(Dark, dark.clone()).unwrap();
    h.prime(2, record);
    let light = under(Light, SPEC);
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    h.advance(QUARTER).frame(record);
    h.advance(QUARTER).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&dark, &light, 0.5));
    h.set_scheme_theme(Dark, dark.clone()).unwrap();
    h.advance(QUARTER).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&dark, &light, 0.375));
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
        let theme = edited(Dark, |base| {
            base.focus_ring.width = target;
            base.transition = AnimationSpec::THEME;
        });
        h.set_scheme_theme(Dark, theme).unwrap();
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
    h.set_scheme_theme(Light, light.clone()).unwrap();
    h.set_system_color_scheme(Some(Light));
    h.advance(QUARTER).frame(record);
    assert!(shows(&mut h, &light));

    h.set_system_color_scheme(Some(Dark));
    h.advance(QUARTER).frame(record);
    assert!(shows(&mut h, &light), "no step yet");
    h.advance(QUARTER).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&light, &dark, 0.25));
}

/// A theme that differs in its transition alone is a change: one under a moving spec runs, and one
/// under [`AnimationSpec::SNAP`] lands. An equal theme in a new handle changes nothing.
#[test]
fn a_change_of_the_transition_alone_is_a_change() {
    let (mut h, dark) = running();
    h.set_scheme_theme(Dark, dark).unwrap();
    assert!(
        !WindowParts::of(h.ui()).look.theme.is_moving(),
        "an equal theme"
    );

    let slower = under(
        Dark,
        AnimationSpec::duration(Duration::from_millis(250), Easing::Linear),
    );
    h.set_scheme_theme(Dark, slower).unwrap();
    assert!(
        WindowParts::of(h.ui()).look.theme.is_moving(),
        "a moving spec"
    );

    let still = under(Dark, AnimationSpec::SNAP);
    h.set_scheme_theme(Dark, still.clone()).unwrap();
    assert!(
        !WindowParts::of(h.ui()).look.theme.is_moving(),
        "no transition"
    );
    assert!(shows(&mut h, &still));
}

/// A third theme mid-way starts from the blend shown: a quarter on, the lerp from that blend.
#[test]
fn a_third_theme_mid_way_starts_from_the_blend_shown() {
    let (mut h, dark) = running();
    let light = under(Light, SPEC);
    h.set_scheme_theme(Dark, light).unwrap();
    h.advance(QUARTER).frame(record);
    let blend = shown(&mut h);
    let third = edited(Dark, |base| base.focus_ring.width = 9.0);
    h.set_scheme_theme(Dark, third.clone()).unwrap();
    assert_eq!(shown(&mut h), blend, "the change keeps the blend");
    h.advance(QUARTER).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&blend, &third, 0.25));
    assert_ne!(shown(&mut h), dark);
}

/// An app may hold the part a run shows: a step, a third theme and the run's end each write a
/// buffer of the run's own, so every held handle keeps the look it was taken as, and none becomes a
/// later run's buffer.
#[test]
fn a_held_blend_keeps_its_look_through_the_run() {
    let (mut h, dark) = running();
    let part = |h: &mut Harness| h.ui_mut().theme_part::<WidgetsTheme>();
    let dark_part = dark.part::<WidgetsTheme>().unwrap();
    let light = under(Light, SPEC);
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    h.advance(QUARTER).frame(record);
    let quarter = part(&mut h);
    let quarter_at = WidgetsTheme::clone(&quarter);

    // A step writes past the held blend.
    h.advance(QUARTER).frame(record);
    let half = part(&mut h);
    assert!(!Rc::ptr_eq(&half, &quarter), "a buffer of its own");
    assert_eq!(*quarter, quarter_at, "the held blend keeps its look");
    let half_at = WidgetsTheme::clone(&half);
    let blend = ThemeSet::blend_of(&dark, &light, 0.5);
    assert_eq!(half_at, *blend.part().unwrap());

    // A third theme starts from the held blend without writing it, or the start it left.
    let third = edited(Dark, |base| base.focus_ring.width = 9.0);
    h.set_scheme_theme(Dark, third.clone()).unwrap();
    assert_eq!(shown(&mut h), blend, "the change keeps the blend");
    h.advance(QUARTER).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&blend, &third, 0.25));

    // The run's end shows the third theme, and a later run writes no held handle.
    h.advance(QUARTER * 4).frame(record);
    assert!(shows(&mut h, &third));
    h.set_scheme_theme(Dark, light).unwrap();
    h.advance(QUARTER).frame(record);
    let later = part(&mut h);
    for held in [&quarter, &half, &dark_part] {
        assert!(!Rc::ptr_eq(&later, held), "a held part is no run's buffer");
    }
    assert_eq!(*quarter, quarter_at);
    assert_eq!(*half, half_at);
    assert_eq!(*dark_part, Theme::stock(Dark).widgets);
}

/// A scheme change starts at the theme shown: the frame that adopts the scheme shows the old
/// theme, and the next a quarter of the way.
#[test]
fn a_scheme_change_blends_from_the_next_frame() {
    let (mut h, dark) = running();
    h.set_system_color_scheme(Some(Light));
    h.advance(QUARTER).frame(record);
    assert_eq!(h.ui().color_scheme(), Light);
    assert!(shows(&mut h, &dark), "no step yet");
    h.advance(QUARTER).frame(record);
    let light = h.ui().scheme_theme(Light).clone();
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&dark, &light, 0.25));

    // Two schemes that hold one theme change nothing: no run, so no frame is owed, and the theme
    // epoch stays, so nothing records again, whether the change would run or snap.
    for reduced in [false, true] {
        let (mut h, dark) = running();
        h.set_system_reductions(Reductions {
            motion: reduction::of(reduced),
            ..Reductions::NONE
        });
        h.set_scheme_theme(Light, dark.clone()).unwrap();
        let epoch = WindowParts::of(h.ui()).look.theme.epoch();
        h.set_system_color_scheme(Some(Light));
        let report = h.advance(QUARTER).frame(record);
        assert_eq!(h.ui().color_scheme(), Light);
        assert!(shows(&mut h, &dark));
        assert_eq!(
            WindowParts::of(h.ui()).look.theme.epoch(),
            epoch,
            "reduced {reduced}"
        );
        assert!(!report.repaint_requested, "reduced {reduced}: nothing runs");
    }
}

/// A scheme the first frame's record picks shows in that frame, and one the system answers right
/// after it lands on the second, which adopts it and asks for nothing. One picked in the second
/// frame blends: that frame shows the dark theme it leaves, and the third a quarter of the way.
#[test]
fn a_scheme_picked_in_the_first_frame_lands() {
    let pick = |settings: &mut WindowSettings| {
        settings.preferences.scheme = Preference::Fixed(Light);
    };
    for by_system in [false, true] {
        let mut h = fresh();
        let mut settings = WindowParts::of(h.ui()).look.held_settings();
        if !by_system {
            pick(&mut settings);
        }
        h.frame_app(&mut Under { settings, record });
        assert_eq!(h.ui().color_scheme(), if by_system { Dark } else { Light });
        if by_system {
            h.set_system_color_scheme(Some(Light));
        }
        let report = h.advance(QUARTER).frame(record);
        let light = h.ui().scheme_theme(Light).clone();
        assert!(shows(&mut h, &light), "by the system {by_system}");
        assert!(!report.repaint_requested, "by the system {by_system}");
    }

    let mut h = fresh();
    h.frame(record);
    let [dark, light] = [Dark, Light].map(|scheme| h.ui().scheme_theme(scheme).clone());
    let mut settings = WindowParts::of(h.ui()).look.held_settings();
    pick(&mut settings);
    let report = h
        .advance(QUARTER)
        .frame_app(&mut Under { settings, record });
    assert!(shows(&mut h, &dark), "no step yet");
    assert!(report.repaint_requested);
    h.advance(QUARTER).frame(record);
    assert_eq!(shown(&mut h), ThemeSet::blend_of(&dark, &light, 0.25));
}

/// A change snaps before the window's second frame, to a theme under no transition, with motion
/// reduced since the last frame, and on a frame after a hidden span. A change to a theme under no
/// transition ends a running one at once, and reducing motion ends it where it heads on the next
/// frame.
#[test]
fn a_change_snaps_where_nothing_should_move() {
    let light = under(Light, SPEC);

    let mut fresh = Harness::mono(SURFACE);
    fresh.set_scheme_theme(Dark, light.clone()).unwrap();
    assert!(shows(&mut fresh, &light), "before the first frame");

    let still = under(Light, AnimationSpec::SNAP);
    let (mut h, _) = running();
    h.set_scheme_theme(Dark, still.clone()).unwrap();
    assert!(shows(&mut h, &still), "no transition");

    let (mut h, _) = running();
    h.set_system_reductions(Reductions {
        motion: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.frame(record);
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    assert!(shows(&mut h, &light), "motion reduced");

    let (mut h, _) = running();
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    h.advance(QUARTER).frame(record);
    h.set_scheme_theme(Dark, still.clone()).unwrap();
    assert!(shows(&mut h, &still), "no transition ends a running one");

    let (mut h, _) = running();
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    h.advance(QUARTER).frame(record);
    h.set_system_reductions(Reductions {
        motion: Reduction::Reduced,
        ..Reductions::NONE
    });
    h.advance(QUARTER).frame(record);
    assert!(shows(&mut h, &light), "reduced mid-way");

    let (mut h, _) = running();
    h.set_scheme_theme(Dark, light.clone()).unwrap();
    h.advance(QUARTER).frame_shown_again(record);
    assert!(shows(&mut h, &light), "a frame after a hidden span");
}

/// An underdamped spring swings past its end, and the blend shows the end there, never past it:
/// a theme past one could hold a negative length.
#[test]
fn a_spring_swing_past_the_end_shows_the_end() {
    let (mut h, dark) = running();
    let wide_width = dark.base().focus_ring.width + 4.0;
    let wide = edited(Dark, |base| {
        base.transition = AnimationSpec::spring(300.0, 10.0);
        base.focus_ring.width = wide_width;
    });
    h.set_scheme_theme(Dark, wide.clone()).unwrap();
    let mut held_at_end = false;
    for _ in 0..240 {
        let report = h.advance(Duration::from_millis(16)).frame(record);
        let width = h.ui().theme().focus_ring.width;
        assert!(width <= wide_width, "{width}");
        held_at_end |= report.repaint_requested && width == wide_width;
    }
    assert!(held_at_end, "the swing passed the end while the spring ran");
    assert!(shows(&mut h, &wide));
}
