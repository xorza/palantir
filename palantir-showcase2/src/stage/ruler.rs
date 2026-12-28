//! Rulers a stage measures itself with: a bracket along a length, and the length.

use palantir::{
    Align, Axis, Block, Chrome, Configure, Panel, RgbaF32, SizeSpec, Sizing, Text, WidgetId, fmt,
};

use crate::action::Ui;
use crate::look::kit::Kit;
use crate::look::tokens::M;

/// How far a bracket's ends stand off its line.
const TICK: f32 = 6.0;

/// The width layout gives `of`, under a bracket that fills its parent's.
pub(crate) fn width(ui: &mut Ui, k: Kit, of: WidgetId) {
    let width = ui.tracked_size(of).map_or(0.0, |size| size.w);
    Panel::vstack()
        .id_salt(("ruler", of))
        .size(SizeSpec::FILL_W)
        .child_align(Align::TOP)
        .gap(M.space.xs)
        .show(ui, |ui| {
            bracket(ui, Axis::X, k.t.ink_dim, Sizing::FILL);
            let text = fmt!(ui, "{width:.0}");
            Text::new(text).style(&k.t.mono(k.t.ink)).show(ui);
        });
}

/// A bracket `length` along `axis`, its ends towards what it measures: up, or to the left.
pub(crate) fn bracket(ui: &mut Ui, axis: Axis, ink: RgbaF32, length: Sizing) {
    let line = Sizing::fixed(M.stroke.hairline);
    let end = Sizing::fixed(TICK);
    let (whole, tick, rule, align) = match axis {
        Axis::X => (
            SizeSpec::new(length, end),
            SizeSpec::new(line, end),
            SizeSpec::new(Sizing::FILL, line),
            Align::BOTTOM,
        ),
        Axis::Y => (
            SizeSpec::new(end, length),
            SizeSpec::new(end, line),
            SizeSpec::new(line, Sizing::FILL),
            Align::RIGHT,
        ),
    };
    let part = |salt: &'static str, size: SizeSpec| {
        Block::new()
            .id_salt(salt)
            .size(size)
            .chrome(Chrome::new(ink))
    };
    Panel::stack(axis)
        .id_salt("bracket")
        .size(whole)
        .show(ui, |ui| {
            part("start", tick).show(ui);
            part("rule", rule).align(align).show(ui);
            part("end", tick).show(ui);
        });
}
