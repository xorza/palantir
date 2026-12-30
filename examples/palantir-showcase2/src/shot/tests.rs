use std::num::NonZeroU32;
use std::path::PathBuf;
use std::time::Duration;
use std::{env, fs, process};

use palantir::glam::{UVec2, Vec2};
use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
use palantir::{
    AgentWindow, Button, ColorScheme, Configure, ErrorChain, Harness, HarnessDepth, Image, Key,
    Locator, Palette, PlayStep, PointerButton, Rect, Shortcut, ShortcutMods, SrgbaU8, SystemScale,
    WheelDelta, ZoomFactor,
};

use crate::error::RunError;
use crate::page::Page;
use crate::shell::Shell;
use crate::shot;
use crate::shot::report;
use crate::shot::report::{Legend, LegendEntry};
use crate::shot::script::{
    Header, Instruction, ParseError, ParseErrorKind, Region, Script, StepKind,
};
use crate::shot::shot_name::ShotName;
use crate::shot::{Folders, Mode, ShotError};

fn steps(text: &str) -> Vec<StepKind> {
    Script::parse(text)
        .unwrap_or_else(|error| panic!("{error}"))
        .steps
        .into_iter()
        .map(|step| step.kind)
        .collect()
}

fn error(text: &str) -> ParseError {
    Script::parse(text).expect_err("the script is refused")
}

fn text(text: &str) -> Locator {
    Locator::text(text.to_owned())
}

/// The header takes each setting, the default naming the rest; a comment and a blank line are
/// skipped.
#[test]
fn the_header_sets_the_window() {
    let script = Script::parse(
        "// a comment\n\nsize 800x600\nscale 1.5\npage \"overlays\"\nmax-side 1024\nscheme light\n",
    )
    .unwrap();
    assert_eq!(
        script.header,
        Header {
            size: UVec2::new(800, 600),
            scale: SystemScale::new(1.5).unwrap(),
            page: Some("overlays".to_owned()),
            max_side: NonZeroU32::new(1024).unwrap(),
            scheme: Some(ColorScheme::Light),
        }
    );
    assert!(script.steps.is_empty());
    assert_eq!(Script::parse("").unwrap().header, Header::default());
}

/// Each locator form: text, text with an index, a point, and either moved by an offset; a text
/// with the escapes a report writes.
#[test]
fn locators_read_each_form() {
    let point = Vec2::new(10.0, 20.5);
    let by = Vec2::new(-3.0, 4.0);
    for (word, want) in [
        ("\"Open popup\"", text("Open popup")),
        ("\"Twin\"#2", text("Twin").nth(2)),
        ("10,20.5", Locator::point(point)),
        ("\"Twin\"#1+-3,4", text("Twin").nth(1).offset(by)),
        ("10,20.5+-3,4", Locator::point(point).offset(by)),
        ("\"say \\\"hi\\\"\"", text("say \"hi\"")),
    ] {
        assert_eq!(
            steps(&format!("hover {word}")),
            [StepKind::Act(PlayStep::Hover(want))],
            "{word}"
        );
    }
    // A label as a report quotes it, through `Debug`, reads back whole.
    for label in [
        "two\nlines",
        "a\ttab",
        "a bell\u{7}",
        "back\\slash \"quoted\"",
    ] {
        assert_eq!(
            steps(&format!("hover {label:?}")),
            [StepKind::Act(PlayStep::Hover(text(label)))],
            "{label:?}"
        );
    }
}

/// Each action and read, with their options.
#[test]
fn each_instruction_reads_its_words() {
    let at = || text("A");
    let script = "click \"A\"\n\
                  click \"A\" button right mods ctrl+shift\n\
                  double-click \"A\"\n\
                  drag \"A\" to 5,6 mods alt\n\
                  scroll-pixels \"A\" 0,-40\n\
                  scroll-lines \"A\" 0,-3\n\
                  pinch \"A\" 1.25\n\
                  key ctrl+z\n\
                  type \"hello world\"\n\
                  wait 300ms\n\
                  wait 60s\n\
                  shot \"whole window\"\n\
                  shot part region 1,2,30,40 zoom 4\n\
                  shot item region \"A\"\n\
                  probe 3,4\n\
                  widgets\n\
                  widgets \"Save as\"\n";
    assert_eq!(
        steps(script),
        [
            StepKind::Act(PlayStep::click("A")),
            StepKind::Act(PlayStep::Click {
                at: at(),
                button: PointerButton::Right,
                mods: ShortcutMods::CTRL | ShortcutMods::SHIFT,
            }),
            StepKind::Act(PlayStep::DoubleClick(at())),
            StepKind::Act(PlayStep::Drag {
                from: at(),
                to: Locator::point(Vec2::new(5.0, 6.0)),
                button: PointerButton::Left,
                mods: ShortcutMods::ALT,
                steps: PlayStep::DRAG_STEPS,
            }),
            StepKind::Act(PlayStep::Scroll {
                at: at(),
                delta: WheelDelta::pixels(Vec2::new(0.0, -40.0)),
            }),
            StepKind::Act(PlayStep::Scroll {
                at: at(),
                delta: WheelDelta::notches(Vec2::new(0.0, -3.0)),
            }),
            StepKind::Act(PlayStep::Pinch {
                at: at(),
                factor: ZoomFactor::new(1.25).unwrap(),
            }),
            StepKind::Act(PlayStep::Key(Shortcut::ctrl('z'))),
            StepKind::Act(PlayStep::Type("hello world".to_owned())),
            StepKind::Act(PlayStep::Wait(Duration::from_millis(300))),
            StepKind::Act(PlayStep::Wait(Duration::from_secs(60))),
            StepKind::Shot {
                name: ShotName::checked("whole window").unwrap(),
                region: None,
                zoom: NonZeroU32::MIN,
            },
            StepKind::Shot {
                name: ShotName::checked("part").unwrap(),
                region: Some(Region::Rect(Rect::new(1.0, 2.0, 30.0, 40.0))),
                zoom: NonZeroU32::new(4).unwrap(),
            },
            StepKind::Shot {
                name: ShotName::checked("item").unwrap(),
                region: Some(Region::At(at())),
                zoom: NonZeroU32::MIN,
            },
            StepKind::Probe(Vec2::new(3.0, 4.0)),
            StepKind::Widgets(None),
            StepKind::Widgets(Some("Save as".to_owned())),
        ]
    );
    assert_eq!(
        steps("key enter"),
        [StepKind::Act(PlayStep::Key(Shortcut::key(Key::Enter)))]
    );
}

#[test]
fn each_refusal_names_its_line() {
    let bad_name = |found: &str| ParseErrorKind::Bad {
        expected: "a shot name of letters, digits, spaces, `-` and `_`",
        found: found.to_owned(),
    };
    for (script, line, kind) in [
        ("jump 1,2", 1, ParseErrorKind::Unknown("jump".to_owned())),
        (
            "\nclick \"A\"\nsize 10x10",
            3,
            ParseErrorKind::LateHeader("size".to_owned()),
        ),
        (
            "click",
            1,
            ParseErrorKind::Missing("a place: \"text\", \"text\"#2 or x,y, with +dx,dy to move it"),
        ),
        (
            "size 0x10",
            1,
            ParseErrorKind::Bad {
                expected: "a size WxH in physical pixels",
                found: "0x10".to_owned(),
            },
        ),
        ("hover 1,2 now", 1, ParseErrorKind::Extra("now".to_owned())),
        (
            "click \"A\" button left button right",
            1,
            ParseErrorKind::Extra("button".to_owned()),
        ),
        (
            "click \"A\" mods ctrl button left mods shift",
            1,
            ParseErrorKind::Extra("mods".to_owned()),
        ),
        (
            "shot a zoom 2 region 1,2,3,4 zoom 3",
            1,
            ParseErrorKind::Extra("zoom".to_owned()),
        ),
        (
            "shot a region 1,2,3,4 region 1,2,3,4",
            1,
            ParseErrorKind::Extra("region".to_owned()),
        ),
        ("type \"open", 1, ParseErrorKind::OpenQuote),
        (
            "key ctrl+banana",
            1,
            ParseErrorKind::Bad {
                expected: "a key, as ctrl+z or enter",
                found: "ctrl+banana".to_owned(),
            },
        ),
        (
            "click \"A\" button side",
            1,
            ParseErrorKind::Bad {
                expected: "left, right or middle",
                found: "side".to_owned(),
            },
        ),
        (
            "shot a zoom 0",
            1,
            ParseErrorKind::Bad {
                expected: "a zoom of 1 or more",
                found: "0".to_owned(),
            },
        ),
        (
            "scale 0",
            1,
            ParseErrorKind::Bad {
                expected: "a scale of 2e-4 or more",
                found: "0".to_owned(),
            },
        ),
        (
            "wait soon",
            1,
            ParseErrorKind::Bad {
                expected: "a time of 60s at most, as 300ms or 2s",
                found: "soon".to_owned(),
            },
        ),
        (
            "wait 61s",
            1,
            ParseErrorKind::Bad {
                expected: "a time of 60s at most, as 300ms or 2s",
                found: "61s".to_owned(),
            },
        ),
        (
            "shot view\nshot View",
            2,
            ParseErrorKind::DuplicateShot {
                name: ShotName::checked("View").unwrap(),
                first: 1,
            },
        ),
        ("shot ../x", 1, bad_name("../x")),
        ("shot a.diff", 1, bad_name("a.diff")),
        ("shot \"\"", 1, bad_name("\"\"")),
        (
            "wait 1e300s",
            1,
            ParseErrorKind::Bad {
                expected: "a time of 60s at most, as 300ms or 2s",
                found: "1e300s".to_owned(),
            },
        ),
        (
            "wait -1s",
            1,
            ParseErrorKind::Bad {
                expected: "a time of 60s at most, as 300ms or 2s",
                found: "-1s".to_owned(),
            },
        ),
        (
            "scheme dusk",
            1,
            ParseErrorKind::Bad {
                expected: "`light` or `dark`",
                found: "dusk".to_owned(),
            },
        ),
    ] {
        assert_eq!(error(script), ParseError { line, kind }, "{script:?}");
    }
    assert_eq!(
        error("jump").to_string(),
        "line 1: unknown instruction `jump`; expected size, scale, page, max-side, scheme, click, \
         double-click, hover, drag, scroll-pixels, scroll-lines, pinch, key, type, wait, shot, \
         probe or widgets"
    );
    // Each instruction reads back from its word, the header's five first.
    for instruction in Instruction::ALL {
        assert_eq!(instruction.word().parse::<Instruction>(), Ok(instruction));
    }
    let headers: Vec<bool> = Instruction::ALL.map(Instruction::is_header).to_vec();
    assert_eq!(headers, [vec![true; 5], vec![false; 13]].concat());
}

/// A folder of its own under the system's temporary one, removed when it drops.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = env::temp_dir().join(format!("palantir-shot-{name}-{}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

/// Pictures into `out`, compared with the ones in `earlier`.
fn against<'a>(out: &'a Scratch, earlier: &'a Scratch) -> Folders<'a> {
    Folders {
        out: &out.0,
        against: Some(&earlier.0),
    }
}

/// Pictures into `scratch`, compared with none.
fn folders(scratch: &Scratch) -> Folders<'_> {
    Folders {
        out: &scratch.0,
        against: None,
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// A script that opens the overlays page, opens the popup and shoots writes a PNG of the window's
/// physical size, 1000 × 680 at scale 1, whose legend lists the popup's items; an unknown page and
/// a failed step are refused, the step by its line.
#[test]
fn a_script_shoots_the_open_popup() {
    let gpu = headless_test_gpu();
    let scratch = Scratch::new("popup");
    let script = Script::parse(
        "size 1000x680\npage \"OVERLAYS\"\nclick \"Edit ▾\"\nshot popup\nprobe 1,1\n",
    )
    .unwrap();
    let mut report = Vec::new();
    shot::play(gpu.handles(), &script, folders(&scratch), &mut report).unwrap();
    let report = String::from_utf8(report).unwrap();
    let path = scratch.0.join("popup.png");
    let png = Image::from_png(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(png.size(), UVec2::new(1000, 680));
    let head = format!(
        "shot {} 1000x680 region 0,0,1000,680 scale 1",
        path.display()
    );
    assert!(report.starts_with(&head), "{report}");
    for item in ["Copy", "Cut", "Paste"] {
        assert!(report.contains(&format!("  \"{item} ")), "{item}: {report}");
    }
    // The rail's surround fills the corner.
    let SrgbaU8 { r, g, b, a } = Palette::DARK.surround.to_srgba8();
    let probed = format!("\nprobe 1,1 #{r:02x}{g:02x}{b:02x}{a:02x}\n");
    assert!(report.ends_with(&probed), "{report}");

    let unknown = Script::parse("page \"nowhere\"").unwrap();
    let refused = shot::play(gpu.handles(), &unknown, folders(&scratch), &mut Vec::new());
    assert!(matches!(refused, Err(ShotError::Page(_))));
    assert!(
        refused.unwrap_err().to_string().contains("\"Overlays\""),
        "an unknown page lists the pages"
    );

    // A failed line names itself, and the chain prints why under it once.
    let missing = Script::parse("size 640x400\nclick \"Nothing here\"").unwrap();
    let refused =
        shot::play(gpu.handles(), &missing, folders(&scratch), &mut Vec::new()).unwrap_err();
    let ShotError::Play { line: 2, source } = &refused else {
        panic!("{refused:?}");
    };
    let why = source.to_string();
    assert_eq!(
        ErrorChain(&RunError::from(refused)).to_string(),
        format!("line 2 failed\ncaused by: {why}")
    );
}

/// A region of 50 × 10 at zoom 2 is 100 × 20, which a largest side of 100 takes; at zoom 3 its 150
/// is refused by its line. A window past the device's largest texture is refused before it opens.
#[test]
fn a_picture_past_the_largest_side_is_refused() {
    let gpu = headless_test_gpu();
    let scratch = Scratch::new("large");
    let play = |text: &str| {
        let script = Script::parse(text).unwrap();
        shot::play(gpu.handles(), &script, folders(&scratch), &mut Vec::new())
    };
    let zoomed = |zoom: u32| {
        play(&format!(
            "size 480x200\nmax-side 100\nshot part region 10,10,50,10 zoom {zoom}\n"
        ))
    };
    zoomed(2).unwrap();
    let png = Image::from_png(&fs::read(scratch.0.join("part.png")).unwrap()).unwrap();
    assert_eq!(png.size(), UVec2::new(100, 20));
    let refused = zoomed(3).unwrap_err();
    assert!(
        matches!(
            refused,
            ShotError::TooLarge {
                line: 3,
                side: 150,
                max_side: 100
            }
        ),
        "{refused:?}"
    );

    let side_max = gpu.handles().max_texture_dimension();
    let past = side_max.get() + 1;
    let refused = play(&format!("size 10x{past}\n")).unwrap_err();
    assert!(
        matches!(refused, ShotError::WindowTooLarge { size, side_max: held }
            if size == UVec2::new(10, past) && held == side_max),
        "{refused:?}"
    );
}

/// A text of 65 characters is whole in a widget list, where a script takes its locators from, and
/// cut to 48 in a legend.
#[test]
fn a_widget_list_holds_whole_texts() {
    let text = "x".repeat(65);
    let mut h = Harness::builder(UVec2::new(800, 100)).build();
    h.frame(|ui| {
        Button::new().id_salt("long").label(&text).show(ui);
    });
    let mut listed = Vec::new();
    h.shown().inspect(&mut listed);
    let mut out = Vec::new();
    report::widgets(&mut out, &listed).unwrap();
    let list = String::from_utf8(out).unwrap();
    assert!(
        list.starts_with(&format!("widgets 1\n  \"{text}\" ")),
        "{list}"
    );

    let legend = Legend {
        entries: vec![LegendEntry {
            text,
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        }],
        omitted: 0,
    };
    let mut out = Vec::new();
    report::legend(&mut out, &legend).unwrap();
    let cut = "x".repeat(48);
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!("  \"{cut}\"… 0,0,10,10\n")
    );
}

/// A script shot twice against itself reports the same picture; shot again on another page it
/// reports the pixels that moved and writes the marked difference beside the picture. A run into
/// the folder it compares with, by any name, is refused with the earlier picture untouched.
#[test]
fn a_shot_compares_with_an_earlier_run() {
    let gpu = headless_test_gpu();
    let first = Scratch::new("first");
    let second = Scratch::new("second");
    let script =
        |page: &str| Script::parse(&format!("size 480x200\npage \"{page}\"\nshot view\n")).unwrap();
    shot::play(
        gpu.handles(),
        &script("settings"),
        folders(&first),
        &mut Vec::new(),
    )
    .unwrap();

    let mut report = Vec::new();
    shot::play(
        gpu.handles(),
        &script("settings"),
        against(&second, &first),
        &mut report,
    )
    .unwrap();
    let report = String::from_utf8(report).unwrap();
    let earlier = first.0.join("view.png");
    assert!(
        report.contains(&format!("  against {}: the same", earlier.display())),
        "{report}"
    );
    assert!(!second.0.join("view.diff.png").exists());

    let mut report = Vec::new();
    shot::play(
        gpu.handles(),
        &script("color"),
        against(&second, &first),
        &mut report,
    )
    .unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains("pixels differ, by at most"), "{report}");
    assert!(second.0.join("view.diff.png").exists());

    // The same picture again leaves no difference of the run before.
    shot::play(
        gpu.handles(),
        &script("settings"),
        against(&second, &first),
        &mut Vec::new(),
    )
    .unwrap();
    assert!(!second.0.join("view.diff.png").exists());

    let mut report = Vec::new();
    let other = Script::parse("size 160x100\nshot view\n").unwrap();
    shot::play(gpu.handles(), &other, against(&second, &first), &mut report).unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains(": 480x200, another size"), "{report}");
    let mut report = Vec::new();
    let unseen = Script::parse("size 160x100\nshot unseen\n").unwrap();
    shot::play(
        gpu.handles(),
        &unseen,
        against(&second, &first),
        &mut report,
    )
    .unwrap();
    assert!(String::from_utf8(report).unwrap().contains(": missing"));

    let kept = fs::read(&earlier).unwrap();
    let respelled = second.0.join("..").join(first.0.file_name().unwrap());
    for out in [&first.0, &respelled] {
        let refused = shot::play(
            gpu.handles(),
            &script("color"),
            Folders {
                out,
                against: Some(&first.0),
            },
            &mut Vec::new(),
        )
        .unwrap_err();
        assert!(
            matches!(&refused, ShotError::SameFolder(path) if path == out),
            "{refused:?}"
        );
    }
    assert!(fs::read(&earlier).unwrap() == kept, "the earlier picture");
    let absent = Folders {
        out: &second.0,
        against: Some(&first.0.join("absent")),
    };
    shot::play(gpu.handles(), &unseen, absent, &mut Vec::new()).unwrap();

    // An earlier picture that is not a PNG is a read failure that names it, not a missing one
    // or a failed write.
    let broken = first.0.join("broken.png");
    fs::write(&broken, b"not a png").unwrap();
    let broken_script = Script::parse("size 160x100\nshot broken\n").unwrap();
    let refused = shot::play(
        gpu.handles(),
        &broken_script,
        against(&second, &first),
        &mut Vec::new(),
    )
    .unwrap_err();
    assert!(
        matches!(&refused, ShotError::Read { path, .. } if *path == broken),
        "{refused:?}"
    );
}

/// The window opens on the first page, or on the one `--page` names, ignoring case; a page no
/// page has and a flag with no page are refused before any window opens.
#[test]
fn page_opens_the_window_on_a_page() {
    let mode = |args: &[&str]| Mode::of(args.iter().map(|&arg| arg.to_owned()));
    assert!(matches!(mode(&[]), Ok(Mode::Window { page: Page::Home })));
    assert!(matches!(
        mode(&["--page", "OVERLAYS"]),
        Ok(Mode::Window {
            page: Page::Overlays
        })
    ));
    let unknown = mode(&["--page", "nowhere"]).expect_err("no such page");
    assert!(matches!(unknown, RunError::UnknownPage(_)), "{unknown:?}");
    assert!(
        unknown.to_string().starts_with("no page \"nowhere\""),
        "{unknown}"
    );
    assert!(
        matches!(mode(&["--page"]), Err(RunError::Usage)),
        "no page named"
    );
    assert!(
        matches!(mode(&["--page", "tabs", "more"]), Err(RunError::Usage)),
        "one page"
    );
    assert!(matches!(mode(&["--frobnicate"]), Err(RunError::Usage)));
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
