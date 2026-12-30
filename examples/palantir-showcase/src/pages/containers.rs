//! Container drivers: stacks, Canvas, wrap stacks and Grid with fixed, fill, hug and clamped
//! tracks plus spanning.

use std::hash::Hash;
use std::num::NonZeroU16;

use palantir::{
    Align, Block, Border, Canvas, CanvasScope, Chrome, Configure, Grid, GridCell, GridScope,
    Justify, Panel, RgbaF32, SizeSpec, Sizing, Text, Track, WrapStack,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::demo_cell::DemoCell;
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    Section::new("Stacks")
        .apis(&[
            api!(Panel::hstack),
            api!(Panel::vstack),
            api!(Panel::zstack),
            api!(type Canvas),
        ])
        .show(ui, k, |ui| {
            scaffold::tiles(ui, |ui| {
                DemoCell::new("HStack — left to right").show(ui, k, |ui| {
                    Panel::hstack().gap(6.0).show(ui, |ui| {
                        for key in ["h-a", "h-b", "h-c"] {
                            sw(40.0, 40.0, k.swatch.teal).id_salt(key).show(ui);
                        }
                    });
                });
                DemoCell::new("VStack — top to bottom").show(ui, k, |ui| {
                    Panel::vstack().gap(6.0).show(ui, |ui| {
                        for key in ["v-a", "v-b", "v-c"] {
                            sw(60.0, 24.0, k.swatch.teal).id_salt(key).show(ui);
                        }
                    });
                });
                DemoCell::new("ZStack — stacked in record order").show(ui, k, |ui| {
                    Panel::zstack().child_align(Align::CENTER).show(ui, |ui| {
                        sw(96.0, 96.0, k.swatch.teal).id_salt("z-back").show(ui);
                        sw(56.0, 56.0, k.swatch.orange).id_salt("z-front").show(ui);
                    });
                });
                DemoCell::new("Canvas — positioned children").show(ui, k, |ui| {
                    Canvas::new().size(SizeSpec::FILL).show(ui, |ui, canvas| {
                        positioned(ui, canvas, "p1", (8.0, 8.0), k.swatch.teal);
                        positioned(ui, canvas, "p2", (64.0, 40.0), k.swatch.orange);
                        positioned(ui, canvas, "p3", (30.0, 88.0), k.swatch.lime);
                    });
                });
            });
        });

    Section::new("Wrapping flow")
        .apis(&[api!(Panel::wrap_hstack), api!(Panel::<WrapStack>::line_gap)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Children flow along the main axis and wrap when the next one would not fit. \
                 Narrow the box to wrap more; the gap spaces siblings in a line, and the line \
                 gap spaces the lines.",
            );
            let w = &app.pages.containers;
            Knob {
                label: "width",
                range: 120.0..=1000.0,
                step: 10.0,
                unit: " px",
            }
            .show(ui, k, w.width)
            .on_change(ui, |v| Action::set(|pages| &mut pages.containers.width, v));
            Knob {
                label: "gap",
                range: 0.0..=32.0,
                step: 2.0,
                unit: " px",
            }
            .show(ui, k, w.gap)
            .on_change(ui, |v| Action::set(|pages| &mut pages.containers.gap, v));
            Knob {
                label: "line gap",
                range: 0.0..=32.0,
                step: 2.0,
                unit: " px",
            }
            .show(ui, k, w.line_gap)
            .on_change(ui, |v| {
                Action::set(|pages| &mut pages.containers.line_gap, v)
            });
            Panel::vstack()
                .size((w.width, Sizing::HUG))
                .padding(M.space.lg)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    Panel::wrap_hstack()
                        .size(SizeSpec::FILL_W)
                        .gap(w.gap)
                        .line_gap(w.line_gap)
                        .show(ui, |ui| {
                            for (i, t) in TAGS.iter().enumerate() {
                                chip(ui, k, ("tag", i), t);
                            }
                        });
                });
        });

    Section::new("Wrap axis")
        .apis(&[api!(Panel::wrap_vstack)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A vertical wrap stack starts a new column. Justification applies to each \
                 line, not to the block of lines.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("WrapVStack — wraps into columns")
                    .size(200.0, 200.0)
                    .show(ui, k, |ui| {
                        Panel::wrap_vstack()
                            .size(SizeSpec::FILL_H)
                            .gap(6.0)
                            .line_gap(12.0)
                            .show(ui, |ui| {
                                for i in 0..12 {
                                    badge(ui, k, ("v", i), 70.0);
                                }
                            });
                    });
                DemoCell::new("WrapHStack — Justify::Center per line")
                    .size(200.0, 200.0)
                    .show(ui, k, |ui| {
                        Panel::wrap_hstack()
                            .size(SizeSpec::FILL_W)
                            .gap(10.0)
                            .line_gap(10.0)
                            .justify(Justify::Center)
                            .show(ui, |ui| {
                                for i in 0..7 {
                                    badge(ui, k, ("c", i), 52.0);
                                }
                            });
                    });
            });
        });

    Section::new("Grid")
        .apis(&[api!(type Track), api!(type GridCell)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Two-axis tracks — fixed, Fill, Hug and clamped — and cells that span. Resize \
                 the window to see the Fill tracks divide the room again.",
            );
            scaffold::tiles(ui, |ui| {
                // Three-column shell: fixed sidebar, flexible content, hugging right rail; the
                // header spans all three.
                DemoCell::new("app shell — fixed | fill | hug, header spans")
                    .size(280.0, 200.0)
                    .show(ui, k, |ui| {
                        Grid::new()
                            .cols(&[Track::fixed(80.0), Track::FILL, Track::HUG])
                            .rows(&[Track::fixed(32.0), Track::FILL])
                            .line_gap(8.0)
                            .gap(8.0)
                            .size(SizeSpec::FILL)
                            .show(ui, |ui, grid| {
                                GridTile::new(
                                    "header",
                                    GridCell::at(0, 0)
                                        .with_span(NonZeroU16::MIN, NonZeroU16::new(3).unwrap()),
                                    k.swatch.orange,
                                )
                                .show(ui, grid);
                                GridTile::new("nav", GridCell::at(1, 0), k.swatch.lime)
                                    .show(ui, grid);
                                GridTile::new("content", GridCell::at(1, 1), k.swatch.teal)
                                    .show(ui, grid);
                                GridTile::new("rail", GridCell::at(1, 2), k.swatch.violet)
                                    .size((56.0, Sizing::FILL))
                                    .show(ui, grid);
                            });
                    });
                // The left Fill is bounded [110, 160]; the right Fill absorbs the rest.
                DemoCell::new("clamped track — Fill min 110 max 160 | Fill")
                    .size(280.0, 200.0)
                    .show(ui, k, |ui| {
                        Grid::new()
                            .cols(&[
                                Track::fill(1.0).with_min(110.0).with_max(160.0),
                                Track::fill(2.0),
                            ])
                            .rows(&[Track::FILL])
                            .line_gap(8.0)
                            .gap(8.0)
                            .size(SizeSpec::FILL)
                            .show(ui, |ui, grid| {
                                GridTile::new("sidebar", GridCell::at(0, 0), k.swatch.teal)
                                    .show(ui, grid);
                                GridTile::new("main", GridCell::at(0, 1), k.swatch.violet)
                                    .show(ui, grid);
                            });
                    });
            });
        });
}

#[derive(Debug)]
pub(crate) struct WrapKnobs {
    width: f32,
    gap: f32,
    line_gap: f32,
}

impl Default for WrapKnobs {
    fn default() -> Self {
        Self {
            width: 480.0,
            gap: 8.0,
            line_gap: 8.0,
        }
    }
}

const TAGS: &[&str] = &[
    "rust",
    "wgpu",
    "layout",
    "intrinsic",
    "WrapHStack",
    "flexbox-ish",
    "grid",
    "tags",
    "demo",
    "hug",
    "fill",
    "fixed",
    "padding",
    "margin",
    "z-order",
    "sdf",
    "rounded",
    "stroke",
    "alpha",
    "linear",
];

fn sw(w: f32, h: f32, c: RgbaF32) -> Block {
    scaffold::swatch(c).size((w, h))
}

fn positioned(ui: &mut Ui, canvas: &mut CanvasScope, salt: &str, at: (f32, f32), c: RgbaF32) {
    canvas.at(ui, at, |ui| {
        Block::new()
            .id_salt(salt)
            .size(44.0)
            .chrome(Chrome::new(c))
            .show(ui)
    });
}

fn chip<H: Hash>(ui: &mut Ui, k: Kit, key: H, label: &'static str) {
    let a = k.swatch.teal;
    Panel::hstack()
        .id_salt(("chip-row", &key))
        .padding((10.0, 4.0))
        .chrome(
            Chrome::rounded(a.with_alpha(0.20), 10.0)
                .with_border(Border::new(a.with_alpha(0.45), 1.0)),
        )
        .show(ui, |ui| {
            Text::new(label)
                .id_salt(("chip-label", &key))
                .style(&k.t.body().with_font_size(12.0))
                .show(ui);
        });
}

fn badge<H: Hash>(ui: &mut Ui, k: Kit, key: H, w: f32) {
    scaffold::swatch(k.swatch.teal)
        .id_salt(("badge", &key))
        .size((w, 24.0))
        .show(ui);
}

#[derive(Debug)]
#[must_use]
struct GridTile {
    label: &'static str,
    cell: GridCell,
    size: Option<SizeSpec>,
    color: RgbaF32,
}

impl GridTile {
    const fn new(label: &'static str, cell: GridCell, color: RgbaF32) -> Self {
        Self {
            label,
            cell,
            size: None,
            color,
        }
    }

    /// A size of its own in place of the cell's.
    fn size(mut self, size: impl Into<SizeSpec>) -> Self {
        self.size = Some(size.into());
        self
    }

    #[track_caller]
    fn show(self, ui: &mut Ui, grid: &mut GridScope) {
        let mut tile = Panel::zstack()
            .auto_id()
            .padding(5.0)
            .chrome(scaffold::swatch_chrome(self.color));
        if let Some(size) = self.size {
            tile = tile.size(size);
        }
        grid.cell(ui, self.cell, |ui| {
            tile.show(ui, |ui| {
                Text::new(self.label)
                    .style(&scaffold::on_swatch_style().with_font_size(11.0))
                    .show(ui);
            })
        });
    }
}
