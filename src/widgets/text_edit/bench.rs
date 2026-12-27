//! A settled `TextEdit` frame with real shaping: a single-line field, and a
//! multiline one whose whole text is selected, so the selection geometry is
//! rebuilt every frame.

use crate::bench::backends::Backend;
use crate::bench::kind::{Kind, Scale};
use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::Sizing;
use crate::text::text_pos::TextPos;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::text_edit::{TextEdit, TextEditState};
use criterion::Criterion;
use glam::UVec2;
use std::hint::black_box;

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

fn run_frame(h: &mut Harness, text: &mut String, case: &Case) {
    black_box(h.frame(|ui| {
        TextEdit::new(text)
            .id(editor_id())
            .multiline(case.multiline)
            .size((Sizing::fixed(480.0), Sizing::fixed(160.0)))
            .show(ui);
    }));
}

fn settled(text: &mut String, case: &Case) -> Harness {
    let mut h = Harness::new(UVec2::new(800, 300));
    for _ in 0..3 {
        run_frame(&mut h, text, case);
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
            run_frame(&mut h, text, case);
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

/// `atomic/text_edit/cpu/<case>`: one frame of a settled editor with real shaping.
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
            let mut text = String::from(case.text);
            let mut h = settled(&mut text, case);
            bencher.iter(|| run_frame(&mut h, &mut text, case));
        });
    }
    group.finish();
}
