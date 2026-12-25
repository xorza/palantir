//! The pixel damage oracle: a frame repainted only where damaged must equal the same frame painted in full, bit for bit.
//!
//! Complements the CPU oracle (`internals::oracle`), which checks damage covers changed paint rows; this checks pixels, so it sees what no row describes. Each script runs through two renderers: one repaints damage only, the other is told its target is lost each frame and paints everything.

use std::time::Duration;

use palantir::glam::{UVec2, Vec2};
use palantir::{
    Block, Chrome, ClipMode, Configure, Corners, Fit, FramePaint, Gradient, Image, ImageHandle,
    ImagePaint, Layer, PaintAnimation, PaintRepeat, Panel, Rect, RgbaF32, Shadow, ShadowKind,
    Shape, SizeSpec, Sizing, SrgbaU8, Stroke, Text, TranslateScale, Ui,
};

use crate::goldens;
use crate::visual_rig::{Capture, VisualRig};

const SURFACE: UVec2 = UVec2::new(320, 240);

/// Everything the script can change, one field per mutation kind.
#[derive(Clone, Copy, Debug)]
struct Knobs {
    fill: RgbaF32,
    label: &'static str,
    spin: bool,
    swap_roots: bool,
    fit_none: bool,
    nudge: f32,
    extra: bool,
    hidden: bool,
    /// Small cards whose shadows share one cutout key (`shadows`).
    cards: usize,
    clip: ClipMode,
    clip_radius: f32,
    clip_padding: f32,
    pan: Vec2,
    /// The clock both hosts stand at, which the turning line reads.
    at: Duration,
}

impl Knobs {
    const BASE: Self = Self {
        fill: RgbaF32::srgb(0.2, 0.4, 0.8),
        label: "status: ok",
        spin: false,
        swap_roots: false,
        fit_none: false,
        nudge: 10.0,
        extra: false,
        hidden: false,
        cards: 4,
        clip: ClipMode::Rounded,
        clip_radius: 12.0,
        clip_padding: 5.0,
        pan: Vec2::ZERO,
        at: Duration::ZERO,
    };
}

fn scene(ui: &mut Ui, k: Knobs, picture: &ImageHandle) {
    // Translucent and varying in both axes, so every damaged pixel blends a value of its own over the clear.
    let veil = Gradient::centered_radial([
        RgbaF32::srgba(1.0, 1.0, 1.0, 0.6),
        RgbaF32::srgba(0.3, 0.6, 1.0, 0.05),
    ]);
    Panel::vstack()
        .id_salt("root")
        .size(SizeSpec::FILL)
        .chrome(Chrome::new(veil))
        .gap(4.0)
        .show(ui, |ui| {
            Block::new()
                .id_salt("swatch")
                .size(30.0)
                .chrome(Chrome::new(k.fill))
                .show(ui);
            Text::new(k.label).id_salt("label").show(ui);
            Panel::canvas()
                .id_salt("canvas")
                .size((Sizing::fixed(200.0), Sizing::fixed(30.0)))
                .show(ui, |ui| {
                    Block::new()
                        .id_salt("mover")
                        .at((k.nudge, 5.0))
                        .size(20.0)
                        .chrome(Chrome::new(RgbaF32::srgb(0.9, 0.2, 0.2)))
                        .show(ui);
                });
            Panel::zstack()
                .id_salt("spinner")
                .size((Sizing::fixed(80.0), Sizing::fixed(30.0)))
                .show(ui, |ui| {
                    let line = Shape::line(Vec2::new(10.0, 15.0), Vec2::new(70.0, 15.0));
                    let stroke = Stroke::new(RgbaF32::WHITE, 2.0);
                    if k.spin {
                        if let Some(shape) = ui.add_shape(line, stroke) {
                            shape.animate(
                                PaintAnimation::turn(0.0, 1.0)
                                    .with_started_at(Duration::ZERO)
                                    .with_period(Duration::from_secs(4))
                                    .with_repeat(PaintRepeat::Forever),
                            );
                        }
                    } else {
                        ui.add_shape(line, stroke);
                    }
                });
            Panel::zstack()
                .id_salt("picture")
                .size(30.0)
                .show(ui, |ui| {
                    let fit = if k.fit_none { Fit::Natural } else { Fit::Fill };
                    ui.add_shape(Shape::rect(), ImagePaint::new(picture.clone()).fit(fit));
                });
            if k.extra {
                Block::new()
                    .id_salt("extra")
                    .size(20.0)
                    .chrome(Chrome::new(RgbaF32::srgb(0.3, 0.8, 0.3)))
                    .show(ui);
            }
            let mut maybe = Block::new()
                .id_salt("maybe-hidden")
                .size(20.0)
                .chrome(Chrome::new(RgbaF32::srgb(0.8, 0.8, 0.3)));
            if k.hidden {
                maybe = maybe.hidden();
            }
            maybe.show(ui);
        });
    let order = if k.swap_roots {
        ["front", "back"]
    } else {
        ["back", "front"]
    };
    for name in order {
        let color = if name == "front" {
            RgbaF32::srgb(1.0, 0.5, 0.0)
        } else {
            RgbaF32::srgb(0.0, 0.5, 1.0)
        };
        ui.layer(Layer::Popup)
            .at(Vec2::new(220.0, 30.0))
            .show(|ui| {
                Block::new()
                    .id_salt(name)
                    .size(60.0)
                    .chrome(Chrome::new(color))
                    .show(ui);
            });
    }
    clipped(ui, k);
    shadows(ui, k);
}

/// A clip that paints nothing of its own over a shape on its node and a child, both filling its
/// mask to the corners, so its arcs alone say what shows.
fn clipped(ui: &mut Ui, k: Knobs) {
    ui.layer(Layer::Popup)
        .at(Vec2::new(230.0, 140.0))
        .show(|ui| {
            Panel::canvas()
                .id_salt("clip")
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
                        .id_salt("clip-child")
                        .at((30.0, -5.0))
                        .size(70.0)
                        .chrome(Chrome::new(RgbaF32::srgb(0.7, 0.2, 0.6)))
                        .show(ui);
                });
        });
}

/// Shadows above the scene, each in its own node, so a partial frame culls those its damage misses and plans them from the census: one large (σ = 16, radius 26) whose corners pay for their table alone, and `cards` small ones (σ = 4, radius 8) whose `(8, 4)` table 4 cards pay for and 3 do not (78.7k nodes to shade vs 259.6k to bake per card). A frame repainting one card reads the table through the others' census; adding or removing a card leaves the rest unrepainted under a key that just gained or lost its table.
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
            .id_salt(("shadow", id))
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
            .id_salt("shadows")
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

/// A 60 px checker, so an image drawn past its node shows.
fn picture(h: &VisualRig) -> ImageHandle {
    let mut image = Image::from_srgba8(UVec2::splat(60), vec![0; 60 * 60 * 4]).unwrap();
    image.fill_with(|at| {
        let cell = at / 10;
        let on = (cell.x + cell.y) % 2 == 0;
        SrgbaU8::new(if on { 230 } else { 40 }, 120, 60, 255)
    });
    h.host.ui().load_image(&image).expect("a 60 px image loads")
}

/// Run `script` over [`scene`] after two primed frames, as [`compare`] does.
fn run(name: &str, script: &[Knobs]) {
    run_escalating(name, script, &[]);
}

/// [`run`] where each frame of `escalated` repaints whole, whatever its damage.
fn run_escalating(name: &str, script: &[Knobs], escalated: &[usize]) {
    let frames: Vec<_> = [Knobs::BASE; 2]
        .iter()
        .chain(script)
        .map(|k| (k.at, *k))
        .collect();
    compare(name, &frames, escalated, scene);
}

/// Record `scene` for each of `frames`, a clock and what it draws, and compare every frame: the
/// first paints whole, the second changes nothing, and each after repaints in part, else it would
/// compare a whole frame with a whole frame, but one of `escalated`, whose damage is partial and
/// whose kept pixels would be wrong.
fn compare<K: Copy>(
    name: &str,
    frames: &[(Duration, K)],
    escalated: &[usize],
    mut scene: impl FnMut(&mut Ui, K, &ImageHandle),
) {
    let mut partial = VisualRig::new(SURFACE);
    let mut full = VisualRig::new(SURFACE);
    let (partial_picture, full_picture) = (picture(&partial), picture(&full));
    for (frame, &(at, k)) in frames.iter().enumerate() {
        partial.host.set_time(at);
        full.host.set_time(at);
        let Capture {
            image: repainted,
            paint,
        } = partial.frame(|ui| scene(ui, k, &partial_picture));
        let expected = match frame {
            0 => FramePaint::Full,
            1 => FramePaint::Skip,
            _ if escalated.contains(&frame) => FramePaint::Full,
            _ => FramePaint::Partial,
        };
        assert_eq!(paint, expected, "{name}: frame {frame}");
        full.host.invalidate_target_contents();
        let painted = full.frame(|ui| scene(ui, k, &full_picture)).image;
        // Frame `n` is script entry `n - 2`, after two base frames.
        goldens::assert_same(&format!("{name}_frame_{frame}"), &repainted, &painted);
    }
}

#[test]
fn color_and_text_change() {
    run(
        "damage_oracle_color_and_text_change",
        &[
            Knobs {
                fill: RgbaF32::srgb(0.9, 0.9, 0.1),
                ..Knobs::BASE
            },
            Knobs {
                label: "status: degraded since this morning",
                ..Knobs::BASE
            },
        ],
    );
}

#[test]
fn move_add_hide_and_pan() {
    run(
        "damage_oracle_move_add_hide_and_pan",
        &[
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
    );
}

#[test]
fn image_overflow_and_root_swap() {
    run(
        "damage_oracle_image_overflow_and_root_swap",
        &[
            Knobs {
                fit_none: true,
                ..Knobs::BASE
            },
            Knobs::BASE,
            Knobs {
                swap_roots: true,
                ..Knobs::BASE
            },
            Knobs::BASE,
        ],
    );
}

/// A line starts to turn at 45 degrees, turns to 90 as the clock moves alone, and lies flat again.
#[test]
fn shape_becomes_animated() {
    let half = Duration::from_millis(500);
    run(
        "damage_oracle_shape_becomes_animated",
        &[
            Knobs {
                spin: true,
                at: half,
                ..Knobs::BASE
            },
            Knobs {
                spin: true,
                at: 2 * half,
                ..Knobs::BASE
            },
            Knobs {
                at: 2 * half,
                ..Knobs::BASE
            },
        ],
    );
}

/// The arcs of a clip move while nothing under it does: by its radius, by turning from a rounded
/// clip to a rect and back, and by its padding.
#[test]
fn a_rounded_clip_changes() {
    run(
        "damage_oracle_a_rounded_clip_changes",
        &[
            Knobs {
                clip_radius: 24.0,
                ..Knobs::BASE
            },
            Knobs {
                clip_radius: 24.0,
                clip: ClipMode::Rect,
                ..Knobs::BASE
            },
            Knobs {
                clip_radius: 24.0,
                ..Knobs::BASE
            },
            Knobs {
                clip_radius: 24.0,
                clip_padding: 10.0,
                ..Knobs::BASE
            },
        ],
    );
}

/// Three cards shade their shadow's key and four pay for its table, so the frame that takes a card
/// away, 2, and the one that adds it, 4, repaint whole, as the cards they keep change form.
#[test]
fn a_shadow_key_stops_and_starts_paying() {
    run_escalating(
        "damage_oracle_a_shadow_key_stops_and_starts_paying",
        &[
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
        &[2, 4],
    );
}

/// At a zoom of 8 a block at (2.45, 1.45) of 5 px changes its fill beside a neighbor: its edges
/// land within half a physical pixel of their place, so the damage holds all it paints.
#[test]
fn a_zoomed_block_changes() {
    let block = |id: &'static str, at: Vec2, color: RgbaF32| {
        let block = Block::new().id_salt(id).at(at).size(5.0);
        block.chrome(Chrome::new(color))
    };
    let frames = [
        RgbaF32::srgb(0.2, 0.4, 0.8),
        RgbaF32::srgb(0.2, 0.4, 0.8),
        RgbaF32::srgb(0.9, 0.9, 0.1),
        RgbaF32::srgb(0.2, 0.4, 0.8),
    ]
    .map(|fill| (Duration::ZERO, fill));
    compare(
        "damage_oracle_a_zoomed_block_changes",
        &frames,
        &[],
        |ui, fill, _| {
            Panel::canvas()
                .id_salt("zoomed")
                .size(SizeSpec::FILL)
                .transform(TranslateScale::from_scale(8.0))
                .show(ui, |ui| {
                    block("block", Vec2::new(2.45, 1.45), fill).show(ui);
                    let neighbor = RgbaF32::srgb(0.9, 0.2, 0.2);
                    block("neighbor", Vec2::new(7.45, 1.45), neighbor).show(ui);
                });
        },
    );
}
