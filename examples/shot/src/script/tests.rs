use std::num::NonZeroU32;
use std::time::Duration;

use palantir::glam::{UVec2, Vec2};
use palantir::{
    ColorScheme, Key, Locator, PlayStep, PointerButton, Rect, Shortcut, ShortcutMods, SystemScale,
    WheelDelta, ZoomFactor,
};

use crate::script::{Header, Instruction, ParseError, ParseErrorKind, Region, Script, StepKind};
use crate::shot_name::ShotName;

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
        ("\"Twin\"#2", text("Twin").with_nth(2)),
        ("10,20.5", Locator::point(point)),
        ("\"Twin\"#1+-3,4", text("Twin").with_nth(1).with_offset(by)),
        ("10,20.5+-3,4", Locator::point(point).with_offset(by)),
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
