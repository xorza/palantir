use crate::action::Action;
use crate::app_state::AppState;
use palantir::glam::UVec2;
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{
    AgentWindow, ColorScheme, Harness, HarnessDepth, Key, Locator, Palette, Preference, Reduction,
    Scroll, Shortcut, ShortcutMods, UiPreferences, WidgetId,
};

use crate::catalog;
use crate::look::appearance::{SEEDS, accent_for};
use crate::page::Page;
use crate::shell::appearance_panel::accent_id;
use crate::shell::rail::{self, LIST, SEARCH};
use crate::shell::{Shell, appearance_panel};

fn open_appearance(h: &mut Harness<Action>, shell: &mut Shell) {
    h.click(appearance_panel::row_id());
    h.session(shell).settle().expect("the frames settle");
}

/// Ctrl+K starts a search; typing narrows the pages Alt+↑ and Alt+↓ step through, which stop
/// at either end; Enter opens the first found; Escape empties the search.
#[test]
fn the_keyboard_searches_and_steps_through_the_pages() {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut shell = Shell::open(Page::ALL[0], h.assets());
    let settle = |h: &mut Harness<Action>, shell: &mut Shell| {
        h.session(shell).settle().expect("the frames settle");
    };
    settle(&mut h, &mut shell);
    let alt = |key| Shortcut::new(ShortcutMods::ALT, key);

    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut shell);
    assert_eq!(shell.app.route.page(), Page::ALL[1]);
    h.key(alt(Key::ArrowUp));
    h.key(alt(Key::ArrowUp));
    settle(&mut h, &mut shell);
    assert_eq!(
        shell.app.route.page(),
        Page::ALL[0],
        "nothing before the first page"
    );

    let found: Vec<Page> = catalog::matching("color").collect();
    assert!(found.len() > 1);
    h.key(Shortcut::ctrl('K'));
    settle(&mut h, &mut shell);
    assert_eq!(h.window().focused(), Some(WidgetId::from_hash(SEARCH)));
    h.type_text("color");
    h.key(Key::Enter);
    settle(&mut h, &mut shell);
    assert_eq!(
        shell.app.route.page(),
        found[0],
        "Enter opens the first page found"
    );
    assert_eq!(
        h.window().focused(),
        Some(rail::item_id(found[0])),
        "and focuses its item"
    );
    for &next in &found[1..] {
        h.key(alt(Key::ArrowDown));
        settle(&mut h, &mut shell);
        assert_eq!(
            shell.app.route.page(),
            next,
            "the next found, past the rest"
        );
    }
    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut shell);
    assert_eq!(
        Some(&shell.app.route.page()),
        found.last(),
        "nothing past the last"
    );

    h.key(Shortcut::ctrl('K'));
    settle(&mut h, &mut shell);
    assert_eq!(
        h.window().focused(),
        Some(WidgetId::from_hash(SEARCH)),
        "Ctrl+K from the list"
    );
    assert_eq!(shell.app.route.query, "", "a new search");
    h.type_text("grad");
    settle(&mut h, &mut shell);
    h.key(Key::Escape);
    settle(&mut h, &mut shell);
    assert_eq!(shell.app.route.query, "");
}

/// The tour opens on its own picks, each preference row sets only its own, and the arrows
/// step within one track.
#[test]
fn a_pressed_segment_sets_its_rows_preference() {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut shell = Shell::open(Page::Settings, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    let preferences = |shell: &Shell| shell.app.settings.preferences;
    assert_eq!(
        preferences(&shell),
        AppState::PREFERENCES,
        "the tour's picks"
    );
    open_appearance(&mut h, &mut shell);

    h.click("Dark");
    h.session(&mut shell).settle().expect("the frames settle");
    // "Less" is on the motion row, then the transparency row.
    h.click(Locator::from("Less").nth(1));
    h.session(&mut shell).settle().expect("the frames settle");
    assert_eq!(
        preferences(&shell),
        UiPreferences {
            scheme: Preference::Fixed(ColorScheme::Dark),
            transparency: Preference::Fixed(Reduction::Reduced),
            ..AppState::PREFERENCES
        }
    );

    // The motion row's "Full", then one arrow right, which moves the pick to its "Less".
    h.click(Locator::from("Full").nth(0));
    h.session(&mut shell).settle().expect("the frames settle");
    assert_eq!(
        preferences(&shell).motion,
        Preference::Fixed(Reduction::Unreduced)
    );
    h.key(Key::ArrowRight);
    h.session(&mut shell).settle().expect("the frames settle");
    assert_eq!(
        preferences(&shell),
        UiPreferences {
            scheme: Preference::Fixed(ColorScheme::Dark),
            motion: Preference::Fixed(Reduction::Reduced),
            transparency: Preference::Fixed(Reduction::Reduced),
            ..AppState::PREFERENCES
        }
    );
}

/// A click on an accent swatch asks for the frame that builds the theme, with no other input
/// to wake one: the ring the theme draws takes the seed as the shown scheme solves it.
#[test]
fn a_picked_accent_reaches_the_theme() {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut shell = Shell::open(Page::Settings, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    open_appearance(&mut h, &mut shell);
    h.click(accent_id(1));
    let report = h.frame_app(&mut shell);
    assert!(
        report.repaint_requested,
        "the edit asks for the frame that builds its theme"
    );
    h.session(&mut shell).settle().expect("the frames settle");
    let scheme = h.window().color_scheme();
    assert_eq!(shell.app.appearance.seed(), Some(SEEDS[0]));
    assert_eq!(
        h.window().theme().focus_ring.color,
        accent_for(SEEDS[0], scheme)
    );
}

/// A scheme pick blends in, on a fresh tour, whose first build snapped, and after a live edit:
/// the frame that adopts the scheme does not yet show its theme, and the frames settle on it.
#[test]
fn a_scheme_pick_blends_after_an_edit() {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut shell = Shell::open(Page::Settings, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    open_appearance(&mut h, &mut shell);
    let pick_the_other_scheme = |h: &mut Harness<Action>, shell: &mut Shell| {
        let (target, label) = match h.window().color_scheme() {
            ColorScheme::Light => (ColorScheme::Dark, "Dark"),
            ColorScheme::Dark => (ColorScheme::Light, "Light"),
        };
        h.click(label);
        // The click is delivered on one frame, and the next adopts the scheme.
        h.frame_app(shell);
        h.frame_app(shell);
        assert_eq!(h.window().color_scheme(), target);
        assert_ne!(
            h.window().shown_theme(),
            h.window().scheme_theme(target),
            "{label} blends in",
        );
        h.session(shell).settle().expect("the frames settle");
        assert_eq!(h.window().shown_theme(), h.window().scheme_theme(target));
    };
    pick_the_other_scheme(&mut h, &mut shell);

    shell.app.appearance.set_ring_width(4.0);
    h.session(&mut shell).settle().expect("the frames settle");
    assert_eq!(h.window().theme().focus_ring.width, 4.0);
    pick_the_other_scheme(&mut h, &mut shell);
}

/// A page opened from the keyboard far down the list scrolls its item into view: on a short
/// window the last item starts out of view, and after Alt+↓ steps onto it the list has moved
/// so the whole 28 px item shows.
#[test]
fn a_page_opened_from_the_keyboard_scrolls_into_view() {
    let mut h = Harness::builder(UVec2::new(1280, 480))
        .mono()
        .actions()
        .build();
    let [.., before_last, last] = Page::ALL;
    let mut shell = Shell::open(before_last, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    let item = rail::item_id(last);
    let list = WidgetId::from_hash(LIST);
    let shown = |h: &mut Harness<Action>| h.shown().response_for(item).rect.map(|rect| rect.size.h);
    assert_ne!(
        shown(&mut h),
        Some(28.0),
        "the last item starts out of full view"
    );
    let before = Scroll::offset(h.window(), list).y;
    h.key(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown));
    h.session(&mut shell).settle().expect("the frames settle");
    assert_eq!(shell.app.route.page(), last);
    assert!(
        Scroll::offset(h.window(), list).y > before,
        "the list scrolled"
    );
    assert_eq!(shown(&mut h), Some(28.0), "the whole item shows");
}

/// Every page settles and draws in `scheme`, over the rail's surround at the top-left texel and
/// the page's ground at the top-right one, so a regression of one scheme fails on its own.
fn draws_every_page(scheme: ColorScheme) {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(480, 320))
        .depth(HarnessDepth::gpu(gpu.handles()))
        .actions()
        .build();
    h.set_system_color_scheme(Some(scheme));
    let palette = Palette::stock(scheme);
    for page in Page::ALL {
        let mut shell = Shell::open(page, h.assets());
        h.session(&mut shell).settle().unwrap();
        let shot = h.session(&mut shell).shot(None).unwrap();
        let texels = shot.image().texels();
        let w = usize::try_from(shot.image().size().x).unwrap();
        assert_eq!(texels[0], palette.surround.to_srgba8(), "{page:?}");
        assert_eq!(texels[w - 1], palette.window_bg.to_srgba8(), "{page:?}");
    }
}

#[test]
fn every_page_draws_in_light() {
    draws_every_page(ColorScheme::Light);
}

#[test]
fn every_page_draws_in_dark() {
    draws_every_page(ColorScheme::Dark);
}

/// Each page's census: draws, pipelines, bind groups, scissors, viewport pushes, vertex buffers and
/// index buffers.
#[rustfmt::skip]
const CENSUS: [(Page, [u32; 7]); 39] = [
    //                   draws  pipes  groups  scissors  viewports  vertex  index
    (Page::Home,         [   18,    18,      3,        1,         3,     18,    15]),
    (Page::Settings,     [    3,     3,      2,        1,         1,      3,     2]),
    (Page::Develop,      [   11,     7,      4,        6,         3,      8,     5]),
    (Page::Telemetry,    [    7,     7,      2,        1,         1,      7,     6]),
    (Page::Patchbay,     [    5,     5,      2,        3,         1,      5,     4]),
    (Page::Sizing,       [   11,     9,      2,        5,         1,      9,     3]),
    (Page::Containers,   [   23,    22,      2,        5,         1,     22,     5]),
    (Page::Text,         [   13,    13,      2,        3,         1,     13,     3]),
    (Page::Scroll,       [   12,    10,      2,        5,         1,     10,     1]),
    (Page::Clip,         [   20,    20,      2,        5,         1,     16,     1]),
    (Page::Buttons,      [    5,     5,      2,        1,         1,      5,     3]),
    (Page::Choices,      [    9,     9,      2,        3,         1,      9,     3]),
    (Page::Values,       [   19,    19,      2,        5,         1,     19,     3]),
    (Page::TextField,    [   11,    11,      2,        3,         1,     11,     3]),
    (Page::Color,        [   15,    12,      7,        3,         3,     10,     3]),
    (Page::Overlays,     [    5,     5,      2,        1,         1,      5,     3]),
    (Page::Tabs,         [   11,    11,      2,        3,         1,     11,     3]),
    (Page::Dock,         [   15,    10,      5,        7,         3,     10,     3]),
    (Page::Shapes,       [   17,    16,      2,        5,         1,     16,     3]),
    (Page::Strokes,      [   19,    17,      2,        5,         1,     17,     3]),
    (Page::Gradients,    [   15,    13,      2,        5,         1,     12,     1]),
    (Page::Shadows,      [   19,    16,      2,        7,         1,     15,     1]),
    (Page::Images,       [   19,    18,      4,        3,         3,     18,     3]),
    (Page::Icons,        [    5,     4,      2,        1,         1,      5,     1]),
    (Page::Materials,    [   20,    19,      6,        4,         3,     19,     2]),
    (Page::Shaders,      [   12,    12,      3,        3,         3,     12,     3]),
    (Page::GpuView,      [    9,     9,      4,        3,         3,      9,     1]),
    (Page::Motion,       [   20,    20,      2,        6,         1,     20,     5]),
    (Page::Drag,         [   10,    10,      2,        3,         1,     10,     1]),
    (Page::Focus,        [    6,     6,      2,        3,         1,      6,     1]),
    (Page::Windows,      [    6,     6,      2,        1,         1,      6,     1]),
    (Page::Background,   [   10,    10,      2,        5,         1,     10,     1]),
    (Page::CustomWidget, [    7,     7,      2,        1,         1,      7,     5]),
    (Page::CustomPanel,  [    8,     8,      2,        3,         1,      8,     1]),
    (Page::Gallery,      [   10,    10,      2,        3,         1,     10,     1]),
    (Page::Theme,        [   15,    15,      2,        3,         1,     15,     3]),
    (Page::Frames,       [   12,    12,      2,        3,         1,     12,     5]),
    (Page::Testing,      [   10,    10,      2,        5,         1,     10,     1]),
    (Page::Checks,       [    4,     2,      2,        3,         1,      2,     1]),
];

/// The census: the calls each page's main pass records, at the bench window's logical size,
/// repainted whole by a resize of 2 px, as `docs/research/2026-11-10-draw-calls.md` counts them:
/// a change to batching moves these. At scale 1, which draws what scale 2 does over a quarter of
/// the pixels, and as a GPU that draws a large fill whole, so every GPU counts alike.
#[test]
fn every_page_records_its_census() {
    let mut gpu = headless_test_gpu().handles();
    gpu.hide_fragments_as(HiddenFragments::Shaded);
    let size = UVec2::new(1280, 720);
    let mut h = Harness::builder(size)
        .depth(HarnessDepth::gpu(gpu))
        .actions()
        .build();
    let mut census = Vec::new();
    for page in Page::ALL {
        h.resize(size);
        let mut shell = Shell::open(page, h.assets());
        h.session(&mut shell).settle().unwrap();
        h.resize(size + UVec2::new(2, 0));
        h.session(&mut shell).settle().unwrap();
        let counts = main_pass_counts(h.window());
        census.push((
            page,
            [
                counts.draws,
                counts.pipelines,
                counts.groups,
                counts.scissors,
                counts.viewports,
                counts.vertex_buffers,
                counts.index_buffers,
            ],
        ));
    }
    assert_eq!(census, CENSUS);
}
