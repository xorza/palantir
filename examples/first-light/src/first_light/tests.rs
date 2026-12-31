use std::time::Duration;

use palantir::glam::UVec2;
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{AgentWindow, Harness, HarnessDepth, Shortcut, UserScale, WindowCommand};

use crate::action::Action;
use crate::first_light::{FirstLight, WINDOW};
use crate::look::NIGHT;
use crate::night::NightAction;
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

/// Each name in the bar shows its own view, and the settings open and close over any.
#[test]
fn the_bar_shows_each_view() {
    let (mut h, mut app) = opened(View::Develop);
    for view in View::ALL {
        h.click(view.label());
        h.session(&mut app).settle().unwrap();
        assert_eq!(app.view, view);
        for open in [true, false] {
            h.click("Settings");
            h.session(&mut app).settle().unwrap();
            assert_eq!(app.is_sheet_open(), open);
        }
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

/// The title bar and Ctrl+Q close the window.
#[test]
fn the_window_closes() {
    for by_key in [false, true] {
        let (mut h, mut app) = opened(View::Tonight);
        if by_key {
            h.key(Shortcut::ctrl('Q'));
        } else {
            h.request_close();
        }
        h.frame_app(&mut app);
        let close = WindowCommand::Close(WINDOW);
        assert!(h.window_commands().contains(&close), "by a key: {by_key}");
    }
}

/// The scale moves by the keys of every view, and Ctrl+0 brings it back.
#[test]
fn the_scale_steps_and_resets() {
    let (mut h, mut app) = opened(View::Tonight);
    let up = UserScale::ONE.stepped_up();
    for (key, scale) in [
        ('=', up),
        ('+', up.stepped_up()),
        ('-', up),
        ('0', UserScale::ONE),
        ('-', UserScale::ONE.stepped_down()),
    ] {
        h.key(Shortcut::ctrl(key));
        h.session(&mut app).settle().unwrap();
        assert_eq!(app.settings.scale, scale, "Ctrl+{key}");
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
        assert_ne!(corner(4.5), NIGHT.to_srgba8(), "{view:?}");
    }
}

/// Each view's census: draws, pipelines, bind groups, scissors, viewport pushes, vertex buffers and
/// index buffers.
#[rustfmt::skip]
const CENSUS: [(View, [u32; 7]); 3] = [
    //                draws  pipes  groups  scissors  viewports  vertex  index
    (View::Tonight,  [   18,    17,     12,        3,         8,     16,     9]),
    (View::Process,  [   32,    32,     29,        5,        24,     31,     8]),
    (View::Develop,  [   29,    23,     21,        8,        11,     23,    13]),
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
