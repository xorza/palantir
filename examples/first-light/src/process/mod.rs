//! Process: a patch of small signal nodes, wired by hand, and a monitor of what comes out.

pub(crate) mod board;
mod dial;
mod patch;

use palantir::glam::Vec2;
use palantir::{
    Align, Button, Canvas, ClipMode, Configure, Panel, Rect, Scroll, Shape, SizeSpec, Sizing,
    Stroke, Text, VAlign, WidgetId, fmt,
};

use crate::action::{Action, Ui};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::process::board::{Board, ProcessAction};
use crate::process::dial::Dial;

pub(crate) fn show(ui: &mut Ui, k: Kit, board: &Board) {
    toolbar(ui, k, board);
    view(ui, k, board);
    monitor(ui, k, board);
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
            Button::new()
                .label("Show all")
                .show(ui)
                .on_click(ui, |_| Action::Process(ProcessAction::ShowAll));
            let zoom = 100.0 * Scroll::zoom(ui, board::view_id());
            let zoom = fmt!(ui, "{zoom:.0}%");
            Text::new(zoom).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
}

fn view(ui: &mut Ui, k: Kit, board: &Board) {
    Panel::zstack()
        .size(SizeSpec::FILL)
        .chrome(k.t.card())
        .clip(ClipMode::Rounded)
        .show(ui, |ui| board.show(ui, k));
}

const MONITOR_H: f32 = 132.0;
const LEVEL: f32 = 64.0;

/// What comes out of the patch, beside the dial of its level.
fn monitor(ui: &mut Ui, k: Kit, board: &Board) {
    Panel::hstack()
        .id_salt("monitor")
        .size((Sizing::FILL, MONITOR_H))
        .padding(M.space.lg)
        .gap(M.space.xl)
        .chrome(k.t.card())
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            screen(ui, k, board);
            level(ui, k, board);
        });
}

fn screen(ui: &mut Ui, k: Kit, board: &Board) {
    let id = WidgetId::from_hash("first_light::process::screen");
    let size = ui.tracked_size(id);
    Canvas::new()
        .id(id)
        .size(SizeSpec::FILL)
        .show(ui, |canvas| {
            let Some(size) = size else { return };
            let fine = Stroke::new(k.t.hairline, 1.0);
            let ui = canvas.ui();
            for share in [0.0, 0.5, 1.0] {
                let y = share * size.h;
                ui.add_shape(Shape::line(Vec2::new(0.0, y), Vec2::new(size.w, y)), fine);
            }
            let area = Rect::new(0.0, 0.0, size.w, size.h);
            let stroke = Stroke::new(k.t.accent, 2.0);
            board::trace(ui, board.out(), area, stroke);
        });
}

fn level(ui: &mut Ui, k: Kit, board: &Board) {
    let out = board.patch.out();
    let id = out.id;
    Panel::vstack()
        .gap(M.space.xs)
        .child_align(Align::CENTER)
        .show(ui, |ui| {
            Dial::new(out.knob, LEVEL)
                .show(ui, k)
                .on_event(ui, move |knob| {
                    Action::Process(ProcessAction::Turn(id, knob))
                });
            let percent = 100.0 * out.knob;
            let level = fmt!(ui, "{} {percent:.0}%", out.kind.knob());
            Text::new(level).style(&k.t.caption()).show(ui);
        });
}
