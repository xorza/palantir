//! Gallery: pictures in rows that all end at the right edge, by a layout that reads a list and
//! keeps its rows.

use bytemuck::{NoUninit, Pod, Zeroable};
use palantir::widget::{
    Layout, MeasureCtx, Measured, MeasuredChildren, PlaceCtx, Recorder, Widget,
};
use palantir::{
    Align, Axis, Chrome, Configure, Panel, Rect, Size, SizeSpec, Sizing, Text, WidgetId,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::{Kit, on_swatch_style};
use crate::look::tokens::M;
use crate::stage::inspector::{Inspector, Number, field};
use crate::stage::{self, Demo, Preset};

/// Rows of pictures, each row as tall as makes it fill the width. Its list holds the width of each
/// picture over its height.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Gallery {
    /// The tallest a row gets, as a last one that does not fill the width.
    row_height: f32,
    gap: f32,
}

/// A row as the measure broke it, for the place to size again in the width the panel got.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Row {
    /// The picture after its last.
    end: u32,
    /// Its pictures' widths over their heights, added up: its width at a height of 1.
    aspect: f32,
}

impl Gallery {
    fn gaps(self, pictures: usize) -> f32 {
        self.gap * (pictures - 1) as f32
    }

    /// The height at which so many pictures, side by side `aspect` wide at a height of 1, fill
    /// `width`.
    fn filling_height(self, width: f32, pictures: usize, aspect: f32) -> f32 {
        (width - self.gaps(pictures)).max(0.0) / aspect
    }
}

impl Layout for Gallery {
    type List = [f32];
    type Kept = Vec<Row>;
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            list: aspects,
            kept: rows,
            children,
            ..
        } = ctx;
        let width = children.offer(Axis::X);
        let mut size = Size::ZERO;
        let (mut start, mut aspect) = (0, 0.0);
        for end in 1..=children.count() {
            aspect += aspects[end - 1];
            let filling = self.filling_height(width, end - start, aspect);
            if filling > self.row_height && end < children.count() {
                continue;
            }
            // Only a full row has a height, so its pictures are measured now, not as they come.
            let height = filling.min(self.row_height);
            for (idx, picture) in (start..end).zip(&aspects[start..end]) {
                children.measure(idx, height * picture, height);
            }
            let above = if rows.is_empty() { 0.0 } else { self.gap };
            size.w = size.w.max(height * aspect + self.gaps(end - start));
            size.h += above + height;
            rows.push(Row {
                end: u32::try_from(end).expect("a gallery holds fewer pictures than that"),
                aspect,
            });
            (start, aspect) = (end, 0.0);
        }
        size.into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            list: aspects,
            kept: rows,
            children,
            ..
        } = ctx;
        let (mut start, mut top) = (0, 0.0);
        for row in rows {
            let end = row.end as usize;
            let height = self
                .filling_height(children.size.w, end - start, row.aspect)
                .min(self.row_height);
            let mut left = 0.0;
            for (idx, picture) in (start..end).zip(&aspects[start..end]) {
                let width = height * picture;
                children.place(idx, Rect::new(left, top, width, height));
                left += width + self.gap;
            }
            top += height + self.gap;
            start = end;
        }
    }
}

#[derive(Debug)]
pub(crate) struct GalleryDemo {
    width: f32,
    row_height: f32,
    gap: f32,
}

impl Default for GalleryDemo {
    fn default() -> Self {
        Self {
            width: 612.0,
            row_height: 100.0,
            gap: 8.0,
        }
    }
}

impl Demo for GalleryDemo {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[],
            apis: &[
                api!(type Layout),
                api!(
                    Widget::place_by_list
                        as fn(&mut Widget, &mut Recorder, Option<WidgetId>, Gallery, [f32; 9])
                ),
                api!(MeasuredChildren::offer),
            ],
        }),
        label: "Gallery",
        blurb: "Rows of pictures that fill the width, by a layout that reads their shapes and keeps its rows.",
        gestures: &[],
        source: source!("src/demos/extend/gallery.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Rows",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Narrow",
            set: |d| {
                *d = Self {
                    width: 400.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Tall rows",
            set: |d| {
                *d = Self {
                    width: 760.0,
                    row_height: 180.0,
                    gap: 16.0,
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
        inspector.number(field!(width), px(400.0..=800.0));
        inspector.number(field!(row_height), px(80.0..=240.0));
        inspector.number(field!(gap), px(0.0..=24.0));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let mut panel = Widget::placed()
            .id(panel_id())
            .size((self.width, Sizing::HUG));
        // `Gallery` has a `measure` and a `place`: `impl Layout for Gallery` in this file.
        let gallery = Gallery {
            row_height: self.row_height,
            gap: self.gap,
        };
        panel.place_by_list(ui, None, gallery, PICTURES.map(|picture| picture.aspect));
        panel.record(ui, None, |ui| {
            let colors = [k.swatch.teal, k.swatch.orange, k.swatch.lime];
            for (idx, picture) in PICTURES.into_iter().enumerate() {
                Panel::zstack()
                    .id(picture_id(idx))
                    .size(SizeSpec::FILL)
                    .chrome(Chrome::rounded(colors[idx % 3], M.radius.control))
                    .child_align(Align::CENTER)
                    .show(ui, |ui| {
                        Text::new(picture.label).style(&on_swatch_style()).show(ui);
                    });
            }
        });
    }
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

fn panel_id() -> WidgetId {
    WidgetId::from_hash("showcase::gallery::panel")
}

fn picture_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::gallery::picture", idx))
}

#[cfg(test)]
mod tests {
    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::demos::extend::gallery::{GalleryDemo, PICTURES, panel_id, picture_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::demo;

    struct Case {
        width: f32,
        row_height: f32,
        gap: f32,
        /// The pictures and the height of each row.
        rows: &'static [(usize, f32)],
    }

    /// A row takes pictures until filling the width makes it no taller than asked:
    ///
    /// - 612 wide, 140 tall, 8 between: 1.5 + 1 + 0.75 + 2 = 5.25 fill it at (612 - 24) / 5.25 =
    ///   112, where the first three would be (612 - 16) / 3.25 = 183 tall. The next four, 4.5, are
    ///   588 / 4.5 tall, and the last, which alone would be 306, stays at 140 and ends short.
    /// - 400 wide, 200 tall, 24 between: 376 / 2.5, twice 376 / 2.75, then 352 / 3.75.
    /// - 400 wide, 160 tall, none between: 400 / 2.5 is 160, just what was asked, so the first two
    ///   are a full row. Then twice 400 / 2.75, and 400 / 3.75.
    #[test]
    fn each_row_fills_the_width_but_a_short_last_one() {
        let mut h = Harness::builder(UVec2::new(1440, 1200)).actions().build();
        let mut shell = Shell::open(Page::Gallery, h.assets());
        h.frame_app(&mut shell);
        let cases = [
            Case {
                width: 612.0,
                row_height: 140.0,
                gap: 8.0,
                rows: &[(4, 112.0), (4, 588.0 / 4.5), (1, 140.0)],
            },
            Case {
                width: 400.0,
                row_height: 200.0,
                gap: 24.0,
                rows: &[
                    (2, 376.0 / 2.5),
                    (2, 376.0 / 2.75),
                    (2, 376.0 / 2.75),
                    (3, 352.0 / 3.75),
                ],
            },
            Case {
                width: 400.0,
                row_height: 160.0,
                gap: 0.0,
                rows: &[
                    (2, 160.0),
                    (2, 400.0 / 2.75),
                    (2, 400.0 / 2.75),
                    (3, 400.0 / 3.75),
                ],
            },
        ];
        // A division and the sums after it round.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        for Case {
            width,
            row_height,
            gap,
            rows,
        } in cases
        {
            demo::<GalleryDemo, _>(&mut shell, |demo| {
                *demo = GalleryDemo {
                    width,
                    row_height,
                    gap,
                };
            });
            h.frame_app(&mut shell);
            let rect = |id| h.shown().response_for(id).layout_rect.unwrap();
            let panel = rect(panel_id());
            let (mut idx, mut top) = (0, 0.0);
            for &(count, height) in rows {
                let mut left = 0.0;
                for _ in 0..count {
                    let picture = rect(picture_id(idx));
                    let wide = height * PICTURES[idx].aspect;
                    let at = picture.min - panel.min;
                    let what = format!("{width} wide, picture {idx}: {picture:?}");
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
            assert_eq!(panel.size.w, width);
            assert!(near(panel.size.h, top - gap), "{width} wide: {panel:?}");
        }
    }
}
