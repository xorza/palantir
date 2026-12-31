use crate::action::Action;
use crate::app_state::AppState;
use std::path::Path;

use palantir::glam::UVec2;
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{
    AgentWindow, ColorScheme, Harness, HarnessDepth, Key, Locator, Palette, Preference, Reduction,
    Scroll, Shortcut, ShortcutMods, UiPreferences, WidgetId,
};

use crate::appearance::{SEEDS, accent_for};
use crate::shell::{CARD, LIST, PAGES, SEARCH, Shell, accent_id};

/// Every page's source is a file of the repository, so the header names no file that is gone.
#[test]
fn the_sources_name_real_files() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate sits in the repository");
    for page in PAGES {
        assert!(root.join(page.source).is_file(), "{}", page.source);
    }
}

/// A query finds a page by its label or blurb, ASCII case ignored: "WINDOW" finds App &
/// windows, "MESH" Shapes by "meshes", "béz" Strokes' "béziers"; the empty query finds all.
#[test]
fn a_query_finds_pages_by_label_or_blurb() {
    let found = |query: &str| -> Vec<&str> {
        PAGES
            .iter()
            .filter(|page| page.matches(query))
            .map(|page| page.label)
            .collect()
    };
    assert_eq!(found("").len(), PAGES.len());
    assert_eq!(found("WINDOW"), ["App & windows"]);
    assert_eq!(found("MESH"), ["Shapes"]);
    assert_eq!(found("grad"), ["Gradients"]);
    assert_eq!(found("béz"), ["Strokes"]);
    assert_eq!(found("BÉZ"), Vec::<&str>::new(), "only ASCII letters fold");
    assert_eq!(found("no such page"), Vec::<&str>::new());
}

/// The card of each page ends at the window's edge in a window 1000 px wide, and in one 1 px
/// either side of where a page of two columns stacks them: with the rail and the insets taking
/// 360 px, at 704 + 360 = 1064.
#[test]
fn no_page_runs_past_a_window_of_1000_px() {
    for (page, tour) in PAGES.iter().enumerate() {
        for width in [1000, 1063, 1064] {
            let mut h = Harness::builder(UVec2::new(width, 800)).actions().build();
            let mut shell = Shell::open(page, h.assets());
            h.session(&mut shell).settle().expect("the frames settle");
            let card = h
                .window()
                .layout_rect(WidgetId::from_hash(CARD))
                .expect("the page shows");
            assert_eq!(
                card.min.x + card.size.w,
                width as f32,
                "{} at {width}",
                tour.label
            );
        }
    }
}

/// The right column of Controls, which holds the "accent" button, stands beside the left one,
/// which ends in "Apply", until the row is under 704 px, and then under it. It comes back as
/// the window widens.
#[test]
fn two_columns_stack_in_a_narrow_window() {
    let page = Shell::page_idx("Controls").expect("the tour has the page");
    let mut h = Harness::builder(UVec2::new(1064, 1600)).actions().build();
    let mut shell = Shell::open(page, h.assets());
    for (width, stacked) in [(1064, false), (1063, true), (1064, false)] {
        h.resize(UVec2::new(width, 1600));
        h.session(&mut shell).settle().expect("the frames settle");
        let widgets = h.widgets(None);
        let [apply, accent] = ["Apply", "accent"].map(|text| {
            let button = widgets.iter().find(|widget| widget.text == text);
            button.expect("the button shows").rect
        });
        assert_eq!(accent.min.y > apply.min.y, stacked, "{width}");
        assert_eq!(accent.min.x > apply.min.x, !stacked, "{width}");
    }
}

fn label(shell: &Shell) -> &'static str {
    PAGES[shell.app.route.active].label
}

/// Ctrl+K starts a search; typing narrows the pages Alt+↑ and Alt+↓ step through, which stop
/// at either end; Enter opens the first found; Escape empties the search.
#[test]
fn the_keyboard_searches_and_steps_through_the_pages() {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut shell = Shell::open(0, h.assets());
    let settle = |h: &mut Harness<Action>, shell: &mut Shell| {
        h.session(shell).settle().expect("the frames settle");
    };
    settle(&mut h, &mut shell);
    let alt = |key| Shortcut::new(ShortcutMods::ALT, key);

    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut shell);
    assert_eq!(label(&shell), "Colors");
    h.key(alt(Key::ArrowUp));
    h.key(alt(Key::ArrowUp));
    settle(&mut h, &mut shell);
    assert_eq!(label(&shell), "Controls", "nothing before the first page");

    h.key(Shortcut::ctrl('K'));
    settle(&mut h, &mut shell);
    assert_eq!(h.window().focused(), Some(WidgetId::from_hash(SEARCH)));
    h.type_text("image");
    h.key(Key::Enter);
    settle(&mut h, &mut shell);
    assert_eq!(label(&shell), "Images", "Enter opens the first page found");
    assert_eq!(
        h.window().focused(),
        Some(PAGES[Shell::page_idx("Images").unwrap()].item_id()),
        "and focuses its item"
    );
    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut shell);
    assert_eq!(label(&shell), "GPU view", "the next found, past the rest");
    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut shell);
    assert_eq!(label(&shell), "GPU view", "nothing past the last found");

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
    let mut shell = Shell::open(0, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    let preferences = |shell: &Shell| shell.app.settings.preferences;
    assert_eq!(
        preferences(&shell),
        AppState::PREFERENCES,
        "the tour's picks"
    );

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

    // The frame rate row's "Less", then the power row's.
    for row in [3, 2] {
        h.click(Locator::from("Less").nth(row));
        h.session(&mut shell).settle().expect("the frames settle");
        assert_eq!(
            preferences(&shell),
            UiPreferences {
                scheme: Preference::Fixed(ColorScheme::Dark),
                motion: Preference::Fixed(Reduction::Reduced),
                transparency: Preference::Fixed(Reduction::Reduced),
                power: if row == 2 {
                    Preference::Fixed(Reduction::Reduced)
                } else {
                    AppState::PREFERENCES.power
                },
                frame_rate: Preference::Fixed(Reduction::Reduced),
            }
        );
    }
}

/// A click on an accent swatch builds the theme with no other input: the ring the theme draws
/// takes the seed as the shown scheme solves it.
#[test]
fn a_picked_accent_reaches_the_theme() {
    let mut h = Harness::builder(UVec2::new(1280, 800))
        .mono()
        .actions()
        .build();
    let mut shell = Shell::open(0, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    h.click(accent_id(1));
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
    let mut shell = Shell::open(0, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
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
    let last = PAGES.len() - 1;
    let mut shell = Shell::open(last - 1, h.assets());
    h.session(&mut shell).settle().expect("the frames settle");
    let item = PAGES[last].item_id();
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
    assert_eq!(label(&shell), "App & windows");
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
    for (page, label) in Shell::page_labels().enumerate() {
        let mut shell = Shell::open(page, h.assets());
        h.session(&mut shell).settle().unwrap();
        let shot = h.session(&mut shell).shot(None).unwrap();
        let texels = shot.image().texels();
        let w = usize::try_from(shot.image().size().x).unwrap();
        assert_eq!(texels[0], palette.surround.to_srgba8(), "{label}");
        assert_eq!(texels[w - 1], palette.window_bg.to_srgba8(), "{label}");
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
const CENSUS: [(&str, [u32; 7]); 24] = [
    //                    draws  pipes  groups  scissors  viewports  vertex  index
    ("Controls",         [    6,     3,      2,        3,         1,      4,     2]),
    ("Colors",           [   10,     5,      9,        1,         3,      5,     2]),
    ("Tabs",             [    4,     3,      2,        1,         1,      4,     2]),
    ("Dock",             [    4,     3,      2,        1,         1,      4,     2]),
    ("Custom widget",    [    6,     3,      2,        3,         1,      4,     2]),
    ("Overlays",         [    9,     6,      6,        4,         3,      7,     3]),
    ("Text input",       [    5,     2,      2,        3,         1,      3,     1]),
    ("Focus & keyboard", [    4,     3,      2,        1,         1,      4,     2]),
    ("Sizing & spacing", [    6,     3,      2,        3,         1,      4,     2]),
    ("Containers",       [    5,     2,      2,        3,         1,      3,     1]),
    ("Text",             [    3,     2,      2,        1,         1,      3,     1]),
    ("Clip & transform", [    9,     3,      2,        6,         1,      4,     2]),
    ("Scroll & zoom",    [    4,     2,      2,        3,         1,      3,     1]),
    ("Shapes",           [    6,     4,      2,        3,         1,      3,     1]),
    ("Strokes",          [    6,     3,      2,        3,         1,      4,     2]),
    ("Gradients",        [    4,     3,      2,        1,         1,      3,     1]),
    ("Shadows",          [   15,    13,      2,        3,         1,      7,     1]),
    ("Materials",        [   18,    17,     26,        8,        13,     18,     7]),
    ("Effects",          [    7,     4,      3,        4,         2,      4,     1]),
    ("Icons",            [    3,     2,      2,        1,         1,      3,     1]),
    ("Images",           [    6,     5,      5,        1,         3,      5,     2]),
    ("Motion",           [   12,     9,      2,        5,         1,      9,     7]),
    ("GPU view",         [    4,     4,      4,        1,         3,      4,     1]),
    ("App & windows",    [    5,     2,      2,        3,         1,      3,     1]),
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
    for (page, label) in Shell::page_labels().enumerate() {
        h.resize(size);
        let mut shell = Shell::open(page, h.assets());
        h.session(&mut shell).settle().unwrap();
        h.resize(size + UVec2::new(2, 0));
        h.session(&mut shell).settle().unwrap();
        let counts = main_pass_counts(h.window());
        census.push((
            label,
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
