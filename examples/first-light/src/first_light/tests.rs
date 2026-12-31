use std::time::Duration;

use palantir::glam::UVec2;
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{
    AgentWindow, ColorScheme, Harness, HarnessDepth, Palette, Preference, Shortcut, ThemeSet,
    UserScale, WindowCommand,
};

use crate::action::Action;
use crate::first_light::{FirstLight, WINDOW};
use crate::look::Look;
use crate::look::appearance::{SEEDS, accent_for};
use crate::settings;
use crate::settings::look_card::accent_id;
use crate::view::View;

fn opened(view: View) -> (Harness<Action>, FirstLight) {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut app = FirstLight::open(view, h.assets());
    app.rest(&mut h);
    (h, app)
}

/// Each tab, and the button of the settings, shows its own view.
#[test]
fn the_bar_shows_each_view() {
    let (mut h, mut app) = opened(View::Settings);
    for view in View::ALL {
        h.click(view.label());
        h.session(&mut app).settle().unwrap();
        assert_eq!(app.view, view);
    }
}

/// Every view shows the clock: at rest it asks for no frame, playing it asks for each and runs by
/// the time that passed, and pausing ends that.
#[test]
fn a_playing_night_runs_in_every_view() {
    for view in View::ALL {
        let (mut h, mut app) = opened(view);
        assert!(!h.frame_app(&mut app).repaint_requested, "{view:?}");
        h.click("Play");
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        let before = app.night.at();
        h.advance(Duration::from_secs(2));
        assert!(h.frame_app(&mut app).repaint_requested, "{view:?}");
        // Half an hour of the night a second.
        assert!((app.night.at() - before - 1.0).abs() < 0.02, "{view:?}");
        h.click("Pause");
        app.rest(&mut h);
        assert!(!h.frame_app(&mut app).repaint_requested, "{view:?}");
    }
}

/// A close over unsaved settings, by the title bar or by Ctrl+Q, brings a question up, from which
/// Cancel stays and Close closes; with all saved it closes at once.
#[test]
fn a_close_over_unsaved_settings_asks_first() {
    let close = WindowCommand::Close(WINDOW);
    for by_key in [false, true] {
        let ask = |h: &mut Harness<Action>| {
            if by_key {
                h.key(Shortcut::ctrl('Q'));
            } else {
                h.request_close();
            }
        };
        let (mut h, mut app) = opened(View::Settings);
        ask(&mut h);
        h.frame_app(&mut app);
        assert!(h.window_commands().contains(&close), "all is saved");

        for (answer, closes) in [("Cancel", false), ("Close", true)] {
            let (mut h, mut app) = opened(View::Settings);
            h.click(settings::parks_id());
            h.session(&mut app).settle().unwrap();
            // It asks over any view.
            h.click("Tonight");
            h.session(&mut app).settle().unwrap();
            ask(&mut h);
            h.session(&mut app).settle().unwrap();
            assert!(!h.window_commands().contains(&close), "it asks first");
            h.click(answer);
            h.frame_app(&mut app);
            let closed = h.window_commands().contains(&close);
            assert_eq!(closed, closes, "{answer}, by a key: {by_key}");
            h.session(&mut app).settle().unwrap();
            assert!(!app.asks_to_close, "the question is gone");
        }
    }
}

/// The scale moves by the card's steps and by the keys of every view, and Ctrl+0 brings it back.
#[test]
fn the_scale_steps_and_resets() {
    let (mut h, mut app) = opened(View::Settings);
    let up = UserScale::ONE.stepped_up();
    h.click("+");
    h.session(&mut app).settle().unwrap();
    assert_eq!(app.window.user_scale, up);
    h.click("−");
    h.session(&mut app).settle().unwrap();
    assert_eq!(app.window.user_scale, UserScale::ONE);
    h.click("Tonight");
    h.session(&mut app).settle().unwrap();
    for (key, scale) in [
        ('=', up),
        ('+', up.stepped_up()),
        ('-', up),
        ('0', UserScale::ONE),
        ('-', UserScale::ONE.stepped_down()),
    ] {
        h.key(Shortcut::ctrl(key));
        h.session(&mut app).settle().unwrap();
        assert_eq!(app.window.user_scale, scale, "Ctrl+{key}");
    }
}

/// A click on an accent swatch asks for the frame that builds the theme, with no other input
/// to wake one: the ring the theme draws takes the seed as the shown scheme solves it.
#[test]
fn a_picked_accent_reaches_the_theme() {
    let (mut h, mut app) = opened(View::Settings);
    h.click(accent_id(1));
    let report = h.frame_app(&mut app);
    assert!(
        report.repaint_requested,
        "the edit asks for the frame that builds its theme"
    );
    h.session(&mut app).settle().unwrap();
    let scheme = h.window().color_scheme();
    assert_eq!(app.appearance.seed(), Some(SEEDS[0]));
    assert_eq!(
        h.window().theme().focus_ring.color,
        accent_for(SEEDS[0], scheme)
    );
    assert!(!app.settings.is_unsaved(), "the look waits for no Save");
}

/// A scheme pick blends in, on a fresh app, whose first build snapped, and after an accent pick:
/// the frame that adopts the scheme does not yet show its theme, and the frames settle on it.
#[test]
fn a_scheme_pick_blends_in() {
    let (mut h, mut app) = opened(View::Settings);
    assert_eq!(app.window.preferences.scheme, Preference::System);
    for accent in [None, Some(accent_id(2))] {
        if let Some(accent) = accent {
            h.click(accent);
            h.session(&mut app).settle().unwrap();
        }
        let (target, label) = match h.window().color_scheme() {
            ColorScheme::Light => (ColorScheme::Dark, "Dark"),
            ColorScheme::Dark => (ColorScheme::Light, "Light"),
        };
        h.click(label);
        // The click is delivered on one frame, and the next adopts the scheme.
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        assert_eq!(h.window().color_scheme(), target);
        assert_ne!(
            h.window().shown_theme(),
            h.window().scheme_theme(target),
            "{label} blends in",
        );
        // The app's own part with the rest.
        let ink = |theme: &ThemeSet| theme.part::<Look>().unwrap().ink;
        assert_ne!(
            ink(h.window().shown_theme()),
            ink(h.window().scheme_theme(target))
        );
        h.session(&mut app).settle().unwrap();
        assert_eq!(h.window().shown_theme(), h.window().scheme_theme(target));
    }
}

/// Every view settles and draws in `scheme`, its bar over the surround at the first texel and its
/// ground at the last, so a regression of one scheme fails on its own.
fn draws_every_view(scheme: ColorScheme) {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(480, 320))
        .depth(HarnessDepth::gpu(gpu.handles()))
        .actions()
        .build();
    h.set_system_color_scheme(Some(scheme));
    let palette = Palette::stock(scheme);
    for view in View::ALL {
        let mut app = FirstLight::open(view, h.assets());
        app.rest(&mut h);
        let shot = h.session(&mut app).shot(None).unwrap();
        let texels = shot.image().texels();
        assert_eq!(texels[0], palette.surround.to_srgba8(), "{view:?}");
        let last = texels.last().unwrap();
        assert_eq!(*last, palette.window_bg.to_srgba8(), "{view:?}");
    }
}

#[test]
fn every_view_draws_in_light() {
    draws_every_view(ColorScheme::Light);
}

#[test]
fn every_view_draws_in_dark() {
    draws_every_view(ColorScheme::Dark);
}

/// Each view's census: draws, pipelines, bind groups, scissors, viewport pushes, vertex buffers and
/// index buffers.
#[rustfmt::skip]
const CENSUS: [(View, [u32; 7]); 4] = [
    //                draws  pipes  groups  scissors  viewports  vertex  index
    (View::Tonight,  [    8,     8,      4,        1,         3,      8,     6]),
    (View::Process,  [   14,     6,     12,        3,         3,      6,     4]),
    (View::Develop,  [    9,     7,      4,        4,         3,      8,     5]),
    (View::Settings, [    2,     2,      2,        1,         1,      2,     1]),
];

/// The census: the calls each view's main pass records, at the bench window's logical size,
/// repainted whole by a resize of 2 px, as `docs/research/2026-11-10-draw-calls.md` counts them:
/// a change to batching moves these. At scale 1, which draws what scale 2 does over a quarter of
/// the pixels, and as a GPU that draws a large fill whole, so every GPU counts alike.
#[test]
fn every_view_records_its_census() {
    let mut gpu = headless_test_gpu().handles();
    gpu.hide_fragments_as(HiddenFragments::Shaded);
    let size = UVec2::new(1280, 720);
    let mut h = Harness::builder(size)
        .depth(HarnessDepth::gpu(gpu))
        .actions()
        .build();
    let census = View::ALL.map(|view| {
        h.resize(size);
        let mut app = FirstLight::open(view, h.assets());
        app.rest(&mut h);
        h.resize(size + UVec2::new(2, 0));
        app.rest(&mut h);
        let counts = main_pass_counts(h.window());
        let calls = [
            counts.draws,
            counts.pipelines,
            counts.groups,
            counts.scissors,
            counts.viewports,
            counts.vertex_buffers,
            counts.index_buffers,
        ];
        (view, calls)
    });
    assert_eq!(census, CENSUS);
}
