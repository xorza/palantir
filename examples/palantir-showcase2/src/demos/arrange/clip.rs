//! Clip and transform: a landscape moved and scaled as one behind a card's edge.

use std::f32::consts::FRAC_PI_2;

use palantir::glam::Vec2;
use palantir::{
    Border, Button, Canvas, Chrome, ClipMode, Configure, Gradient, Panel, Rect, RgbaF32, Shape,
    SizeSpec, Sizing, Stack, TranslateScale, WidgetId, fmt,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

const CLIPS: [Choice<ClipMode>; 3] = [
    choice!("None", ClipMode::None),
    choice!("Rect", ClipMode::Rect),
    choice!("Rounded", ClipMode::Rounded),
];

#[derive(Debug)]
pub(crate) struct Clip {
    clip: ClipMode,
    radius: f32,
    padding: f32,
    x: f32,
    y: f32,
    scale: f32,
    /// How often the landscape's button was pressed.
    visits: u32,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            clip: ClipMode::Rounded,
            radius: 40.0,
            padding: 0.0,
            x: -50.0,
            y: -40.0,
            scale: 1.0,
            visits: 0,
        }
    }
}

impl Demo for Clip {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Arrange,
            seen_in: &[],
            apis: &[
                api!(Panel::<Stack>::clip),
                api!(type ClipMode),
                api!(Panel::<Stack>::transform),
                api!(TranslateScale::new),
            ],
        }),
        label: "Clip & transform",
        blurb: "A panel cuts what leaves it, to its rounded corners too, and moves or scales all it holds.",
        gestures: &[Gesture::Act("click")],
        source: source!("src/demos/arrange/clip.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Rounded",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Square cut",
            set: |d| {
                *d = Self {
                    clip: ClipMode::Rect,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "No clip",
            set: |d| {
                *d = Self {
                    clip: ClipMode::None,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Inside the padding",
            set: |d| {
                *d = Self {
                    padding: 16.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Pill",
            set: |d| {
                *d = Self {
                    radius: 130.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Close up",
            set: |d| {
                *d = Self {
                    x: -290.0,
                    y: -390.0,
                    scale: 2.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Far off",
            set: |d| {
                *d = Self {
                    x: 65.0,
                    y: 45.0,
                    scale: 0.5,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let px = |range| Number {
            range,
            step: 2.0,
            unit: " px",
        };
        inspector.group("Card");
        inspector.choice(field!(clip), &CLIPS);
        inspector.number(field!(radius), px(0.0..=130.0));
        inspector.number(field!(padding), px(0.0..=48.0));
        inspector.group("Landscape");
        inspector.number(field!(x), px(-400.0..=200.0));
        inspector.number(field!(y), px(-400.0..=200.0));
        let times = Number {
            range: 0.25..=3.0,
            step: 0.05,
            unit: "×",
        };
        inspector.number(field!(scale), times);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let chrome =
            Chrome::rounded(k.t.ground, self.radius).with_border(Border::new(k.t.border, 2.0));
        let moved = TranslateScale::new(Vec2::new(self.x, self.y), self.scale);
        Canvas::new()
            .size((360.0, 260.0))
            .padding(self.padding)
            .chrome(chrome)
            .clip(self.clip)
            .show(ui, |canvas| {
                Canvas::new()
                    .size(SizeSpec::FILL)
                    .transform(moved)
                    .show(canvas.ui(), |canvas| landscape(canvas.ui(), self.visits));
            });
    }
}

/// A dusk of 460 × 340 with a button at its hut: what a clip hides takes no click.
fn landscape(ui: &mut Ui, visits: u32) {
    const SIZE: (f32, f32) = (460.0, 340.0);
    const PEAKS: [([Vec2; 3], RgbaF32); 4] = [
        (peak(60.0, 160.0, 300.0), RgbaF32::hex(0x6a4a6e)),
        (peak(330.0, 130.0, 360.0), RgbaF32::hex(0x6a4a6e)),
        (peak(190.0, 110.0, 340.0), RgbaF32::hex(0x43335a)),
        (peak(420.0, 190.0, 240.0), RgbaF32::hex(0x43335a)),
    ];
    let sky = Gradient::linear(FRAC_PI_2, [RgbaF32::hex(0x1b2a4a), RgbaF32::hex(0xe8905a)]);
    let filled = SizeSpec::new(Sizing::fixed(SIZE.0), Sizing::fixed(SIZE.1));
    // Its own clip, inside the card's: the two cut as one.
    Canvas::new()
        .size(filled)
        .clip(ClipMode::Rect)
        .show(ui, |canvas| {
            let ui = canvas.ui();
            ui.add_shape(Shape::rect(), sky);
            let sun = Shape::circle().at(Rect::new(250.0, 60.0, 64.0, 64.0));
            ui.add_shape(sun, RgbaF32::hex(0xffd9a0));
            for ([left, top, right], color) in PEAKS {
                ui.add_shape(Shape::triangle(left, top, right).radius(8.0), color);
            }
            let ground = Shape::rect().at(Rect::new(0.0, 270.0, SIZE.0, 70.0));
            ui.add_shape(ground, RgbaF32::hex(0x2a2440));
            let label = match visits {
                0 => ui.intern("Visit the hut"),
                visits => fmt!(ui, "Visited {visits}×"),
            };
            let hut = Button::new().id(hut_id()).label(label);
            canvas.at((160.0, 256.0), |ui| {
                hut.show(ui)
                    .on_click(ui, |_| stage::change(|demo: &mut Clip| demo.visits += 1))
            });
        });
}

/// A mountain whose top is at `x`, `y` and whose foot, at the ground, is `width` wide.
const fn peak(x: f32, y: f32, width: f32) -> [Vec2; 3] {
    [
        Vec2::new(x - width / 2.0, 290.0),
        Vec2::new(x, y),
        Vec2::new(x + width / 2.0, 290.0),
    ]
}

fn hut_id() -> WidgetId {
    WidgetId::from_hash("showcase::clip::hut")
}

#[cfg(test)]
mod tests {
    use palantir::Harness;
    use palantir::glam::UVec2;

    use crate::demos::arrange::clip::{Clip, hut_id};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::demo;

    /// The hut's button takes a click where the card shows it, and none where the clip cut it.
    #[test]
    fn a_clip_cuts_clicks_as_it_cuts_paint() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Clip, h.assets());
        let mut visits_at = |x: f32| {
            demo::<Clip, _>(&mut shell, |clip| {
                *clip = Clip {
                    x,
                    y: -40.0,
                    ..Clip::default()
                };
            });
            for _ in 0..2 {
                h.frame_app(&mut shell);
            }
            let hut = h.shown().response_for(hut_id());
            let laid = hut.layout_rect.unwrap();
            let center = hut.transform.apply_rect(laid).center();
            h.click(center);
            h.frame_app(&mut shell);
            demo::<Clip, _>(&mut shell, |clip| clip.visits)
        };
        assert_eq!(visits_at(-50.0), 1);
        assert_eq!(visits_at(-400.0), 0, "left of the card's edge");
    }
}
