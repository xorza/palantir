use std::collections::HashSet;

use palantir::glam::{UVec2, Vec2};
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{
    AgentWindow, ColorScheme, Harness, HarnessDepth, Key, Locator, PointerButton, Preference,
    Reduction, Scroll, Sense, Shortcut, ShortcutMods, TextShaper, UiPreferences, UserScale, Vsync,
    WidgetId,
};

use crate::app::{self, Action, Showcase};
use crate::look::{self, PREFERENCES};
use crate::pages::{self, HOME, PAGES};
use crate::style::ACCENTS;
use crate::{bar, rail};

fn mono(size: UVec2) -> Harness<Action> {
    Harness::builder(size)
        .shaper(TextShaper::mono())
        .actions()
        .build()
}

/// Run frames until the app has nothing left to show.
fn settle(h: &mut Harness<Action>, app: &mut Showcase) {
    h.session(app).settle().expect("the frames settle");
}

/// A query finds a page by its name or its sentence, whatever the case of its ASCII letters:
/// "WINDOW" finds App & windows, "MESH" Shapes by "mesh". The empty one finds all but Home.
#[test]
fn a_query_finds_pages_by_name_or_sentence() {
    let found =
        |query: &str| -> Vec<&str> { pages::found(query).map(|page| PAGES[page].name).collect() };
    let all: Vec<&str> = PAGES[HOME + 1..].iter().map(|page| page.name).collect();
    assert_eq!(found(""), all);
    assert_eq!(found("WINDOW"), ["App & windows"]);
    assert_eq!(found("MESH"), ["Shapes"]);
    assert_eq!(found("grad"), ["Gradients"]);
    assert_eq!(found("no such page"), Vec::<&str>::new());
}

/// Every page ends at the edge of the window at its least width, on both sides of the one where the
/// tiles of Home break into two lines, and in a wide one; and no two widgets of it share an id.
#[test]
fn every_page_fits_its_window() {
    for (page, name) in Showcase::page_names().enumerate() {
        for width in [1000, 1359, 1360, 1920] {
            let mut h = Harness::builder(UVec2::new(width, 800)).actions().build();
            let mut app = Showcase::open(page, h.assets());
            settle(&mut h, &mut app);
            let shown = h.layout_rect(app::PAGE_ID).expect("the page shows");
            assert_eq!(shown.max().x, width as f32, "{name} at {width}");
            assert_eq!(h.shown().explicit_id_collision_count(), 0, "{name}");
        }
    }
}

/// What a widget drew, as a test asks for it, is its part of what the whole frame paints: for each
/// widget of each page that drew something or can be found by name, the draws of the widgets under
/// it, in the same order.
#[test]
fn each_widget_lists_its_part_of_the_frame() {
    for (page, name) in Showcase::page_names().enumerate() {
        let mut h = mono(UVec2::new(1280, 900));
        let mut app = Showcase::open(page, h.assets());
        settle(&mut h, &mut app);
        let whole = h.drawn_whole();
        let mut seen = HashSet::new();
        let painters: Vec<WidgetId> = whole
            .iter()
            .map(|drawn| drawn.by)
            .filter(|by| seen.insert(*by))
            .collect();
        assert!(painters.len() > 20, "{name}: {} painters", painters.len());
        let named = h.widgets(None).into_iter().map(|widget| widget.id);
        for id in painters.iter().copied().chain(named) {
            let under: HashSet<WidgetId> = painters
                .iter()
                .copied()
                .filter(|painter| h.shown().is_within(*painter, id))
                .collect();
            let part = whole.iter().filter(|drawn| under.contains(&drawn.by));
            assert!(h.drawn(id).iter().eq(part), "{name}: {id:?}");
        }
    }
}

/// No page breaks at a value one of its controls reaches: each control of each page that takes a drag
/// is dragged from end to end, in steps of a tenth.
#[test]
fn each_control_takes_a_drag_from_end_to_end() {
    let mut dragged = 0;
    for page in 0..PAGES.len() {
        // High enough for the longest page, so no control is out of sight.
        let mut h = mono(UVec2::new(1280, 3600));
        let mut app = Showcase::open(page, h.assets());
        settle(&mut h, &mut app);
        let left = h.layout_rect(app::PAGE_ID).expect("the page shows").min.x;
        let controls: Vec<_> = h
            .widgets(None)
            .into_iter()
            .filter(|control| control.sense.contains(Sense::DRAG) && control.rect.min.x >= left)
            .map(|control| control.id)
            .collect();
        for control in controls {
            // Dragging one may have hidden another.
            let Some(rect) = h.rect(control) else {
                continue;
            };
            let at = |tenth: u8| {
                rect.min + (rect.max() - rect.min) * Vec2::new(f32::from(tenth) / 10.0, 0.5)
            };
            h.press(at(5), PointerButton::Left);
            for tenth in 0..=10 {
                h.hover(at(tenth));
                h.frame_app(&mut app);
            }
            h.release(PointerButton::Left);
            h.frame_app(&mut app);
            dragged += 1;
        }
    }
    assert!(dragged >= 50, "premise: {dragged} controls dragged");
}

/// Text grows as far as the window has room: 1000 by 640 is all of it at 100%, 1250 by 800 at 125%, a
/// px less only the step before, and 3000 by 1920 at the largest there is. At each the page ends at the
/// window's edge, and the last box of the Look sheet takes its click.
#[test]
fn text_grows_as_far_as_the_window_has_room() {
    for (size, percent) in [
        (UVec2::new(1000, 640), 100),
        (UVec2::new(1250, 799), 110),
        (UVec2::new(1250, 800), 125),
        (UVec2::new(3000, 1920), 300),
    ] {
        let mut h = mono(size);
        let mut app = Showcase::open(HOME, h.assets());
        settle(&mut h, &mut app);
        for _ in UserScale::LADDER {
            h.key(Shortcut::ctrl('='));
            settle(&mut h, &mut app);
        }
        let scale = app.window.user_scale;
        assert_eq!(scale.percent(), percent, "{size}");
        let edge = h.layout_rect(app::PAGE_ID).unwrap().max().x * scale.get();
        assert!((edge - size.x as f32).abs() < 1.0, "{size}: {edge}");
        h.click("Look");
        settle(&mut h, &mut app);
        assert_eq!(app.window.vsync, Vsync::On);
        h.click("Vsync");
        settle(&mut h, &mut app);
        assert_eq!(app.window.vsync, Vsync::Off, "{size}");
    }
}

/// Ctrl+K starts a search. Typing narrows the pages that Alt+↑ and Alt+↓ step through, which stop at
/// either end. Enter opens the first found, and Escape empties the search.
#[test]
fn the_keyboard_searches_and_steps_through_the_pages() {
    let mut h = mono(UVec2::new(1280, 800));
    let mut app = Showcase::open(pages::named("Controls"), h.assets());
    settle(&mut h, &mut app);
    let name = |app: &Showcase| PAGES[app.page].name;
    let alt = |key| Shortcut::new(ShortcutMods::ALT, key);

    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut app);
    assert_eq!(name(&app), "Colors");
    h.key(alt(Key::ArrowUp));
    h.key(alt(Key::ArrowUp));
    settle(&mut h, &mut app);
    assert_eq!(name(&app), "Controls", "nothing before the first page");

    h.key(Shortcut::ctrl('K'));
    settle(&mut h, &mut app);
    assert_eq!(h.window().focused(), Some(bar::SEARCH_ID));
    h.type_text("draw");
    h.key(Key::Enter);
    settle(&mut h, &mut app);
    assert_eq!(name(&app), "Effects", "Enter opens the first page found");
    let item = rail::item_id(app.page);
    assert_eq!(h.window().focused(), Some(item), "and focuses its item");
    h.key(alt(Key::ArrowDown));
    settle(&mut h, &mut app);
    assert_eq!(name(&app), "Icons", "the next found");
    for _ in 0..PAGES.len() {
        h.key(alt(Key::ArrowDown));
    }
    settle(&mut h, &mut app);
    assert_eq!(name(&app), "GPU view", "nothing past the last found");

    h.key(Shortcut::ctrl('K'));
    settle(&mut h, &mut app);
    assert_eq!(h.window().focused(), Some(bar::SEARCH_ID));
    assert_eq!(app.search, "", "a new search");
    h.type_text("grad");
    settle(&mut h, &mut app);
    assert_eq!(app.search, "grad");
    h.key(Key::Escape);
    settle(&mut h, &mut app);
    assert_eq!(app.search, "");
}

/// A page opened from the keyboard far down the rail scrolls its name into view: in a short window the
/// last one starts out of it, and after Alt+↓ steps onto it all 27 px of it show.
#[test]
fn a_page_opened_from_the_keyboard_scrolls_into_view() {
    let mut h = mono(UVec2::new(1280, 480));
    let last = PAGES.len() - 1;
    let mut app = Showcase::open(HOME, h.assets());
    settle(&mut h, &mut app);
    let shown = |h: &mut Harness<Action>| {
        let item = h.shown().response_for(rail::item_id(last));
        item.rect.map(|rect| rect.size.h)
    };
    assert_ne!(
        shown(&mut h),
        Some(27.0),
        "the last name starts out of view"
    );
    app.page = last - 1;
    h.key(Shortcut::new(ShortcutMods::ALT, Key::ArrowDown));
    settle(&mut h, &mut app);
    assert_eq!(app.page, last);
    assert!(Scroll::offset(h.window(), rail::LIST_ID).y > 0.0);
    assert_eq!(shown(&mut h), Some(27.0), "the whole name shows");
}

/// A page left with the code of a demo unfolded opens with it folded again.
#[test]
fn a_page_opens_with_its_code_folded() {
    let mut h = mono(UVec2::new(1280, 6000));
    let mut app = Showcase::open(pages::named("Controls"), h.assets());
    settle(&mut h, &mut app);
    let buttons = |h: &Harness<Action>| -> Vec<String> {
        let shown = h.widgets(Some("Show ")).into_iter();
        shown.map(|button| button.text).collect()
    };
    let folded = buttons(&h);
    assert!(folded[0].starts_with("Show all "), "{folded:?}");
    h.click(Locator::from(folded[0].as_str()).with_nth(0));
    settle(&mut h, &mut app);
    assert_eq!(buttons(&h)[0], "Show less");
    assert_eq!(buttons(&h)[1..], folded[1..]);
    for key in [Key::ArrowDown, Key::ArrowUp] {
        h.key(Shortcut::new(ShortcutMods::ALT, key));
        settle(&mut h, &mut app);
    }
    assert_eq!(PAGES[app.page].name, "Controls");
    assert_eq!(buttons(&h), folded);
}

/// Open the Look sheet over Home, which has none of the sheet's words.
fn look_sheet() -> (Harness<Action>, Showcase) {
    let mut h = mono(UVec2::new(1280, 800));
    let mut app = Showcase::open(HOME, h.assets());
    settle(&mut h, &mut app);
    h.click("Look");
    settle(&mut h, &mut app);
    (h, app)
}

/// The app opens on its own picks, and each row of the sheet sets only its own.
#[test]
fn a_pressed_segment_sets_its_rows_preference() {
    let (mut h, mut app) = look_sheet();
    assert_eq!(app.window.preferences, PREFERENCES, "the app's picks");
    let less = Preference::Fixed(Reduction::Reduced);
    let mut want = PREFERENCES;
    let mut click = |at: Locator, want: UiPreferences| {
        h.click(at);
        settle(&mut h, &mut app);
        assert_eq!(app.window.preferences, want);
    };
    want.color_scheme = Preference::Fixed(ColorScheme::Dark);
    click(Locator::from("Dark"), want);
    let row = |row| Locator::from("Less").with_nth(row);
    want.transparency = less;
    click(row(1), want);
    want.frame_rate = less;
    click(row(3), want);
    want.power = less;
    click(row(2), want);
    want.motion = less;
    click(row(0), want);
    want.motion = Preference::Fixed(Reduction::Unreduced);
    click(Locator::from("Full").with_nth(0), want);
}

/// A click on an accent builds the theme: the ring around the focus takes its color.
#[test]
fn a_picked_accent_reaches_the_theme() {
    let (mut h, mut app) = look_sheet();
    for accent in [1, 0] {
        h.click(look::accent_id(accent));
        settle(&mut h, &mut app);
        let color = ACCENTS[accent].color(h.window().color_scheme());
        assert_eq!(h.window().theme().focus_ring.color, color);
    }
}

/// The frame that takes the other scheme does not show it yet, and the frames settle on it.
#[test]
fn a_scheme_blends_in() {
    let (mut h, mut app) = look_sheet();
    for (label, scheme) in [
        ("Light", ColorScheme::Light),
        ("Dark", ColorScheme::Dark),
        ("Light", ColorScheme::Light),
    ] {
        if h.window().color_scheme() == scheme {
            continue;
        }
        h.click(label);
        // The click is delivered on one frame, and the next takes the scheme.
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        assert_eq!(h.window().color_scheme(), scheme);
        assert_ne!(h.window().shown_theme(), h.window().scheme_theme(scheme));
        settle(&mut h, &mut app);
        assert_eq!(h.window().shown_theme(), h.window().scheme_theme(scheme));
    }
}

/// Every page settles and draws in both schemes: the rail's corner is dark in the one and light in the
/// other.
#[test]
fn every_page_draws_in_both_schemes() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(480, 320))
        .depth(HarnessDepth::gpu(gpu.handles()))
        .actions()
        .build();
    for scheme in ColorScheme::ALL {
        h.set_system_color_scheme(Some(scheme));
        for (page, name) in Showcase::page_names().enumerate() {
            let mut app = Showcase::open(page, h.assets());
            settle(&mut h, &mut app);
            let shot = h.session(&mut app).screenshot(None).unwrap();
            let corner = shot.image().texels()[0].g;
            let (least, most) = match scheme {
                ColorScheme::Dark => (0x20, 0x40),
                ColorScheme::Light => (0xf0, 0xff),
            };
            assert!((least..=most).contains(&corner), "{name}: {corner:#x}");
        }
    }
}

/// Each page's census: draws, pipelines, bind groups, scissors, viewport pushes, vertex buffers and
/// index buffers.
#[rustfmt::skip]
const CENSUS: [(&str, [u32; 7]); 25] = [
    //                    draws  pipes  groups  scissors  viewports  vertex  index
    ("Home",              [   25,    24,     16,        8,         9,     17,     4]),
    ("Controls",          [   28,    27,      6,        4,         3,     17,     2]),
    ("Colors",            [   21,    15,     13,        4,         5,     13,     4]),
    ("Tabs",              [   17,    16,      6,        4,         3,     12,     4]),
    ("Dock",              [   17,    15,      9,        4,         5,     13,     4]),
    ("Custom widget",     [   22,    21,      6,        4,         3,     16,     4]),
    ("Overlays",          [   20,    19,     10,        5,         5,     15,     3]),
    ("Text input",        [   16,    15,      6,        4,         3,     11,     2]),
    ("Focus & keyboard",  [   17,    16,      6,        4,         3,     12,     4]),
    ("Sizing & spacing",  [   21,    20,      6,        4,         3,     14,     4]),
    ("Containers",        [   14,    13,      6,        4,         3,     11,     2]),
    ("Text",              [   14,    13,      6,        4,         3,     11,     2]),
    ("Clip & transform",  [   17,    15,      6,        6,         3,     11,     2]),
    ("Scroll & zoom",     [   18,    16,      6,        6,         3,     11,     2]),
    ("Shapes",            [   15,    14,      6,        4,         3,     11,     2]),
    ("Strokes",           [   17,    16,      6,        4,         3,     12,     4]),
    ("Gradients",         [   17,    16,      6,        4,         3,     11,     2]),
    ("Shadows",           [   18,    17,      6,        4,         3,     11,     2]),
    ("Materials",         [   20,    19,     10,        6,         5,     15,     3]),
    ("Effects",           [   15,    14,      7,        4,         5,     12,     2]),
    ("Icons",             [   17,    15,      6,        4,         3,     14,     2]),
    ("Images",            [   24,    23,      8,        4,         5,     17,     4]),
    ("Motion",            [   16,    15,      6,        4,         3,     11,     2]),
    ("GPU view",          [   15,    14,      8,        4,         5,     12,     2]),
    ("App & windows",     [   18,    17,      6,        4,         3,     13,     2]),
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
    for (page, name) in Showcase::page_names().enumerate() {
        h.resize(size);
        let mut app = Showcase::open(page, h.assets());
        settle(&mut h, &mut app);
        h.resize(size + UVec2::new(2, 0));
        settle(&mut h, &mut app);
        let counts = main_pass_counts(h.window());
        census.push((
            name,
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
