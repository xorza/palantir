//! Text measurement and wrapping. The left column is single-text wrapping in a box the knobs size
//! (`TextWrap::WrapWithOverflow` and the intrinsic-min overflow rule), a font the app loads and a
//! run probed under the pointer; the right is composition:
//! Grid Auto under constraint, a property grid, and a chat row whose Fill message column reflows
//! live.

use palantir::widget::Recorder;
use palantir::{
    Assets, Block, Button, Chrome, Configure, FontFamily, FontLoadError, Grid, Panel, Rect,
    RgbaF32, Shape, SizeSpec, Sizing, Text, TextRun, TextWrap, Track,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::Col;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;

const PARAGRAPH: &str = "The quick brown fox jumps over the lazy dog. \
    Pack my box with five dozen liquor jugs. \
    How vexingly quick daft zebras jump!";

/// Under the SIL Open Font License 1.1, beside it.
const HEBREW_FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/palantir-core/assets/fonts/test/NotoSansHebrew-Regular.ttf"
));

/// [`Assets::load_font`] for bytes the binary holds.
type LoadFont = fn(&mut Assets, &'static [u8]) -> Result<FontFamily, FontLoadError>;

pub(crate) fn load_hebrew(assets: &mut Assets) -> FontFamily {
    assets
        .load_font(HEBREW_FONT)
        .expect("the bundled font is one")
}

#[derive(Debug)]
pub(crate) struct State {
    width: f32,
    font_size: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            width: 240.0,
            font_size: M.text.body,
        }
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    let s = &app.pages.text;
    scaffold::cols(ui, |ui, col| match col {
        Col::Left => {
            wrapping(ui, k, s);
            loaded_font(ui, k, app.hebrew);
            probe(ui, k);
        }
        Col::Right => compositions(ui, k),
    });
}

fn wrapping(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Single line")
        .apis(&[api!(type Text)])
        .show(ui, k, |ui| {
            scaffold::note(ui, k, "With no width to fit, text hugs its natural width.");
            Text::new("The quick brown fox jumps over the lazy dog")
                .style(&k.t.body())
                .show(ui);
        });

    Section::new("Wrapping")
        .apis(&[api!(Text::text_wrap)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A paragraph in a box of the width and at the size the knobs set: it wraps \
                 again between words as either moves.",
            );
            Knob {
                label: "width",
                range: 60.0..=480.0,
                step: 10.0,
                unit: " px",
            }
            .show(ui, k, s.width)
            .on_change(ui, |v| Action::set(|pages| &mut pages.text.width, v));
            Knob {
                label: "font size",
                range: 10.0..=24.0,
                step: 1.0,
                unit: " px",
            }
            .show(ui, k, s.font_size)
            .on_change(ui, |v| Action::set(|pages| &mut pages.text.font_size, v));
            WrapPanel {
                id: "live",
                width: s.width,
                font_size: s.font_size,
                text: PARAGRAPH,
            }
            .show(ui, k);
        });

    Section::new("Overflow")
        .apis(&[api!(type TextWrap)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Wrapping breaks only between words: a word wider than its 40 px slot \
                 spills out whole rather than breaking.",
            );
            WrapPanel {
                id: "overflow-inner",
                width: 40.0,
                font_size: M.text.body,
                text: "supercalifragilistic",
            }
            .show(ui, k);
        });

    Section::new("Label overflow")
        .apis(&[api!(Button::text_wrap)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A fixed-width button cuts a long label at its box. Single-line wrapping lets the \
                 label run past the box; a Hug-width button grows to fit.",
            );
            scaffold::well(ui, k, |ui| {
                scaffold::row(ui, |ui| {
                    Button::new()
                        .size((140.0, Sizing::HUG))
                        .label("Screenshot 2026-05-28 at 01.21.25.png")
                        .show(ui);
                    Button::new().label("fits its content").show(ui);
                });
                scaffold::row(ui, |ui| {
                    Button::new()
                        .size((140.0, Sizing::HUG))
                        .text_wrap(TextWrap::SingleLine)
                        .label("Screenshot 2026-05-28 at 01.21.25.png")
                        .show(ui);
                });
            });
        });
}

#[derive(Debug)]
struct WrapPanel {
    id: &'static str,
    width: f32,
    font_size: f32,
    text: &'static str,
}

impl WrapPanel {
    fn show(self, ui: &mut Ui, k: Kit) {
        Panel::vstack()
            .id_salt(self.id)
            .size((self.width, Sizing::HUG))
            .padding(M.space.sm)
            .chrome(k.t.card())
            .show(ui, |ui| {
                Text::new(self.text)
                    .style(&k.t.body().with_font_size(self.font_size))
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
            });
    }
}

fn loaded_font(ui: &mut Ui, k: Kit, hebrew: FontFamily) {
    Section::new("Loaded font")
        .apis(&[api!(Assets::load_font as LoadFont), api!(type FontFamily)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "The app loads a Hebrew font from bytes. A letter the style's own font lacks \
                 falls back to one that has it: the first line wears the loaded font and borrows \
                 its digits, the second wears the stock one and borrows its Hebrew.",
            );
            let body = k.t.body().with_font_size(18.0);
            for (key, text, style) in [
                (
                    "loaded",
                    "לילה בהיר, בלי רוח, 57 תמונות",
                    body.with_family(hebrew),
                ),
                ("fallback", "M57, ערפילית הטבעת", body),
            ] {
                Text::new(text).id_salt(key).style(&style).show(ui);
            }
        });
}

fn probe(ui: &mut Ui, k: Kit) {
    Section::new("Probe")
        .apis(&[api!(Recorder::probe_text), api!(type TextRun)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Point at the paragraph: a probe shapes the run as the widget does, and gives the \
                 caret nearest the pointer.",
            );
            Panel::zstack().size(SizeSpec::FILL_W).show(ui, |ui| {
                let style = k.t.body();
                let shown = Text::new(PARAGRAPH)
                    .style(&style)
                    .text_wrap(TextWrap::Wrap)
                    .size(SizeSpec::FILL_W)
                    .show(ui);
                // Read for its watch: a move over a text that senses nothing asks for no frame, and
                // the caret would stay behind.
                if ui.pointer_pos().is_none() {
                    return;
                }
                let Some((pos, rect)) = shown.pointer_local.zip(shown.layout_rect) else {
                    return;
                };
                if !Rect::new(0.0, 0.0, rect.size.w, rect.size.h).contains(pos) {
                    return;
                }
                let run = TextRun::new(PARAGRAPH, style.font())
                    .with_wrap(TextWrap::Wrap)
                    .with_max_width(rect.size.w);
                let caret = {
                    let probe = ui.probe_text(run);
                    probe.caret(probe.hit(pos))
                };
                let line = Rect::new(caret.x - 1.0, caret.y_top, 2.0, caret.line_height);
                ui.add_shape(Shape::rect().at(line), k.t.accent);
            });
        });
}

fn compositions(ui: &mut Ui, k: Kit) {
    Section::new("Two Hug columns")
        .apis(&[api!(Track::HUG)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Under a width limit the paragraph wraps to fit, and the label beside it keeps \
                 its natural width.",
            );
            Grid::new()
                .cols(&[Track::HUG, Track::HUG])
                .rows(&[Track::HUG])
                .line_gap(0.0)
                .gap(16.0)
                .show(ui, |grid| {
                    grid.cell((0, 0), |ui| {
                        Text::new(PARAGRAPH)
                            .style(&k.t.body())
                            .text_wrap(TextWrap::WrapWithOverflow)
                            .show(ui)
                    });
                    grid.cell((0, 1), |ui| {
                        Text::new("right column").style(&k.t.body()).show(ui)
                    });
                });
        });

    Section::new("Property grid")
        .apis(&[api!(Track::FILL)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A Hug label column and a Fill value column that wraps.",
            );
            Grid::new()
                .size(SizeSpec::FILL_W)
                .cols(&[Track::HUG, Track::FILL])
                .rows(&[Track::HUG, Track::HUG, Track::HUG])
                .line_gap(6.0)
                .gap(16.0)
                .show(ui, |grid| {
                    let rows = [
                        (
                            "Title:",
                            "Lorem Ipsum is simply dummy text of the printing industry.",
                        ),
                        ("Description:", PARAGRAPH),
                        ("Tags:", "layout, grid, intrinsic, wrapping, css"),
                    ];
                    for (i, (label, value)) in rows.into_iter().enumerate() {
                        let r = i as u16;
                        grid.cell((r, 0), |ui| {
                            Text::new(label).id_salt((i, 0)).style(&k.t.body()).show(ui)
                        });
                        grid.cell((r, 1), |ui| {
                            Text::new(value)
                                .id_salt((i, 1))
                                .style(&k.t.body())
                                .text_wrap(TextWrap::WrapWithOverflow)
                                .show(ui)
                        });
                    }
                });
        });

    Section::new("Chat").show(ui, k, |ui| {
        scaffold::note(
            ui,
            k,
            "A Fixed avatar and a Fill message. Resize the window and the messages wrap \
                 again.",
        );
        Panel::vstack()
            .size(SizeSpec::FILL_W)
            .gap(8.0)
            .show(ui, |ui| {
                ChatRow {
                    key: "alice-1",
                    avatar: k.swatch.teal,
                    message: "Hey! Did you finish reading src/layout/intrinsic.md last night?",
                }
                .show(ui, k);
                ChatRow {
                    key: "bob-1",
                    avatar: k.swatch.orange,
                    message: "Yeah — it clicked once I saw the property grid above actually wrap. \
                         Resize the window and this column flows again, live.",
                }
                .show(ui, k);
                ChatRow {
                    key: "alice-2",
                    avatar: k.swatch.teal,
                    message: "Right? layout is fun.",
                }
                .show(ui, k);
            });
    });
}

#[derive(Debug)]
struct ChatRow {
    key: &'static str,
    avatar: RgbaF32,
    message: &'static str,
}

impl ChatRow {
    fn show(self, ui: &mut Ui, k: Kit) {
        let Self {
            key,
            avatar,
            message,
        } = self;
        Panel::hstack()
            .id_salt(("chat-row", key))
            .size(SizeSpec::FILL_W)
            .gap(10.0)
            .show(ui, |ui| {
                Block::new()
                    .id_salt(("avatar", key))
                    .size(36.0)
                    .chrome(Chrome::rounded(avatar, 18.0))
                    .show(ui);
                Text::new(message)
                    .id_salt(("message", key))
                    .style(&k.t.body())
                    .size(SizeSpec::FILL_W)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
            });
    }
}
