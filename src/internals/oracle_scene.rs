//! [`Script`]: the one scene both damage oracles run, one mutation a frame. The paint-row oracle
//! ([`crate::internals::oracle`]) checks that the damage holds each changed row; the showcase's
//! visual suite that a partial repaint gives the pixels of a whole one.

use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::image_registry::image_handle::ImageHandle;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::shadow::{Shadow, ShadowKind};
use crate::primitives::paint::stroke::Stroke;
use crate::scene::layer::Layer;
use crate::shape::Shape;
use crate::shape::image_paint::ImagePaint;
use crate::shape::paint_animation::PaintAnimation;
use crate::ui::assets::Assets;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel, text::Text};

/// The window the scene is laid out for.
pub const SURFACE: UVec2 = UVec2::new(320, 300);

/// Everything a script can change, one field per kind of mutation.
#[derive(Clone, Copy, Debug)]
pub struct Knobs {
    fill: RgbaF32,
    label: &'static str,
    spin: bool,
    fit_none: bool,
    nudge: f32,
    extra: bool,
    hidden: bool,
    /// `front` paints under `back`, its sibling.
    swap_roots: bool,
    /// `front` opens inside `back`, one plane up.
    nest_front: bool,
    front_shift: f32,
    /// A dialog with a popup nested in it, which records on the plane above.
    dialog: bool,
    clip: ClipMode,
    clip_radius: f32,
    clip_padding: f32,
    pan: Vec2,
    /// Small cards whose shadows share one cutout key ([`shadows`]).
    cards: usize,
    /// The scale of a canvas whose content lies 50,000 px out ([`far`]).
    zoom: f32,
    /// `front` is a blurring material, and so is one of two panes side by side ([`panes`]).
    glass: bool,
    swap_panes: bool,
    /// A node's own glass over its child, and one more row before them ([`glass_rows`]).
    glass_rows: bool,
    lead_row: bool,
    /// The clock the window stands at, which the turning line reads.
    pub at: Duration,
}

impl Knobs {
    /// What every script starts from.
    pub const BASE: Self = Self {
        fill: RgbaF32::srgb(0.2, 0.4, 0.8),
        label: "status: ok",
        spin: false,
        fit_none: false,
        nudge: 10.0,
        extra: false,
        hidden: false,
        swap_roots: false,
        nest_front: false,
        front_shift: 0.0,
        dialog: false,
        clip: ClipMode::Rounded,
        clip_radius: 12.0,
        clip_padding: 5.0,
        pan: Vec2::ZERO,
        cards: 4,
        zoom: 1.0,
        glass: false,
        swap_panes: false,
        glass_rows: false,
        lead_row: false,
        at: Duration::ZERO,
    };
}

/// Frames that each change the scene, run after two of [`Knobs::BASE`].
#[derive(Clone, Copy, Debug)]
pub struct Script {
    /// Names the script in a failure.
    pub name: &'static str,
    /// The scene of each step.
    pub steps: &'static [Knobs],
    /// The steps a painting host repaints whole, though their damage is partial: the pixels they
    /// keep would be wrong.
    pub escalated: &'static [usize],
}

/// `front` inside `back`, with the same content and rects as beside it, so its plane alone tells
/// the two apart.
const NESTED: Knobs = Knobs {
    nest_front: true,
    ..Knobs::BASE
};

const SWAPPED: Knobs = Knobs {
    swap_roots: true,
    ..Knobs::BASE
};

const DIALOG: Knobs = Knobs {
    dialog: true,
    ..Knobs::BASE
};

const WIDE_ARCS: Knobs = Knobs {
    clip_radius: 24.0,
    ..Knobs::BASE
};

/// `front` stands half off `back`, so its blur shows whichever paints first.
const GLASS: Knobs = Knobs {
    glass: true,
    front_shift: 30.0,
    ..Knobs::BASE
};

const GLASS_ROWS: Knobs = Knobs {
    glass_rows: true,
    ..Knobs::BASE
};

const HALF_SECOND: Duration = Duration::from_millis(500);

/// Every script, which each oracle runs whole.
pub const SCRIPTS: &[Script] = &[
    Script {
        name: "color_and_text_change",
        steps: &[
            Knobs {
                fill: RgbaF32::srgb(0.9, 0.9, 0.1),
                ..Knobs::BASE
            },
            Knobs {
                label: "status: degraded since this morning",
                ..Knobs::BASE
            },
        ],
        escalated: &[],
    },
    Script {
        name: "move_add_hide_and_pan",
        steps: &[
            Knobs {
                nudge: 90.0,
                ..Knobs::BASE
            },
            Knobs {
                extra: true,
                ..Knobs::BASE
            },
            Knobs {
                hidden: true,
                ..Knobs::BASE
            },
            Knobs {
                pan: Vec2::new(8.0, 5.0),
                ..Knobs::BASE
            },
            Knobs::BASE,
        ],
        escalated: &[],
    },
    // The image overflows its node both ways: 60 px in one of 30.
    Script {
        name: "image_overflow_and_root_swap",
        steps: &[
            Knobs {
                fit_none: true,
                ..Knobs::BASE
            },
            Knobs::BASE,
            SWAPPED,
            Knobs::BASE,
        ],
        escalated: &[],
    },
    // A line starts to turn at 45 degrees, turns to 90 as the clock moves alone, and lies flat
    // again.
    Script {
        name: "shape_becomes_animated",
        steps: &[
            Knobs {
                spin: true,
                at: HALF_SECOND,
                ..Knobs::BASE
            },
            Knobs {
                spin: true,
                at: HALF_SECOND.saturating_mul(2),
                ..Knobs::BASE
            },
            Knobs {
                at: HALF_SECOND.saturating_mul(2),
                ..Knobs::BASE
            },
        ],
        escalated: &[],
    },
    // The arcs of a clip move while nothing under it does: by its radius, by turning from a
    // rounded clip to a rect and back, and by its padding.
    Script {
        name: "a_rounded_clip_changes",
        steps: &[
            WIDE_ARCS,
            Knobs {
                clip: ClipMode::Rect,
                ..WIDE_ARCS
            },
            WIDE_ARCS,
            Knobs {
                clip_padding: 10.0,
                ..WIDE_ARCS
            },
        ],
        escalated: &[],
    },
    // Three cards shade their shadow's key and four pay for its table, so the step that takes a
    // card away and the one that adds it repaint whole, as the cards they keep change form.
    Script {
        name: "a_shadow_key_stops_and_starts_paying",
        steps: &[
            Knobs {
                cards: 3,
                ..Knobs::BASE
            },
            Knobs {
                cards: 3,
                nudge: 90.0,
                ..Knobs::BASE
            },
            Knobs::BASE,
        ],
        escalated: &[0, 2],
    },
    Script {
        name: "a_nested_overlay_moves",
        steps: &[
            NESTED,
            Knobs {
                front_shift: 30.0,
                ..NESTED
            },
            NESTED,
            Knobs::BASE,
        ],
        escalated: &[],
    },
    Script {
        name: "a_dialog_with_a_nested_popup_opens_and_closes",
        steps: &[DIALOG, Knobs::BASE, DIALOG],
        escalated: &[],
    },
    // The order of the overlap flips through the plane change alone.
    Script {
        name: "an_overlay_rises_a_plane_over_its_sibling",
        steps: &[SWAPPED, NESTED, SWAPPED],
        escalated: &[],
    },
    // A step of the scale too small to see at the origin moves the far content by 4 px.
    Script {
        name: "a_far_canvas_zooms_by_a_hair",
        steps: &[
            Knobs {
                zoom: 1.00008,
                ..Knobs::BASE
            },
            Knobs {
                zoom: 1.00016,
                ..Knobs::BASE
            },
            Knobs::BASE,
        ],
        escalated: &[],
    },
    // What a blur reads changes with the paint order alone: its overlay goes under its sibling and
    // a plane above it, and its pane under the one beside it.
    Script {
        name: "glass_reorders",
        steps: &[
            GLASS,
            Knobs {
                swap_roots: true,
                ..GLASS
            },
            Knobs {
                nest_front: true,
                ..GLASS
            },
            GLASS,
            Knobs {
                swap_panes: true,
                ..GLASS
            },
            GLASS,
        ],
        escalated: &[],
    },
    // What the lower of a node's two glass rows reads changes, and its rows shift so that one glass
    // takes the place of the other.
    Script {
        name: "glass_rows_of_one_node",
        steps: &[
            GLASS_ROWS,
            Knobs {
                fill: RgbaF32::srgb(0.9, 0.9, 0.1),
                ..GLASS_ROWS
            },
            GLASS_ROWS,
            Knobs {
                lead_row: true,
                ..GLASS_ROWS
            },
            GLASS_ROWS,
        ],
        escalated: &[],
    },
];

/// The scene as `k` sets it, over [`picture`]'s image.
pub fn record(ui: &mut Ui, k: Knobs, picture: &ImageHandle) {
    // Translucent and varying in both axes, so every damaged pixel blends a value of its own over the clear.
    let veil = Gradient::centered_radial([
        RgbaF32::srgba(1.0, 1.0, 1.0, 0.6),
        RgbaF32::srgba(0.3, 0.6, 1.0, 0.05),
    ]);
    Panel::vstack()
        .id(WidgetId::from_hash("root"))
        .size(SizeSpec::FILL)
        .chrome(Chrome::new(veil))
        .gap(4.0)
        .show(ui, |ui| {
            Block::new()
                .id(WidgetId::from_hash("swatch"))
                .size(30.0)
                .chrome(Chrome::new(k.fill))
                .show(ui);
            Text::new(k.label).id(WidgetId::from_hash("label")).show(ui);
            Panel::canvas()
                .id(WidgetId::from_hash("canvas"))
                .size((Sizing::fixed(200.0), Sizing::fixed(30.0)))
                .show(ui, |ui| {
                    Block::new()
                        .id(WidgetId::from_hash("mover"))
                        .at((k.nudge, 5.0))
                        .size(20.0)
                        .chrome(Chrome::new(RgbaF32::srgb(0.9, 0.2, 0.2)))
                        .show(ui);
                });
            Panel::zstack()
                .id(WidgetId::from_hash("spinner"))
                .size((Sizing::fixed(80.0), Sizing::fixed(30.0)))
                .show(ui, |ui| {
                    let line = Shape::line(Vec2::new(10.0, 15.0), Vec2::new(70.0, 15.0));
                    let stroke = Stroke::new(RgbaF32::WHITE, 2.0);
                    if k.spin {
                        if let Some(shape) = ui.add_shape(line, stroke) {
                            shape.animate(
                                PaintAnimation::turn(0.0, 1.0).with_period(Duration::from_secs(4)),
                            );
                        }
                    } else {
                        ui.add_shape(line, stroke);
                    }
                });
            Panel::zstack()
                .id(WidgetId::from_hash("picture"))
                .size(30.0)
                .show(ui, |ui| {
                    let fit = if k.fit_none { Fit::Natural } else { Fit::Fill };
                    ui.add_shape(Shape::rect(), ImagePaint::new(picture.clone()).fit(fit));
                });
            if k.extra {
                Block::new()
                    .id(WidgetId::from_hash("extra"))
                    .size(20.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.3, 0.8, 0.3)))
                    .show(ui);
            }
            let mut maybe = Block::new()
                .id(WidgetId::from_hash("maybe-hidden"))
                .size(20.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.8, 0.8, 0.3)));
            if k.hidden {
                maybe = maybe.visibility(Visibility::Hidden);
            }
            maybe.show(ui);
        });
    if k.nest_front {
        overlay(ui, "back", k, |ui| {
            overlay(ui, "front", k, |_| {});
        });
    } else {
        let order = if k.swap_roots {
            ["front", "back"]
        } else {
            ["back", "front"]
        };
        for name in order {
            overlay(ui, name, k, |_| {});
        }
    }
    clipped(ui, k);
    far(ui, k);
    shadows(ui, k);
    if k.glass {
        panes(ui, k);
    }
    if k.glass_rows {
        glass_rows(ui, k);
    }
    if k.dialog {
        dialog(ui);
    }
}

/// A 60 px popup block named `name` at (220, 30), `front` moved by its shift, with `body` recorded
/// in its layer scope after the block.
fn overlay(ui: &mut Ui, name: &'static str, k: Knobs, body: impl FnOnce(&mut Ui)) {
    let (shift, color) = if name == "front" {
        (k.front_shift, RgbaF32::srgb(1.0, 0.5, 0.0))
    } else {
        (0.0, RgbaF32::srgb(0.0, 0.5, 1.0))
    };
    let at = Vec2::new(220.0 + shift, 30.0);
    ui.layer(Layer::Popup).at(at).show(|ui| {
        if name == "front" && k.glass {
            glass(ui, name, Rect::new(0.0, 0.0, 60.0, 60.0));
        } else {
            square(name, 60.0, color).show(ui);
        }
        body(ui);
    });
}

fn glass(ui: &mut Ui, name: &'static str, at: Rect) {
    Panel::zstack()
        .id(WidgetId::from_hash(name))
        .at(at.min)
        .size(at.size)
        .show(ui, |ui| {
            ui.add_shape(Shape::rect(), Material::blur(4.0));
        });
}

/// A solid pane and one of glass 4 px beside it, inside its blur's reach, in either order.
fn panes(ui: &mut Ui, k: Knobs) {
    let at = Vec2::new(120.0, 230.0);
    ui.layer(Layer::Popup).at(at).show(|ui| {
        Panel::canvas()
            .id(WidgetId::from_hash("panes"))
            .show(ui, |ui| {
                let order = if k.swap_panes {
                    ["glass", "solid"]
                } else {
                    ["solid", "glass"]
                };
                for name in order {
                    if name == "glass" {
                        glass(ui, name, Rect::new(24.0, 0.0, 20.0, 20.0));
                    } else {
                        square(name, 20.0, RgbaF32::srgb(0.9, 0.9, 0.1)).show(ui);
                    }
                }
            });
    });
}

/// A canvas that paints over its child: a glass whose blur reads the child, a smaller one inside it
/// that reads the first alone, and a square. A leading row lies out of reach of both.
fn glass_rows(ui: &mut Ui, k: Knobs) {
    let at = Vec2::new(205.0, 222.0);
    ui.layer(Layer::Popup).at(at).show(|ui| {
        Panel::canvas()
            .id(WidgetId::from_hash("glass-rows"))
            .size((Sizing::fixed(110.0), Sizing::fixed(70.0)))
            .show(ui, |ui| {
                square("under-glass", 10.0, k.fill)
                    .at((10.0, 20.0))
                    .show(ui);
                let row = |x, y, side| Shape::rect().at(Rect::new(x, y, side, side));
                if k.lead_row {
                    ui.add_shape(row(0.0, 0.0, 4.0), RgbaF32::WHITE);
                }
                ui.add_shape(row(24.0, 10.0, 40.0), Material::blur(4.0));
                ui.add_shape(row(46.0, 20.0, 14.0), Material::blur(4.0));
                ui.add_shape(row(50.0, 24.0, 6.0), RgbaF32::srgb(0.9, 0.2, 0.2));
            });
    });
}

fn dialog(ui: &mut Ui) {
    let at = Vec2::new(40.0, 200.0);
    ui.layer(Layer::Modal).at(at).show(|ui| {
        square("dialog", 80.0, RgbaF32::srgb(0.4, 0.4, 0.4)).show(ui);
        let at = Vec2::new(60.0, 220.0);
        ui.layer(Layer::Popup).at(at).show(|ui| {
            square("dialog-popup", 50.0, RgbaF32::srgb(0.9, 0.1, 0.6)).show(ui);
        });
    });
}

fn square(name: &'static str, side: f32, color: RgbaF32) -> Block {
    let block = Block::new().id(WidgetId::from_hash(name)).size(side);
    block.chrome(Chrome::new(color))
}

/// A clip that paints nothing of its own over a shape on its node and a child, both filling its
/// mask to the corners, so its arcs alone say what shows.
fn clipped(ui: &mut Ui, k: Knobs) {
    ui.layer(Layer::Popup)
        .at(Vec2::new(230.0, 140.0))
        .show(|ui| {
            Panel::canvas()
                .id(WidgetId::from_hash("clip"))
                .size(70.0)
                .padding(k.clip_padding)
                .chrome(Chrome {
                    corners: Corners::all(k.clip_radius),
                    ..Chrome::NONE
                })
                .clip(k.clip)
                .transform(TranslateScale::from_translation(k.pan))
                .show(ui, |ui| {
                    ui.add_shape(
                        Shape::rect().at(Rect::new(0.0, 0.0, 35.0, 70.0)),
                        RgbaF32::srgb(0.1, 0.7, 0.6),
                    );
                    Block::new()
                        .id(WidgetId::from_hash("clip-child"))
                        .at((30.0, -5.0))
                        .size(70.0)
                        .chrome(Chrome::new(RgbaF32::srgb(0.7, 0.2, 0.6)))
                        .show(ui);
                });
        });
}

/// A canvas panned to a block 50,000 px out.
fn far(ui: &mut Ui, k: Knobs) {
    let at = Vec2::new(10.0, 260.0);
    ui.layer(Layer::Popup).at(at).show(|ui| {
        Panel::canvas()
            .id(WidgetId::from_hash("far"))
            .size((Sizing::fixed(60.0), Sizing::fixed(20.0)))
            .clip(ClipMode::Rect)
            .transform(TranslateScale::new(Vec2::new(-50_000.0, 0.0), k.zoom))
            .show(ui, |ui| {
                square("far-block", 20.0, RgbaF32::srgb(0.6, 0.9, 0.3))
                    .at((50_000.0, 0.0))
                    .show(ui);
            });
    });
}

/// Shadows above the scene, each in its own node, so a partial frame culls those its damage misses
/// and plans them from the census: one large (σ = 16, radius 26) whose corners pay for their table
/// alone, and `cards` small ones (σ = 4, radius 8) whose `(8, 4)` table 4 cards pay for and 3 do
/// not (78.7k nodes to shade vs 259.6k to bake per card). A frame repainting one card reads the
/// table through the others' census; adding or removing a card leaves the rest unrepainted under a
/// key that just gained or lost its table.
fn shadows(ui: &mut Ui, k: Knobs) {
    let shadow = |blur| Shadow {
        color: RgbaF32::srgba(0.1, 0.0, 0.2, 0.7),
        offset: Vec2::ZERO,
        blur,
        spread: 0.0,
        kind: ShadowKind::Drop,
    };
    let cast = |ui: &mut Ui, id: usize, at: Rect, blur: f32, radius: f32| {
        Panel::canvas()
            .id(WidgetId::from_hash(("shadow", id)))
            .at(at.min)
            .size((Sizing::fixed(at.size.w), Sizing::fixed(at.size.h)))
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(0.0, 0.0, at.size.w, at.size.h))
                        .corners(radius),
                    shadow(blur),
                );
            });
    };
    ui.layer(Layer::Modal).at(Vec2::ZERO).show(|ui| {
        Panel::canvas()
            .id(WidgetId::from_hash("shadows"))
            .size((Sizing::fixed(320.0), Sizing::fixed(240.0)))
            .show(ui, |ui| {
                cast(ui, 0, Rect::new(40.0, 60.0, 240.0, 150.0), 16.0, 26.0);
                for card in 0..k.cards {
                    let at = Rect::new(10.0 + 70.0 * card as f32, 16.0, 40.0, 30.0);
                    cast(ui, 1 + card, at, 4.0, 8.0);
                }
            });
    });
}

/// The scene's picture, a 60 px checker, so it shows where it is drawn past its node.
///
/// # Panics
///
/// If the image does not load, which one of this size does.
pub fn picture(assets: &mut Assets) -> ImageHandle {
    let mut image = Image::from_srgba8(UVec2::splat(60), vec![0; 60 * 60 * 4]).unwrap();
    image.fill_with(|at| {
        let cell = at / 10;
        let on = (cell.x + cell.y) % 2 == 0;
        SrgbaU8::new(if on { 230 } else { 40 }, 120, 60, 255)
    });
    assets.load_image(&image).expect("a 60 px image loads")
}
