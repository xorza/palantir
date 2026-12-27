//! Patchbay: a patch of small signal nodes, wired by hand, and a monitor of what comes out.

mod board;
mod dial;
mod patch;

use palantir::glam::Vec2;
use palantir::{
    Align, Button, Configure, Panel, Rect, Scroll, Shape, ShortcutMods, SizeSpec, Sizing, Stroke,
    Text, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Gesture, PageKind, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::samples::part::Part;
use crate::samples::patchbay::board::Board;
use crate::samples::patchbay::dial::Dial;

pub(crate) const ENTRY: &Entry = &Entry {
    kind: PageKind::Sample,
    label: "Patchbay",
    blurb: "Signals wired by hand: pull a wire from port to port, turn a dial, right-click for more.",
    gestures: &[
        Gesture::Act("drag"),
        Gesture::Act("right-click"),
        Gesture::Wheel(ShortcutMods::CTRL),
    ],
    source: source!("src/samples/patchbay/mod.rs"),
    show,
};

#[derive(Debug, Default)]
struct Patchbay {
    board: Board,
    line: Vec<Vec2>,
}

fn show(ui: &mut Ui, app: &mut AppState, k: Kit) {
    app.with_page::<Patchbay, _>(|app, state| {
        Panel::vstack()
            .size(SizeSpec::FILL)
            .gap(M.space.lg)
            .show(ui, |ui| {
                Part::of(Page::Overlays, SizeSpec::FILL_W)
                    .show(ui, app, k, |ui, _| toolbar(ui, k, &state.board));
                Part::of(Page::Scroll, SizeSpec::FILL)
                    .inside()
                    .show(ui, app, k, |ui, app| {
                        Part::of(Page::Drag, SizeSpec::FILL).inside_foot().show(
                            ui,
                            app,
                            k,
                            |ui, _| view(ui, k, &mut state.board),
                        );
                    });
                monitor(ui, app, k, state);
            });
    });
}

fn toolbar(ui: &mut Ui, k: Kit, board: &Board) {
    Panel::hstack()
        .size(SizeSpec::FILL_W)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let viewport = ui.tracked_size(board::view_id());
            let add = Button::new().label("Add node ▾").show(ui);
            board.add_menu(ui, &add, viewport);
            Button::new().label("Show all").show(ui).on_click(ui, |_| {
                Action::page(|page: &mut Patchbay| page.board.settled = false)
            });
            let zoom = 100.0 * Scroll::zoom(ui, board::view_id());
            let zoom = fmt!(ui, "{zoom:.0}%");
            Text::new(zoom).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
}

fn view(ui: &mut Ui, k: Kit, board: &mut Board) {
    Panel::zstack()
        .size(SizeSpec::FILL)
        .chrome(k.t.card())
        .clip_rounded()
        .show(ui, |ui| board.show(ui, k));
}

const MONITOR_H: f32 = 132.0;
const LEVEL: f32 = 64.0;

/// What comes out of the patch, beside the dial of its level.
fn monitor(ui: &mut Ui, app: &mut AppState, k: Kit, state: &mut Patchbay) {
    Panel::hstack()
        .id_salt("monitor")
        .size((Sizing::FILL, Sizing::fixed(MONITOR_H)))
        .padding(M.space.lg)
        .gap(M.space.xl)
        .chrome(k.t.card())
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Part::of(Page::Strokes, SizeSpec::FILL)
                .inside()
                .show(ui, app, k, |ui, _| screen(ui, k, state));
            Part::of(Page::CustomWidget, SizeSpec::HUG)
                .small()
                .show(ui, app, k, |ui, _| level(ui, k, &state.board));
        });
}

fn screen(ui: &mut Ui, k: Kit, state: &mut Patchbay) {
    let id = WidgetId::from_hash("showcase::patchbay::screen");
    let size = ui.tracked_size(id);
    Panel::canvas().id(id).size(SizeSpec::FILL).show(ui, |ui| {
        let Some(size) = size else { return };
        let fine = Stroke::new(k.t.hairline, 1.0);
        for share in [0.0, 0.5, 1.0] {
            let y = share * size.h;
            ui.add_shape(Shape::line(Vec2::new(0.0, y), Vec2::new(size.w, y)), fine);
        }
        let area = Rect::new(0.0, 0.0, size.w, size.h);
        let stroke = Stroke::new(k.t.accent, 2.0);
        board::trace(ui, &mut state.line, state.board.out(), area, stroke);
    });
}

fn level(ui: &mut Ui, k: Kit, board: &Board) {
    let out = board.patch.out();
    Panel::vstack()
        .gap(M.space.xs)
        .child_align(Align::CENTER)
        .show(ui, |ui| {
            Dial::new(out.knob, LEVEL)
                .show(ui, k)
                .on_event(ui, |&knob| {
                    Action::page(move |page: &mut Patchbay| page.board.patch.out_mut().knob = knob)
                });
            let percent = 100.0 * out.knob;
            let level = fmt!(ui, "{} {percent:.0}%", out.kind.knob());
            Text::new(level).style(&k.t.caption()).show(ui);
        });
}
