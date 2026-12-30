//! Custom panel: a waterfall of notes, laid out by the trait palantir's own stacks use.

use bytemuck::NoUninit;
use palantir::widget::{
    Layout, MeasureCtx, Measured, MeasuredChildren, PlaceCtx, PlacedChildren, Room, Widget,
};
use palantir::{
    Axis, Chrome, Configure, Panel, Rect, Size, SizeSpec, Sizing, Text, TextWrap, WidgetId,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::{Kit, on_swatch_style};
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Number, field};
use crate::stage::{self, Demo, Preset};

/// Columns of one width; each child goes under the column that ends first.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Waterfall {
    columns: i32,
    gap: f32,
}

impl Waterfall {
    fn gaps(self) -> f32 {
        self.gap * (self.columns - 1) as f32
    }

    fn column_width(self, width: f32) -> f32 {
        (width - self.gaps()) / self.columns as f32
    }

    /// Every column empty, whatever an earlier run left.
    fn restart(self, ends: &mut Vec<f32>) {
        ends.clear();
        let columns = usize::try_from(self.columns).expect("a waterfall has columns");
        ends.resize(columns, 0.0);
    }

    /// Where a child of `height` goes: its column, and how far down that one ends so far.
    fn next(self, ends: &mut [f32], height: f32) -> (usize, f32) {
        let mut first = 0;
        for (column, end) in ends.iter().enumerate() {
            if *end < ends[first] {
                first = column;
            }
        }
        let top = ends[first];
        ends[first] += height + self.gap;
        (first, top)
    }
}

impl Layout for Waterfall {
    type List = ();
    type Kept = ();
    /// How far down each column ends.
    type Work = Vec<f32>;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            work: ends,
            children,
            ..
        } = ctx;
        self.restart(ends);
        let column = self.column_width(children.offer(Axis::X));
        let (mut widest, mut height) = (0.0_f32, 0.0_f32);
        for idx in 0..children.count() {
            let child = children.measure(idx, column, Room::ALL).size;
            let (_, top) = self.next(ends, child.h);
            widest = widest.max(child.w);
            height = height.max(top + child.h);
        }
        // Not the offer, which has no bound where a parent asks what the panel would like.
        Size::new(widest * self.columns as f32 + self.gaps(), height).into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            work: ends,
            children,
            ..
        } = ctx;
        self.restart(ends);
        let width = self.column_width(children.size.w);
        for idx in 0..children.count() {
            let height = children.measured(idx).size.h;
            let (column, top) = self.next(ends, height);
            let left = column as f32 * (width + self.gap);
            let slot = Rect::new(left, top, width, height);
            children.place(idx, children.fit(idx, slot));
        }
    }
}

#[derive(Debug)]
pub(crate) struct CustomPanel {
    columns: i32,
    width: f32,
    gap: f32,
}

impl Default for CustomPanel {
    fn default() -> Self {
        Self {
            columns: 3,
            width: 560.0,
            gap: 12.0,
        }
    }
}

impl Demo for CustomPanel {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[],
            apis: &[
                api!(type Layout),
                api!(Widget::placed),
                api!(Widget::place_by::<Waterfall>),
                api!(MeasuredChildren::offer),
                api!(PlacedChildren::fit),
                api!(Room::ALL),
            ],
        }),
        label: "Custom panel",
        blurb: "A waterfall: one method measures the children, one places them, as in a stack.",
        gestures: &[],
        source: source!("src/demos/extend/custom_panel.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Three columns",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Narrow",
            set: |d| {
                *d = Self {
                    columns: 2,
                    width: 400.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Wide",
            set: |d| {
                *d = Self {
                    columns: 4,
                    width: 760.0,
                    gap: 20.0,
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let px = |range| Number {
            range,
            step: 4.0,
            unit: " px",
        };
        // The narrowest column these allow, (400 - 3 * 24) / 4 = 82, holds the longest word.
        inspector.count(field!(columns), 1..=4);
        inspector.number(field!(width), px(400.0..=800.0));
        inspector.number(field!(gap), px(0.0..=24.0));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let mut panel = Widget::placed()
            .id(panel_id())
            .size((self.width, Sizing::HUG));
        // `Waterfall` has a `measure` and a `place`: `impl Layout for Waterfall` in this file.
        let waterfall = Waterfall {
            columns: self.columns,
            gap: self.gap,
        };
        panel.place_by(ui, None, waterfall);
        panel.record(ui, None, |ui| {
            let colors = [k.swatch.teal, k.swatch.orange, k.swatch.lime];
            for (idx, note) in NOTES.into_iter().enumerate() {
                Panel::zstack()
                    .id(card_id(idx))
                    .size(SizeSpec::FILL_W)
                    .padding(M.space.md)
                    .chrome(Chrome::rounded(colors[idx % 3], M.radius.control))
                    .show(ui, |ui| {
                        Text::new(note)
                            .style(&on_swatch_style())
                            .text_wrap(TextWrap::WrapWithOverflow)
                            .show(ui);
                    });
            }
        });
    }
}

/// Notes of many lengths, so of many heights in one width.
const NOTES: [&str; 9] = [
    "1. Each note goes under the column that ends first.",
    "2. So the columns end about level, though the notes differ in height.",
    "3. A short one.",
    "4. A stock wrapping row starts each line under the tallest note above it, and leaves room \
     under every other.",
    "5. The text wraps in its column.",
    "6. Drag the width: the notes grow taller as the columns narrow, and the panel with them.",
    "7. A note keeps its color as it changes columns.",
    "8. Another short one.",
    "9. Nothing here is out of an app's reach.",
];

fn panel_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_panel::panel")
}

fn card_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::custom_panel::card", idx))
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{Harness, Size};

    use crate::demos::extend::custom_panel::{CustomPanel, card_id, panel_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::demo;

    /// In 400 px two columns with 12 between are (400 - 12) / 2 = 194 wide, and four with 24 are
    /// (400 - 72) / 4 = 82, the narrowest the knobs allow. Each note stands under the end of the
    /// column that ended first, and the panel ends with the longest one.
    #[test]
    fn each_note_goes_under_the_column_that_ends_first() {
        let mut h = Harness::builder(UVec2::new(1440, 1200)).actions().build();
        let mut shell = Shell::open(Page::CustomPanel, h.assets());
        h.frame_app(&mut shell);
        let cases = [
            (1, 12.0, 400.0, [0; 9]),
            (2, 12.0, 194.0, [0, 1, 0, 1, 0, 0, 1, 1, 0]),
            (4, 24.0, 82.0, [0, 1, 2, 3, 2, 0, 1, 2, 3]),
        ];
        for (columns, gap, column_width, goes_to) in cases {
            demo::<CustomPanel, _>(&mut shell, |demo| {
                *demo = CustomPanel {
                    columns,
                    width: 400.0,
                    gap,
                };
            });
            h.frame_app(&mut shell);
            let rect = |id| h.shown().response_for(id).layout_rect.unwrap();
            let panel = rect(panel_id());
            let mut ends = [0.0_f32; 4];
            for (idx, column) in goes_to.into_iter().enumerate() {
                let note = rect(card_id(idx));
                let at = Vec2::new(column as f32 * (column_width + gap), ends[column]);
                assert_eq!(
                    note.min - panel.min,
                    at,
                    "{columns} columns, note {}",
                    idx + 1
                );
                assert_eq!(
                    note.size.w,
                    column_width,
                    "{columns} columns, note {}",
                    idx + 1
                );
                ends[column] += note.size.h + gap;
            }
            let longest = ends.into_iter().fold(0.0, f32::max) - gap;
            assert_eq!(panel.size, Size::new(400.0, longest), "{columns} columns");
        }
    }
}
