//! Text: a night's log in one column, cut, wrapped or shaped another way.

use palantir::{
    Align, Block, Chrome, Configure, Corners, FontFamily, FontLoadError, FontSlant, FontWeight,
    Grid, Panel, Rect, Shape, SizeSpec, Sizing, Text, TextRun, TextStyle, TextWrap, Track, Ui,
    WidgetId,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset};

/// Under the SIL Open Font License 1.1, beside it.
const HEBREW_FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../assets/fonts/test/NotoSansHebrew-Regular.ttf"
));

const LOG: &str = "Clear since ten, no wind. The Ring Nebula first, then the Veil, which filled the \
    eyepiece from edge to edge. By two the dew had won.";
const FILE: &str = "M57 Ring Nebula, 2026-07-14, 120 x 60 s, stacked.fits";
const HEBREW: &str = "לילה בהיר, בלי רוח. ערפילית הטבעת תחילה, ואחריה הצעיף.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sample {
    Log,
    File,
    Hebrew,
    Sheet,
    Chat,
}
const SAMPLES: [Choice<Sample>; 5] = [
    choice!("Log", Sample::Log),
    choice!("File name", Sample::File),
    choice!("Hebrew, a loaded font", Sample::Hebrew),
    choice!("Property sheet", Sample::Sheet),
    choice!("Chat", Sample::Chat),
];
const WRAPS: [Choice<TextWrap>; 6] = [
    choice!("Wrap", TextWrap::Wrap),
    choice!("Wrap, words whole", TextWrap::WrapWithOverflow),
    choice!("Ellipsis", TextWrap::Ellipsis),
    choice!("Ellipsis in the middle", TextWrap::EllipsisMiddle),
    choice!("Cut", TextWrap::Truncate),
    choice!("Single line", TextWrap::SingleLine),
];
const ALIGNS: [Choice<Align>; 3] = [
    choice!("Left", Align::LEFT),
    choice!("Center", Align::CENTER),
    choice!("Right", Align::RIGHT),
];
const FAMILIES: [Choice<FontFamily>; 2] = [
    choice!("Sans", FontFamily::SANS),
    choice!("Mono", FontFamily::MONO),
];
const WEIGHTS: [Choice<FontWeight>; 4] = [
    choice!("Light", FontWeight::LIGHT),
    choice!("Regular", FontWeight::REGULAR),
    choice!("Semibold", FontWeight::SEMI_BOLD),
    choice!("Black", FontWeight::BLACK),
];
const SLANTS: [Choice<FontSlant>; 2] = [
    choice!("Normal", FontSlant::Normal),
    choice!("Italic", FontSlant::Italic),
];

#[derive(Debug)]
pub(crate) struct Texts {
    sample: Sample,
    width: f32,
    wrap: TextWrap,
    align: Align,
    family: FontFamily,
    weight: FontWeight,
    slant: FontSlant,
    size: f32,
    leading: f32,
}

impl Default for Texts {
    fn default() -> Self {
        Self {
            sample: Sample::Log,
            width: 420.0,
            wrap: TextWrap::Wrap,
            align: Align::LEFT,
            family: FontFamily::SANS,
            weight: FontWeight::REGULAR,
            slant: FontSlant::Normal,
            size: 22.0,
            leading: 1.4,
        }
    }
}

impl Demo for Texts {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Arrange,
            seen_in: &[],
            apis: &[
                api!(Text::text_wrap),
                api!(Text::text_align as fn(Text<'static>, Align) -> Text<'static>),
                api!(type TextWrap),
                api!(TextStyle::with_family),
                api!(TextStyle::with_weight),
                api!(TextStyle::with_line_height_factor),
                api!(Ui::load_font as fn(&Ui, &'static [u8]) -> Result<FontFamily, FontLoadError>),
                api!(Ui::probe_text),
            ],
        }),
        label: "Text",
        blurb: "Shaped, wrapped or cut to its column, in any script a font holds. Point at a letter to probe it.",
        gestures: &[Gesture::Act("hover")],
        source: source!("src/demos/arrange/text.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Log",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Centered",
            set: |d| {
                *d = Self {
                    align: Align::CENTER,
                    slant: FontSlant::Italic,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Narrow, words whole",
            set: |d| {
                *d = Self {
                    width: 120.0,
                    wrap: TextWrap::WrapWithOverflow,
                    size: 14.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Cut at the end",
            set: |d| {
                *d = Self {
                    sample: Sample::File,
                    wrap: TextWrap::Ellipsis,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Cut in the middle",
            set: |d| {
                *d = Self {
                    sample: Sample::File,
                    wrap: TextWrap::EllipsisMiddle,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Past its box",
            set: |d| {
                *d = Self {
                    sample: Sample::File,
                    wrap: TextWrap::SingleLine,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Hebrew",
            set: |d| {
                *d = Self {
                    sample: Sample::Hebrew,
                    align: Align::RIGHT,
                    size: 24.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Property sheet",
            set: |d| {
                *d = Self {
                    sample: Sample::Sheet,
                    size: 14.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Chat",
            set: |d| {
                *d = Self {
                    sample: Sample::Chat,
                    size: 14.0,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        inspector.choice("sample", &mut self.sample, &SAMPLES);
        let width = Number {
            range: 60.0..=720.0,
            step: 4.0,
            unit: " px",
        };
        inspector.number("width", &mut self.width, width);
        inspector.choice("wrap", &mut self.wrap, &WRAPS);
        inspector.choice("align", &mut self.align, &ALIGNS);
        inspector.group("Style");
        inspector.choice("family", &mut self.family, &FAMILIES);
        inspector.choice("weight", &mut self.weight, &WEIGHTS);
        inspector.choice("slant", &mut self.slant, &SLANTS);
        let size = Number {
            range: 8.0..=48.0,
            step: 1.0,
            unit: " px",
        };
        inspector.number("size", &mut self.size, size);
        let leading = Number {
            range: 1.0..=2.0,
            step: 0.05,
            unit: "×",
        };
        inspector.number("leading", &mut self.leading, leading);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        let style =
            k.t.body()
                .with_family(self.family)
                .with_weight(self.weight)
                .with_slant(self.slant)
                .with_font_size(self.size)
                .with_line_height_factor(self.leading);
        let column = Column {
            wrap: self.wrap,
            align: self.align,
        };
        Panel::vstack()
            .size((Sizing::fixed(self.width), Sizing::HUG))
            .padding(16.0)
            .chrome(k.t.card())
            .show(ui, |ui| match self.sample {
                Sample::Log => column.probed(ui, k, LOG, &style),
                Sample::File => column.probed(ui, k, FILE, &style),
                Sample::Hebrew => {
                    let hebrew = hebrew_font(ui);
                    column.probed(ui, k, HEBREW, &style.with_family(hebrew));
                }
                Sample::Sheet => column.sheet(ui, k, &style),
                Sample::Chat => column.chat(ui, k, &style),
            });
    }
}

/// How each text of the column sets.
#[derive(Clone, Copy, Debug)]
struct Column {
    wrap: TextWrap,
    align: Align,
}

impl Column {
    fn text<'a>(self, text: &'static str, style: &'a TextStyle) -> Text<'a> {
        Text::new(text)
            .id_salt(text)
            .style(style)
            .text_wrap(self.wrap)
            .text_align(self.align)
    }

    /// A text with a caret at the letter under the pointer: a probe shapes the run as the widget
    /// does, so it answers for each glyph on screen.
    fn probed(self, ui: &mut Ui, k: Kit, text: &'static str, style: &TextStyle) {
        let panel = Panel::zstack().size(SizeSpec::FILL_W);
        panel.show(ui, |ui| {
            let shown = self.text(text, style).size(SizeSpec::FILL_W).show(ui);
            // Read for its watch: a move over a text that senses nothing asks for no frame, and the
            // caret would stay behind.
            if ui.pointer_pos().is_none() {
                return;
            }
            let Some((pos, rect)) = shown.pointer_local.zip(shown.layout_rect) else {
                return;
            };
            if !Rect::new(0.0, 0.0, rect.size.w, rect.size.h).contains(pos) {
                return;
            }
            let run = TextRun::new(text, style.font())
                .with_wrap(self.wrap)
                .with_align(self.align)
                .with_max_width(rect.size.w);
            let caret = {
                let probe = ui.probe_text(run);
                probe.caret_at(probe.byte_at(pos))
            };
            let line = Rect::new(caret.x - 1.0, caret.y_top, 2.0, caret.line_height);
            ui.add_shape(Shape::rect().at(line), k.t.accent);
        });
    }

    /// Names that hug their column beside values that fill theirs.
    fn sheet(self, ui: &mut Ui, k: Kit, style: &TextStyle) {
        const ROWS: [(&str, &str); 4] = [
            ("Object", "M57, the Ring Nebula"),
            ("Exposure", "120 frames of 60 s"),
            (
                "Camera",
                "Mono, cooled to -10 °C, behind a 7 nm H-alpha filter",
            ),
            ("Notes", LOG),
        ];
        Grid::new()
            .size(SizeSpec::FILL_W)
            .cols([Track::HUG, Track::FILL])
            .rows([Track::HUG; ROWS.len()])
            .gap(M.space.lg)
            .line_gap(M.space.sm)
            .show(ui, |ui| {
                for (row, (name, value)) in (0..).zip(ROWS) {
                    Text::new(name)
                        .id_salt(name)
                        .style(&style.with_color(k.t.ink_dim))
                        .grid_cell((row, 0))
                        .show(ui);
                    self.text(value, style).grid_cell((row, 1)).show(ui);
                }
            });
    }

    /// Avatars of a fixed size beside messages that fill the rest.
    fn chat(self, ui: &mut Ui, k: Kit, style: &TextStyle) {
        let lines = [
            (k.swatch.teal, "How was the sky?"),
            (k.swatch.orange, LOG),
            (k.swatch.teal, "Next clear night I bring the heater."),
        ];
        Panel::vstack()
            .size(SizeSpec::FILL_W)
            .gap(M.space.md)
            .show(ui, |ui| {
                for (color, message) in lines {
                    Panel::hstack()
                        .id_salt(("line", message))
                        .size(SizeSpec::FILL_W)
                        .gap(M.space.md)
                        .show(ui, |ui| {
                            Block::new()
                                .size(28.0)
                                .chrome(Chrome::rounded(color, Corners::all(14.0)))
                                .show(ui);
                            self.text(message, style).size(SizeSpec::FILL_W).show(ui);
                        });
                }
            });
    }
}

/// The app's own font, loaded once: a font stays with its window.
fn hebrew_font(ui: &mut Ui) -> FontFamily {
    ui.with_state_or_insert_with(
        WidgetId::from_hash("showcase::text::hebrew"),
        |ui| ui.load_font(HEBREW_FONT).expect("the bundled font is one"),
        |_, family: &mut FontFamily| *family,
    )
}
