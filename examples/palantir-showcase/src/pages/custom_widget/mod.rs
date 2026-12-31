//! Custom widget: a widget and two panels of our own, over the API any app has.

use palantir::widget::{Layout, Widget};
use palantir::{Chrome, Configure, Panel, SizeSpec, Text, TextWrap, WidgetId};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, knob, row, tile};
use crate::pages::custom_widget::gallery::Gallery;
use crate::pages::custom_widget::stepper::{Stepper, Turn};
use crate::pages::custom_widget::waterfall::Waterfall;
use crate::style::{DEMO_COLORS, INK_ON_COLOR};

pub(crate) mod gallery;
pub(crate) mod stepper;
pub(crate) mod waterfall;

const SOURCE: Source = Source {
    file: "pages/custom_widget/mod.rs",
    text: include_str!("mod.rs"),
};
const STEPPER: Source = Source {
    file: "pages/custom_widget/stepper.rs",
    text: include_str!("stepper.rs"),
};
const WATERFALL: Source = Source {
    file: "pages/custom_widget/waterfall.rs",
    text: include_str!("waterfall.rs"),
};
const GALLERY: Source = Source {
    file: "pages/custom_widget/gallery.rs",
    text: include_str!("gallery.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    volume: i32,
    step: i32,
    columns: u32,
    note_gap: f32,
    row_height: f32,
    picture_gap: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Turn(Turn),
    Step(i32),
    Columns(u32),
    NoteGap(f32),
    RowHeight(f32),
    PictureGap(f32),
}

impl Default for State {
    fn default() -> Self {
        Self {
            volume: 50,
            step: 5,
            columns: 3,
            note_gap: 12.0,
            row_height: 96.0,
            picture_gap: 8.0,
        }
    }
}

impl State {
    pub(crate) fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Turn(turn) => turn.apply(&mut self.volume),
            Edit::Step(step) => self.step = step,
            Edit::Columns(columns) => self.columns = columns,
            Edit::NoteGap(gap) => self.note_gap = gap,
            Edit::RowHeight(height) => self.row_height = height,
            Edit::PictureGap(gap) => self.picture_gap = gap,
        }
    }
}

const USE: Demo = Demo::new("A stepper", SOURCE, "fn stepper")
    .about("Click a sign, or press Tab to reach it and then ↑, ↓, Home and End.");
const WIDGET: Demo = Demo::new("How the stepper is made", STEPPER, "impl Stepper")
    .about("One node that takes the focus and the keys, and two buttons in it whose clicks it hears as its own.");
const NOTES_DEMO: Demo = Demo::new("A panel in columns", WATERFALL, "impl Layout for Waterfall")
    .about("Each note goes under the column that ends first. A panel measures its children, then places them.");
const PICTURES_DEMO: Demo = Demo::new("A panel in rows", GALLERY, "impl Layout for Gallery")
    .about("Each row is as tall as fills the width. The panel reads the shape of each picture from a list.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const COLUMNS: [(u32, &str); 3] = [(2, "2"), (3, "3"), (4, "4")];
    let state = &app.pages.custom_widget;
    USE.show_with(
        ui,
        app,
        |ui| stepper(ui, state),
        |ui| {
            knob(ui, "Step", state.step, 1.0..=25.0, "", |v| {
                Action::CustomWidget(Edit::Step(v))
            });
        },
    );
    WIDGET.show_code(ui, app);
    NOTES_DEMO.show_with(
        ui,
        app,
        |ui| notes(ui, state),
        |ui| {
            choice(ui, "Columns", state.columns, &COLUMNS, |v| {
                Action::CustomWidget(Edit::Columns(v))
            });
            knob(ui, "Gap", state.note_gap, 0.0..=24.0, " px", |v| {
                Action::CustomWidget(Edit::NoteGap(v))
            });
        },
    );
    PICTURES_DEMO.show_with(
        ui,
        app,
        |ui| pictures(ui, state),
        |ui| {
            knob(
                ui,
                "Tallest row",
                state.row_height,
                48.0..=176.0,
                " px",
                |v| Action::CustomWidget(Edit::RowHeight(v)),
            );
            knob(ui, "Gap", state.picture_gap, 0.0..=24.0, " px", |v| {
                Action::CustomWidget(Edit::PictureGap(v))
            });
        },
    );
}

fn volume_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::volume")
}

fn stepper(ui: &mut Ui, state: &State) {
    row(ui, |ui| {
        Text::new("Volume").show(ui);
        Stepper::new(state.volume)
            .id(volume_id())
            .range(0, 100)
            .step(state.step)
            .show(ui)
            .on_event(ui, |turn| Action::CustomWidget(Edit::Turn(turn)));
    });
}

/// Of many lengths, so of many heights in one width.
const NOTES: [&str; 7] = [
    "Measured in the width of a column.",
    "Then placed under the column that ends first, whichever of them that is.",
    "Short.",
    "A stock wrapping row would start a new line under the tallest note of the last.",
    "The panel is as tall as its longest column.",
    "Short too.",
    "All of it by the trait the stock stacks use.",
];

fn waterfall_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::waterfall")
}

fn note_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::custom_widget::note", idx))
}

fn notes(ui: &mut Ui, state: &State) {
    let layout = Waterfall {
        columns: state.columns,
        gap: state.note_gap,
    };
    let panel = Widget::new().id(waterfall_id()).size(SizeSpec::FILL_W);
    panel.record(ui, None, layout, |ui| {
        for (idx, note) in NOTES.into_iter().enumerate() {
            Panel::zstack()
                .id(note_id(idx))
                .size(SizeSpec::FILL_W)
                .padding(12.0)
                .chrome(Chrome::rounded(DEMO_COLORS[idx % 5], 8.0))
                .show(ui, |ui| {
                    Text::new(note)
                        .color(INK_ON_COLOR)
                        .text_wrap(TextWrap::WrapWithOverflow)
                        .show(ui);
                });
        }
    });
}

#[derive(Clone, Copy, Debug)]
struct Picture {
    label: &'static str,
    /// Its width over its height.
    aspect: f32,
}

impl Picture {
    const fn new(label: &'static str, aspect: f32) -> Self {
        Self { label, aspect }
    }
}

const PICTURES: [Picture; 9] = [
    Picture::new("3:2", 1.5),
    Picture::new("1:1", 1.0),
    Picture::new("3:4", 0.75),
    Picture::new("2:1", 2.0),
    Picture::new("5:4", 1.25),
    Picture::new("3:2", 1.5),
    Picture::new("3:4", 0.75),
    Picture::new("1:1", 1.0),
    Picture::new("2:1", 2.0),
];

fn gallery_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::gallery")
}

fn picture_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::custom_widget::picture", idx))
}

fn pictures(ui: &mut Ui, state: &State) {
    let layout = Gallery {
        row_height: state.row_height,
        gap: state.picture_gap,
    };
    let aspects = PICTURES.map(|picture| picture.aspect);
    let panel = Widget::new().id(gallery_id()).size(SizeSpec::FILL_W);
    panel.record(ui, None, layout.with_list(aspects), |ui| {
        for (idx, picture) in PICTURES.into_iter().enumerate() {
            Panel::zstack()
                .id(picture_id(idx))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    tile(ui, picture.label, DEMO_COLORS[idx % 5], SizeSpec::FILL);
                });
        }
    });
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{AgentWindow, Harness, Key};

    use crate::app::Showcase;
    use crate::pages;
    use crate::pages::custom_widget::{
        NOTES, PICTURES, gallery_id, note_id, picture_id, volume_id, waterfall_id,
    };

    /// The volume opens at 50 with a step of 5: "+" twice and "−" once make 55, and with the focus
    /// End, then ↑ and ↓ in one frame, make 100, held at the end, and 95.
    #[test]
    fn the_volume_steps_by_click_and_by_key() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut app = Showcase::open(pages::named("Custom widget"), h.assets());
        h.session(&mut app).settle().unwrap();
        let volume = |app: &Showcase| app.pages.custom_widget.volume;
        for (sign, to) in [("plus", 55), ("plus", 60), ("minus", 55)] {
            h.click(volume_id().with(sign));
            h.frame_app(&mut app);
            assert_eq!(volume(&app), to, "{sign}");
        }
        h.command(|commands| commands.focus(volume_id()));
        h.frame_app(&mut app);
        for key in [Key::End, Key::ArrowUp, Key::ArrowDown] {
            h.key(key);
        }
        h.frame_app(&mut app);
        assert_eq!(volume(&app), 95);
    }

    /// Each note stands under the end of the column that ended first, as wide as the column: with
    /// three of them 16 apart too, the narrowest the knobs give in a window of 1000 px.
    #[test]
    fn each_note_goes_under_the_column_that_ends_first() {
        let mut h = Harness::builder(UVec2::new(1000, 680)).actions().build();
        let mut app = Showcase::open(pages::named("Custom widget"), h.assets());
        for (columns, gap) in [(1_u8, 0_u8), (2, 8), (3, 16)] {
            let state = &mut app.pages.custom_widget;
            state.columns = columns.into();
            state.note_gap = gap.into();
            h.session(&mut app).settle().unwrap();
            let rect = |id| h.shown().response_for(id).layout_rect.unwrap();
            let panel = rect(waterfall_id());
            let (count, gap) = (f32::from(columns), f32::from(gap));
            let width = (panel.size.w - gap * (count - 1.0)) / count;
            let mut ends = vec![0.0_f32; columns.into()];
            for idx in 0..NOTES.len() {
                let note = rect(note_id(idx));
                let first = ends.iter().copied().fold(f32::INFINITY, f32::min);
                let column = ends.iter().position(|end| *end == first).unwrap();
                let at = Vec2::new(column as f32 * (width + gap), first);
                let off = (note.min - panel.min - at).abs().max_element();
                assert!(
                    off < 0.01,
                    "{columns} columns, note {}: off by {off}",
                    idx + 1
                );
                assert!(
                    (note.size.w - width).abs() < 0.01,
                    "{columns} columns, note {}",
                    idx + 1
                );
                ends[column] += note.size.h + gap;
            }
        }
    }

    /// In a window of 944 px the panel is 320 wide. A row takes pictures until filling it makes it
    /// no taller than asked:
    ///
    /// - 56 tall, none between: 1.5 + 1 + 0.75 + 2 = 5.25 would be 61 tall, so a fifth of 1.25
    ///   comes in, 320 / 6.5. The last four, 5.25 again, stay at 56 and end short.
    /// - 96 tall, 8 between: (320 - 16) / 3.25, (320 - 8) / 3.25, which is 96 to the bit,
    ///   304 / 3.25 again, and the last, which alone would be 160, at 96.
    /// - 176 tall, 16 between: rows of two, 304 over 2.5, 2.75, 2.75 and 1.75, and the last, which
    ///   fills the panel alone at 320 / 2.
    #[test]
    fn each_row_of_pictures_fills_the_panel() {
        struct Case {
            row_height: u8,
            gap: u8,
            /// The pictures and the height of each row.
            rows: &'static [(usize, f32)],
        }

        let mut h = Harness::builder(UVec2::new(944, 680)).actions().build();
        let mut app = Showcase::open(pages::named("Custom widget"), h.assets());
        let cases = [
            Case {
                row_height: 56,
                gap: 0,
                rows: &[(5, 320.0 / 6.5), (4, 56.0)],
            },
            Case {
                row_height: 96,
                gap: 8,
                rows: &[
                    (3, 304.0 / 3.25),
                    (2, 312.0 / 3.25),
                    (3, 304.0 / 3.25),
                    (1, 96.0),
                ],
            },
            Case {
                row_height: 176,
                gap: 16,
                rows: &[
                    (2, 304.0 / 2.5),
                    (2, 304.0 / 2.75),
                    (2, 304.0 / 2.75),
                    (2, 304.0 / 1.75),
                    (1, 320.0 / 2.0),
                ],
            },
        ];
        // A division and the sums after it round.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        for Case {
            row_height,
            gap,
            rows,
        } in cases
        {
            let state = &mut app.pages.custom_widget;
            state.row_height = row_height.into();
            state.picture_gap = gap.into();
            h.session(&mut app).settle().unwrap();
            let rect = |id| h.shown().response_for(id).layout_rect.unwrap();
            let panel = rect(gallery_id());
            assert_eq!(panel.size.w, 320.0);
            let gap = f32::from(gap);
            let (mut idx, mut top) = (0, 0.0);
            for &(count, height) in rows {
                let mut left = 0.0;
                for _ in 0..count {
                    let picture = rect(picture_id(idx));
                    let wide = height * PICTURES[idx].aspect;
                    let at = picture.min - panel.min;
                    let what = format!("{row_height} tall, picture {idx}: {picture:?}");
                    assert!(near(at.x, left), "{what}");
                    assert!(near(at.y, top), "{what}");
                    assert!(near(picture.size.w, wide), "{what}");
                    assert!(near(picture.size.h, height), "{what}");
                    left += wide + gap;
                    idx += 1;
                }
                top += height + gap;
            }
            assert_eq!(idx, PICTURES.len());
            assert!(
                near(panel.size.h, top - gap),
                "{row_height} tall: {panel:?}"
            );
        }
    }
}
