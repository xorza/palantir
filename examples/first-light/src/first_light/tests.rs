use std::time::Duration;

use palantir::glam::UVec2;
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{AgentWindow, Harness, HarnessDepth, Shortcut, UserScale, WindowCommand};

use crate::action::Action;
use crate::first_light::{FirstLight, WINDOW};
use crate::look::NIGHT;
use crate::night::NightAction;
use crate::settings;
use crate::timeline;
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
        h.click(timeline::play_id());
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        let before = app.night.at();
        h.advance(Duration::from_secs(2));
        assert!(h.frame_app(&mut app).repaint_requested, "{view:?}");
        // Half an hour of the night a second.
        assert!((app.night.at() - before - 1.0).abs() < 0.02, "{view:?}");
        h.click(timeline::play_id());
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

/// Every view draws over the picture, and over the bare night while there is none.
#[test]
fn every_view_draws_over_the_picture() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(1000, 680))
        .depth(HarnessDepth::gpu(gpu.handles()))
        .actions()
        .build();
    for view in View::ALL {
        let mut app = FirstLight::open(view, h.assets());
        let mut corner = |hour| {
            app.night.update(NightAction::Seek(hour), Duration::ZERO);
            app.rest(&mut h);
            let shot = h.session(&mut app).shot(None).unwrap();
            shot.image().texels()[0]
        };
        assert_eq!(corner(0.0), NIGHT.to_srgba8(), "{view:?}");
        if view != View::Settings {
            assert_ne!(corner(4.5), NIGHT.to_srgba8(), "{view:?}");
        }
    }
}

/// Each view's census: draws, pipelines, bind groups, scissors, viewport pushes, vertex buffers and
/// index buffers.
#[rustfmt::skip]
const CENSUS: [(View, [u32; 7]); 4] = [
    //                draws  pipes  groups  scissors  viewports  vertex  index
    (View::Tonight,  [   18,    17,     12,        3,         8,     16,     9]),
    (View::Process,  [   22,    14,     17,        4,         6,     12,     7]),
    (View::Develop,  [   19,    15,      9,        7,         6,     14,     8]),
    (View::Settings, [    9,     9,      6,        2,         3,      9,     5]),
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
