//! A `TextEdit` frame with real shaping: a settled single-line field, a settled
//! multiline one whose whole text is selected, so the selection geometry is
//! rebuilt every frame, and a multiline one that takes another size each frame.

use std::hint::black_box;

use criterion::Criterion;
use glam::{UVec2, Vec2};

use palantir_core::parts::TextPos;
use palantir_core::{Configure, Recording, WidgetId};
use palantir_host::Harness;
use palantir_render::bench::backends::Backend;
use palantir_render::bench::kind::{Kind, Scale};
use palantir_widgets::TextEdit;
use palantir_widgets::internals::TextEditState;

const SIZE: Vec2 = Vec2::new(480.0, 160.0);

fn editor_id() -> WidgetId {
    WidgetId::from_hash("text-edit-bench")
}

/// One bench case: the editor's mode and what is selected once it settles.
#[derive(Debug)]
struct Case {
    name: &'static str,
    text: &'static str,
    multiline: bool,
    selection: Selection,
}

#[derive(Clone, Copy, Debug)]
enum Selection {
    Nothing,
    All,
}

fn run_frame(h: &mut Harness, text: &str, case: &Case, size: Vec2) {
    black_box(h.frame(|ui| {
        TextEdit::new(text)
            .id(editor_id())
            .multiline(case.multiline)
            .size((size.x, size.y))
            .show(ui);
    }));
}

fn settled(text: &str, case: &Case) -> Harness {
    let mut h = Harness::new(UVec2::new(800, 300));
    for _ in 0..3 {
        run_frame(&mut h, text, case, SIZE);
    }
    match case.selection {
        Selection::Nothing => {}
        Selection::All => {
            h.ui_mut().set_focus(editor_id());
            h.ui_mut()
                .with_state::<TextEditState, _>(editor_id(), |_, state| {
                    state.edit.selection = Some(0);
                    state.edit.caret = TextPos::downstream(text.len());
                });
            run_frame(&mut h, text, case, SIZE);
            let lines = h
                .ui_mut()
                .with_state::<TextEditState, _>(editor_id(), |_, state| {
                    assert_eq!(state.edit.selection_range(), Some(0..text.len()));
                    state.selection_rects.len()
                });
            assert!(lines > 1, "{}: a selection of {lines} lines", case.name);
        }
    }
    h
}

/// `atomic/text_edit/cpu/<case>`: one frame of an editor with real shaping. A `resized` case adds
/// 10 px to one axis every other frame, the text fitting in both.
pub(crate) fn atomic(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "text_edit", Scale::Sample);
    let cases = [
        Case {
            name: "stable_single_line",
            text: "A stable single-line editor with enough text to exercise shaping.",
            multiline: false,
            selection: Selection::Nothing,
        },
        Case {
            name: "stable_multiline_selection",
            text: "First selected line with enough text to wrap across the editor.\n\
                   Second selected line keeps selection geometry in the shared probe.",
            multiline: true,
            selection: Selection::All,
        },
    ];
    for case in &cases {
        group.bench_function(Backend::Cpu.case(case.name), |bencher| {
            let text = String::from(case.text);
            let mut h = settled(&text, case);
            bencher.iter(|| run_frame(&mut h, &text, case, SIZE));
        });
    }
    let [_, multiline] = &cases;
    let case = &Case {
        selection: Selection::Nothing,
        ..*multiline
    };
    for (name, grown) in [
        ("resized_multiline_height", Vec2::new(0.0, 10.0)),
        ("resized_multiline_width", Vec2::new(10.0, 0.0)),
    ] {
        group.bench_function(Backend::Cpu.case(name), |bencher| {
            let mut h = settled(case.text, case);
            let mut size = SIZE;
            bencher.iter(|| {
                size = if size == SIZE { SIZE + grown } else { SIZE };
                run_frame(&mut h, case.text, case, size);
            });
        });
    }
    group.finish();
}
