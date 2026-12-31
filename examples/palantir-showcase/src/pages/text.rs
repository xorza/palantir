//! Text: faces, wrapping, a font of the app's own, and the caret under the pointer.

use palantir::{
    Assets, Block, Button, Chrome, Configure, FontFamily, FontWeight, Grid, Panel, Rect, RgbaF32,
    Shape, SizeSpec, Sizing, Text, TextRun, TextWrap, Track,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob, tray};
use crate::style::{self, BLUE, ORANGE};

const SOURCE: Source = Source {
    file: "pages/text.rs",
    text: include_str!("text.rs"),
};

const PARAGRAPH: &str = "On a clear night the band of the Milky Way runs from one horizon to the \
    other. Astrophotographers stack hundreds of frames to lift it out of the dark.";
/// Under the SIL Open Font License 1.1, beside it.
const HEBREW_FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../crates/palantir-core/assets/fonts/test/NotoSansHebrew-Regular.ttf"
));

#[derive(Debug)]
pub(crate) struct State {
    width: f32,
    size: f32,
    wrap: TextWrap,
    hebrew: FontFamily,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Width(f32),
    Size(f32),
    Wrap(TextWrap),
}

impl State {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        let hebrew = assets.load_font(HEBREW_FONT);
        Self {
            width: 280.0,
            size: 16.0,
            wrap: TextWrap::Wrap,
            hebrew: hebrew.expect("the font in the app is one"),
        }
    }

    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Width(width) => self.width = width,
            Edit::Size(size) => self.size = size,
            Edit::Wrap(wrap) => self.wrap = wrap,
        }
    }
}

const FACES: Demo = Demo::new("Sizes and weights", SOURCE, "fn faces");
const WRAPPED: Demo = Demo::new("Wrapping", SOURCE, "fn wrapped")
    .about("What a text does when its line runs out of room. Anywhere breaks a word only when it fits in no line.");
const LABEL: Demo = Demo::new("A label longer than its button", SOURCE, "fn label")
    .about("A button cuts its label at the end, or says otherwise. One with no width grows with its label.");
const LOADED: Demo = Demo::new("A font of your own", SOURCE, "fn loaded")
    .about("The app brings a Hebrew font as bytes. A letter that a font does not have comes from another that has it, so each line here borrows from the other's font.");
const CARET: Demo = Demo::new("The letter under the pointer", SOURCE, "fn caret")
    .about("Move over the text: a probe finds the place between two letters that is nearest.");
const TABLE: Demo = Demo::new("Names and values", SOURCE, "fn table")
    .about("The names take what they need, and the values wrap in what is left.");
const CHAT: Demo = Demo::new("Messages", SOURCE, "fn chat");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const WRAPS: [(TextWrap, &str); 5] = [
        (TextWrap::Wrap, "Wrap, anywhere"),
        (TextWrap::WrapWithOverflow, "Wrap, between words"),
        (TextWrap::Ellipsis, "Dots at the end"),
        (TextWrap::EllipsisMiddle, "Dots in the middle"),
        (TextWrap::Truncate, "Cut"),
    ];
    let state = &app.pages.text;
    FACES.show(ui, app, faces);
    WRAPPED.show_with(
        ui,
        app,
        |ui| wrapped(ui, state),
        |ui| {
            choice(ui, "Out of room", state.wrap, &WRAPS, |v| {
                Action::Text(Edit::Wrap(v))
            });
            knob(ui, "Width", state.width, 60.0..=360.0, " px", |v| {
                Action::Text(Edit::Width(v))
            });
            knob(ui, "Size", state.size, 10.0..=28.0, " px", |v| {
                Action::Text(Edit::Size(v))
            });
        },
    );
    LABEL.show(ui, app, label);
    LOADED.show(ui, app, |ui| loaded(ui, state));
    CARET.show(ui, app, caret);
    TABLE.show(ui, app, table);
    CHAT.show(ui, app, chat);
}

fn faces(ui: &mut Ui) {
    Text::new("Bold, at 32")
        .font_size(32.0)
        .weight(FontWeight::BOLD)
        .show(ui);
    Text::new("Half bold, at 20")
        .font_size(20.0)
        .weight(FontWeight::SEMI_BOLD)
        .show(ui);
    Text::new("Regular, as the theme has it").show(ui);
    Text::new("Every letter as wide: 0123456789")
        .family(FontFamily::MONO)
        .show(ui);
    Text::new("In a color").color(ORANGE).show(ui);
}

fn wrapped(ui: &mut Ui, state: &State) {
    Panel::vstack()
        .size((state.width, Sizing::HUG))
        .padding(12.0)
        .chrome(tray(ui))
        .show(ui, |ui| {
            Text::new(PARAGRAPH)
                .font_size(state.size)
                .text_wrap(state.wrap)
                .size(SizeSpec::FILL_W)
                .show(ui);
        });
}

fn label(ui: &mut Ui) {
    const NAME: &str = "Andromeda 2026-10-28 at 01.21.25.fits";
    Button::new().label(NAME).show(ui);
    Button::new()
        .id_salt("end")
        .label(NAME)
        .size((200.0, Sizing::HUG))
        .show(ui);
    Button::new()
        .id_salt("middle")
        .label(NAME)
        .text_wrap(TextWrap::EllipsisMiddle)
        .size((200.0, Sizing::HUG))
        .show(ui);
}

fn loaded(ui: &mut Ui, state: &State) {
    Text::new("לילה בהיר, בלי רוח, 57 תמונות")
        .family(state.hebrew)
        .font_size(20.0)
        .show(ui);
    Text::new("M57, ערפילית הטבעת").font_size(20.0).show(ui);
}

fn caret(ui: &mut Ui) {
    let font = ui.theme().text.with_font_size(18.0);
    let accent = ui.theme().focus_ring.color;
    Panel::zstack().size(SizeSpec::FILL_W).show(ui, |ui| {
        let text = Text::new(PARAGRAPH)
            .style(&font)
            .text_wrap(TextWrap::Wrap)
            .size(SizeSpec::FILL_W)
            .show(ui);
        // Asked for its watch: without it a move over a text brings no frame.
        if ui.pointer_pos().is_none() {
            return;
        }
        let (Some(pointer), Some(rect)) = (text.pointer_local, text.layout_rect) else {
            return;
        };
        if !Rect::new(0.0, 0.0, rect.size.w, rect.size.h).contains(pointer) {
            return;
        }
        let run = TextRun::new(PARAGRAPH, font.font())
            .with_wrap(TextWrap::Wrap)
            .with_max_width(rect.size.w);
        let caret = {
            let probe = ui.probe_text(run);
            probe.caret(probe.hit(pointer))
        };
        let line = Rect::new(caret.x - 1.0, caret.y_top, 2.0, caret.line_height);
        ui.add_shape(Shape::rect().at(line), accent);
    });
}

fn table(ui: &mut Ui) {
    const ROWS: [(&str, &str); 3] = [
        ("Object", "The Ring Nebula"),
        ("Filters", "Hydrogen, oxygen, luminance"),
        ("Notes", PARAGRAPH),
    ];
    let dim = style::colors(ui).dim;
    Grid::new()
        .cols(&[Track::HUG, Track::FILL])
        .rows(&[Track::HUG; ROWS.len()])
        .gap(24.0)
        .line_gap(8.0)
        .size(SizeSpec::FILL_W)
        .show(ui, |grid| {
            for (row, (name, value)) in (0..).zip(ROWS) {
                grid.cell((row, 0), |ui| {
                    Text::new(name).id_salt(name).color(dim).show(ui)
                });
                grid.cell((row, 1), |ui| {
                    Text::new(value)
                        .id_salt(value)
                        .text_wrap(TextWrap::Wrap)
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                });
            }
        });
}

fn chat(ui: &mut Ui) {
    message(ui, BLUE, "Did you get anything last night?");
    message(
        ui,
        ORANGE,
        "Four hours of Andromeda, before the clouds came. The first stack is running \
        now, and I think the dust lanes will show.",
    );
    message(ui, BLUE, "Send it over!");
}

fn message(ui: &mut Ui, who: RgbaF32, text: &'static str) {
    Panel::hstack()
        .id_salt(text)
        .size(SizeSpec::FILL_W)
        .gap(12.0)
        .show(ui, |ui| {
            Block::new()
                .size(32.0)
                .chrome(Chrome::rounded(who, 16.0))
                .show(ui);
            Text::new(text)
                .text_wrap(TextWrap::Wrap)
                .size(SizeSpec::FILL_W)
                .margin((0.0, 6.0, 0.0, 0.0))
                .show(ui);
        });
}
