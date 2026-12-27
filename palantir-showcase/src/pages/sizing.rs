//! Layout mechanics: Sizing, child alignment with per-child override, Justify, padding/margin,
//! gap, Visibility. The chips are demo content.

#![expect(
    clippy::cast_sign_loss,
    reason = "the showcase casts non-negative sizes, ids and color channels"
)]

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::Col;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;
use palantir::{
    Align, Block, ComboBox, Configure, HAlign, Justify, Panel, RgbaF32, SizeSpec, Sizing, Spacing,
    Text, VAlign, Visibility,
};

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    playground(ui, k, app);
    scaffold::cols(ui, |ui, col| match col {
        Col::Left => {
            sizing(ui, k);
            justify(ui, k);
            visibility(ui, k);
        }
        Col::Right => {
            alignment(ui, k);
            spacing(ui, k);
            gap(ui, k);
        }
    });
}

fn sizing(ui: &mut Ui, k: Kit) {
    Section::new("Sizing")
        .apis(&[api!(Sizing::fixed), api!(Sizing::HUG), api!(Sizing::fill)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Fixed takes exact pixels, Hug takes its content's size — here only padding \
                 of 20 and 40 — and Fill shares the leftover by weight, 1 : 2 : 1.",
            );
            scaffold::row(ui, |ui| {
                for (i, w) in [50.0, 100.0, 200.0].into_iter().enumerate() {
                    scaffold::swatch(k.swatch.orange)
                        .id_salt(("fx", i))
                        .size((Sizing::fixed(w), Sizing::fixed(32.0)))
                        .show(ui);
                }
            });
            scaffold::row(ui, |ui| {
                for (i, pad) in [20.0, 40.0].into_iter().enumerate() {
                    Block::new()
                        .id_salt(i)
                        .size((Sizing::HUG, Sizing::fixed(32.0)))
                        .padding((pad, 0.0, pad, 0.0))
                        .chrome(scaffold::swatch_chrome(k.swatch.lime))
                        .show(ui);
                }
            });
            scaffold::row(ui, |ui| {
                for (i, weight) in [1.0, 2.0, 1.0].into_iter().enumerate() {
                    scaffold::swatch(k.swatch.teal)
                        .id_salt(("fill", i))
                        .size((Sizing::fill(weight), Sizing::fixed(32.0)))
                        .show(ui);
                }
            });
        });
}

fn justify(ui: &mut Ui, k: Kit) {
    Section::new("Justify")
        .apis(&[api!(Panel::justify)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Where a stack puts its leftover room along its axis: Start, Center, End, \
                 SpaceBetween and SpaceAround, top to bottom.",
            );
            for (id, j) in [
                ("j-start", Justify::Start),
                ("j-center", Justify::Center),
                ("j-end", Justify::End),
                ("j-between", Justify::SpaceBetween),
                ("j-around", Justify::SpaceAround),
            ] {
                Panel::hstack()
                    .id_salt(id)
                    .size((Sizing::FILL, Sizing::fixed(32.0)))
                    .padding((6.0, 4.0, 6.0, 4.0))
                    .justify(j)
                    .chrome(k.t.card())
                    .show(ui, |ui| {
                        for i in 0..3 {
                            scaffold::swatch(k.swatch.teal)
                                .id_salt((id, i))
                                .size((Sizing::fixed(36.0), Sizing::fixed(22.0)))
                                .show(ui);
                        }
                    });
            }
        });
}

fn visibility(ui: &mut Ui, k: Kit) {
    Section::new("Visibility")
        .apis(&[api!(Block::visibility)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The orange chip is Visible, then Hidden — it keeps its slot — then \
                 Collapsed, which gives the slot up.",
            );
            for (id, vis) in [
                ("v-visible", Visibility::Visible),
                ("v-hidden", Visibility::Hidden),
                ("v-collapsed", Visibility::Collapsed),
            ] {
                Panel::hstack()
                    .id_salt(id)
                    .size((Sizing::FILL, Sizing::fixed(44.0)))
                    .padding(6.0)
                    .gap(12.0)
                    .chrome(k.t.card())
                    .show(ui, |ui| {
                        for (key, c, v) in [
                            ("a", k.swatch.teal, Visibility::Visible),
                            ("mid", k.swatch.orange, vis),
                            ("c", k.swatch.lime, Visibility::Visible),
                        ] {
                            Block::new()
                                .id_salt((id, key))
                                .size((Sizing::fixed(70.0), Sizing::fixed(28.0)))
                                .visibility(v)
                                .chrome(scaffold::swatch_chrome(c))
                                .show(ui);
                        }
                    });
            }
        });
}

fn alignment(ui: &mut Ui, k: Kit) {
    Section::new("Alignment")
        .apis(&[
            api!(Panel::child_align as fn(Panel, Align) -> Panel),
            api!(Block::align as fn(Block, Align) -> Block),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "child_align places a container's children across its axis: centered in the \
                 row, right in the column. The orange chip overrides it with its own align.",
            );
            Panel::hstack()
                .size((Sizing::FILL, Sizing::fixed(96.0)))
                .gap(8.0)
                .padding(8.0)
                .child_align(VAlign::Center)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    aligned_chip(k.swatch.teal, Align::default())
                        .id_salt("a")
                        .show(ui);
                    aligned_chip(k.swatch.teal, Align::default())
                        .id_salt("b")
                        .show(ui);
                    aligned_chip(k.swatch.orange, Align::from(VAlign::Bottom))
                        .id_salt("c-self-bot")
                        .show(ui);
                    aligned_chip(k.swatch.teal, Align::default())
                        .id_salt("d")
                        .show(ui);
                });
            Panel::vstack()
                .size((Sizing::FILL, Sizing::fixed(110.0)))
                .gap(8.0)
                .padding(8.0)
                .child_align(HAlign::Right)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    aligned_chip(k.swatch.teal, Align::default())
                        .id_salt("a-vs")
                        .show(ui);
                    aligned_chip(k.swatch.orange, Align::from(HAlign::Left))
                        .id_salt("b-self-left")
                        .show(ui);
                    aligned_chip(k.swatch.teal, Align::default())
                        .id_salt("c-vs")
                        .show(ui);
                });
        });
}

fn spacing(ui: &mut Ui, k: Kit) {
    Section::new("Padding and margin")
        .apis(&[api!(type Spacing)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Padding reserves room inside the parent, a margin shrinks the child's slot, \
                 and a negative margin overlaps the neighbor.",
            );
            Panel::hstack()
                .size((Sizing::FILL, Sizing::fixed(60.0)))
                .padding(20.0)
                .gap(8.0)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    for i in 0..3 {
                        scaffold::swatch(k.swatch.teal)
                            .id_salt(("p", i))
                            .size((Sizing::fixed(40.0), Sizing::FILL))
                            .show(ui);
                    }
                });
            Panel::hstack()
                .size((Sizing::FILL, Sizing::fixed(60.0)))
                .gap(8.0)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    Block::new()
                        .size((Sizing::fixed(60.0), Sizing::fixed(40.0)))
                        .margin(8.0)
                        .chrome(scaffold::swatch_chrome(k.swatch.teal))
                        .show(ui);
                    Block::new()
                        .size((Sizing::fixed(60.0), Sizing::fixed(40.0)))
                        .margin((16.0, 16.0, 0.0, 0.0))
                        .chrome(scaffold::swatch_chrome(k.swatch.teal))
                        .show(ui);
                });
            // The orange box's left margin pulls it back 30 px so the two overlap.
            Panel::hstack()
                .size((Sizing::FILL, Sizing::fixed(60.0)))
                .padding(8.0)
                .chrome(k.t.card())
                .show(ui, |ui| {
                    scaffold::swatch(k.swatch.teal)
                        .id_salt(("neg", "a"))
                        .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                        .show(ui);
                    Block::new()
                        .size((Sizing::fixed(80.0), Sizing::fixed(40.0)))
                        .margin((-30.0, 0.0, 0.0, 0.0))
                        .chrome(scaffold::swatch_chrome(k.swatch.orange))
                        .show(ui);
                });
        });
}

fn gap(ui: &mut Ui, k: Kit) {
    Section::new("Gap")
        .apis(&[api!(Panel::gap)])
        .show(ui, k, |ui| {
            scaffold::note(ui, k, "0, 8 and 24 px between siblings.");
            for g in [0.0, 8.0, 24.0] {
                Panel::hstack()
                    .id_salt(("gap", g as u32))
                    .size((Sizing::FILL, Sizing::fixed(40.0)))
                    .padding(6.0)
                    .gap(g)
                    .chrome(k.t.card())
                    .show(ui, |ui| {
                        for i in 0..5 {
                            scaffold::swatch(k.swatch.teal)
                                .id_salt(("gap-tile", g as u32, i))
                                .size((Sizing::fixed(32.0), Sizing::fixed(24.0)))
                                .show(ui);
                        }
                    });
            }
        });
}

fn aligned_chip(c: RgbaF32, align: Align) -> Block {
    scaffold::swatch(c)
        .size((Sizing::fixed(56.0), Sizing::fixed(24.0)))
        .align(align)
}

static SIZINGS: [(&str, Sizing); 3] = [
    ("Fixed 80", Sizing::fixed(80.0)),
    ("Hug", Sizing::HUG),
    ("Fill", Sizing::FILL),
];
static JUSTIFIES: [(&str, Justify); 5] = [
    ("Start", Justify::Start),
    ("Center", Justify::Center),
    ("End", Justify::End),
    ("SpaceBetween", Justify::SpaceBetween),
    ("SpaceAround", Justify::SpaceAround),
];

#[derive(Debug)]
struct Playground {
    sizing: [(&'static str, Sizing); 3],
    padding: f32,
    gap: f32,
    justify: (&'static str, Justify),
}

impl Default for Playground {
    fn default() -> Self {
        Self {
            sizing: [SIZINGS[0], SIZINGS[1], SIZINGS[2]],
            padding: 8.0,
            gap: 8.0,
            justify: JUSTIFIES[0],
        }
    }
}

/// Three children in one row, each with its own sizing, under the row's padding, gap and
/// justification.
fn playground(ui: &mut Ui, k: Kit, app: &mut AppState) {
    Section::new("Playground")
        .apis(&[api!(type Sizing), api!(Panel::justify)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Pick each child's sizing and the row's padding, gap and justification. Fill \
                 children share what is left, so Justify moves only what Fill leaves unclaimed.",
            );
            app.with_page::<Playground, _>(|_, p| {
                scaffold::row(ui, |ui| {
                    for (i, (sizing, name)) in p.sizing.iter().zip(["A", "B", "C"]).enumerate() {
                        Text::new(name).style(&k.t.caption()).show(ui);
                        ComboBox::labeled(sizing, SIZINGS, |sizing| sizing.0)
                            .id_salt(("sizing", i))
                            .size((Sizing::fixed(110.0), Sizing::HUG))
                            .show(ui)
                            .on_change(ui, move |sizing| {
                                Action::page(move |p: &mut Playground| p.sizing[i] = sizing)
                            });
                    }
                    Text::new("justify").style(&k.t.caption()).show(ui);
                    ComboBox::labeled(&p.justify, JUSTIFIES, |justify| justify.0)
                        .id_salt("justify")
                        .size((Sizing::fixed(140.0), Sizing::HUG))
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut Playground| &mut s.justify, v));
                });
                scaffold::row(ui, |ui| {
                    Knob {
                        label: "padding",
                        range: 0.0..=40.0,
                        step: 2.0,
                        unit: " px",
                    }
                    .show(ui, k, p.padding)
                    .on_change(ui, |v| Action::set(|s: &mut Playground| &mut s.padding, v));
                    Knob {
                        label: "gap",
                        range: 0.0..=40.0,
                        step: 2.0,
                        unit: " px",
                    }
                    .show(ui, k, p.gap)
                    .on_change(ui, |v| Action::set(|s: &mut Playground| &mut s.gap, v));
                });
                let justify = p.justify.1;
                Panel::hstack()
                    .id_salt("playground row")
                    .size(SizeSpec::FILL_W)
                    .padding(p.padding)
                    .gap(p.gap)
                    .justify(justify)
                    .chrome(k.t.card())
                    .show(ui, |ui| {
                        let colors = [k.swatch.teal, k.swatch.orange, k.swatch.violet];
                        for ((sizing, name), color) in
                            p.sizing.iter().zip(["A", "B", "C"]).zip(colors)
                        {
                            let width = sizing.1;
                            Panel::hstack()
                                .id_salt(name)
                                .size((width, Sizing::fixed(36.0)))
                                .padding((M.space.md, M.space.sm))
                                .child_align(VAlign::Center)
                                .chrome(scaffold::swatch_chrome(color))
                                .show(ui, |ui| {
                                    Text::new(name).style(&scaffold::on_swatch_style()).show(ui);
                                });
                        }
                    });
            });
        });
}
