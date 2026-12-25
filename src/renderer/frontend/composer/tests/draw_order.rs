//! What a frame's run list owes whatever its draws: seeded lists of every kind, checked against the
//! pixels each draw paints, worked out here from its rect and its clips alone.

use crate::common::span::Span;
use crate::internals::paint_capture::PaintCapture;
use crate::internals::seeded_rng::SeededRng;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::urect::URect;
use crate::primitives::identity::texture_id::TextureId;
use crate::renderer::frontend::composer::tests::quad_builder::QuadBuilder;
use crate::renderer::frontend::composer::tests::support::{
    TestPolyline, clip, clip_rounded, effect_payload, icon_payload, image_payload, mesh_payload,
    params, run, text_payload,
};
use crate::renderer::frontend::paint_sink::{DrawAnimation, PaintSink};
use crate::renderer::frontend::payload::spin::Spin;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_buffer::draw_run::{DrawRun, Lane};
use crate::renderer::render_buffer::paint_tier::PaintTier;
use crate::renderer::render_buffer::text_draw_row::TextClip;
use crate::shape::record_store::RecordStore;
use glam::{UVec2, Vec2};
use std::f32::consts::FRAC_1_SQRT_2;

const SIDE: u16 = 128;
const SURFACE: URect = URect::new(0, 0, SIDE as u32, SIDE as u32);

#[derive(Clone, Copy, Debug)]
enum Kind {
    Quad,
    Text,
    Mesh,
    Image,
    Icon,
    Curve,
    Effect,
}

const KINDS: [Kind; 7] = [
    Kind::Quad,
    Kind::Text,
    Kind::Mesh,
    Kind::Image,
    Kind::Icon,
    Kind::Curve,
    Kind::Effect,
];

/// One draw as it was recorded: its place in the list is its id.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    /// Pixels it paints all of before any clip: its rect, or the square inside every turn of it.
    solid: Rect,
    clip: URect,
}

impl Drawn {
    /// The part of [`Self::solid`] on the surface inside `cut`.
    fn within(self, cut: URect) -> Option<URect> {
        let (min, max) = (self.solid.min.ceil(), self.solid.max().floor());
        let inside = Rect::from_min_max(min, max).intersect(Rect::from(cut))?;
        Some(URect::covering(inside)).filter(|pixels| !pixels.is_paint_empty())
    }
}

/// The draw a color carries: one past its id over 255 in red, as an effect of no opacity draws
/// nothing, and half see-through, so nothing is pruned.
fn color_of(id: usize) -> RgbaF32 {
    RgbaF32::new((id + 1) as f32 / 255.0, 1.0, 1.0, 0.5)
}

#[expect(clippy::cast_sign_loss, reason = "a color's red is not negative")]
fn id_of(red: f32) -> usize {
    (red * 255.0).round() as usize - 1
}

fn record(
    b: &mut PaintCapture,
    store: &mut RecordStore,
    id: usize,
    kind: Kind,
    rect: Rect,
    turn: Option<f32>,
) {
    let spin = turn.map(|angle| Spin {
        pivot: rect.center(),
        angle,
    });
    let animation = DrawAnimation { alpha: 1.0, spin };
    let color = color_of(id);
    let tint = color.to_f16();
    match kind {
        Kind::Quad => {
            let quad = QuadBuilder::new(rect).solid(color);
            spin.map_or(quad, |spin| quad.turned_about(spin.pivot, spin.angle))
                .draw(b);
        }
        Kind::Text => {
            let mut text = text_payload(rect, Spacing::ZERO);
            text.color = tint;
            b.draw(text, animation);
        }
        Kind::Mesh => {
            let mut mesh = mesh_payload(rect);
            mesh.tint = tint;
            b.draw(mesh, animation);
        }
        Kind::Image => {
            let mut image = image_payload(rect, TextureId(1));
            image.paint.tint = tint;
            b.draw(image, animation);
        }
        Kind::Icon => {
            let mut icon = icon_payload(rect);
            icon.tint = tint;
            b.draw(icon, animation);
        }
        Kind::Curve => {
            let y = rect.center().y;
            let ends = [Vec2::new(rect.min.x, y), Vec2::new(rect.max().x, y)];
            let line = TestPolyline::new(&ends, rect.size.h).color(color);
            spin.map_or(line, |spin| line.turned(spin)).record(b, store);
        }
        Kind::Effect => {
            let mut effect = effect_payload(rect);
            effect.paint.opacity = color.r;
            b.draw(effect, animation);
        }
    }
}

/// Record a list of `count` draws under clips nested up to three deep, a quarter of them turned.
/// Where `crowd` is set, all but the last few are of that kind, which passes the 32 rects a kind
/// is searched one by one up to.
fn record_list(rng: &mut SeededRng, b: &mut PaintCapture, store: &mut RecordStore) -> Vec<Drawn> {
    let crowd = (rng.below(4) == 0).then(|| KINDS[rng.below(7) as usize]);
    let count = match crowd {
        Some(_) => 40,
        None => usize::from(rng.within(2, 40)),
    };
    let mut clips = vec![SURFACE];
    let mut drawn = Vec::new();
    while drawn.len() < count {
        let (x, y) = (
            f32::from(rng.within(0, SIDE + 16)) - 16.0,
            f32::from(rng.within(0, SIDE + 16)) - 16.0,
        );
        match rng.below(12) {
            0 if clips.len() < 4 => {
                let rect = Rect::new(
                    x,
                    y,
                    f32::from(rng.within(20, SIDE)),
                    f32::from(rng.within(20, SIDE)),
                );
                let outer = clips[clips.len() - 1];
                clips.push(URect::covering(rect.clamp_to(Rect::from(outer))));
                if rng.below(4) == 0 {
                    clip_rounded(b, rect, Corners::all(6.0));
                } else {
                    clip(b, rect);
                }
            }
            1 if clips.len() > 1 => {
                clips.pop();
                b.pop_clip();
            }
            _ => {
                let id = drawn.len();
                let kind = crowd
                    .filter(|_| id < 34)
                    .unwrap_or_else(|| KINDS[rng.below(7) as usize]);
                let rect = Rect::new(
                    x,
                    y,
                    f32::from(rng.within(2, 40)),
                    f32::from(rng.within(2, 40)),
                );
                let turn = (rng.below(4) == 0).then(|| f32::from(rng.within(1, 300)) / 100.0);
                let solid = if turn.is_some() {
                    let half = rect.size.w.min(rect.size.h) * 0.5 * FRAC_1_SQRT_2;
                    Rect::from_min_max(rect.center() - half, rect.center() + half)
                } else {
                    rect
                };
                record(b, store, id, kind, rect, turn);
                drawn.push(Drawn {
                    solid,
                    clip: clips[clips.len() - 1],
                });
            }
        }
    }
    for _ in 1..clips.len() {
        b.pop_clip();
    }
    drawn
}

/// The draw the row `row` of `lane` paints.
fn drawn_by(buf: &RenderBuffer, lane: Lane, row: usize) -> usize {
    let red = |tint| RgbaF32::from(tint).r;
    id_of(match lane {
        Lane::Quad => red(buf.quads.instance()[row].fill),
        Lane::Text => red(buf.texts[row].color),
        Lane::Tier(PaintTier::Mesh) => red(buf.meshes.instance()[row].tint),
        Lane::Tier(PaintTier::Image) => red(buf.images.instance()[row].tint),
        Lane::Tier(PaintTier::Icon) => red(buf.icons[row].color),
        Lane::Tier(PaintTier::Curve) => red(buf.curves[row].color0),
        Lane::Tier(PaintTier::Effect) => buf.effects.instance()[row].opacity,
    })
}

/// What cuts the row `row` of `run`: its scissor, and for a run of glyphs its own bounds.
fn cut_of(buf: &RenderBuffer, run: &DrawRun, row: usize) -> URect {
    let scissor = run.scissor.unwrap_or(SURFACE);
    let text = (run.lane == Lane::Text).then(|| &buf.texts[row]);
    match text {
        Some(text) if text.spin.is_none() && text.reach == TextClip::Cut => {
            scissor.clamp_to(text.bounds)
        }
        _ => scissor,
    }
}

/// Whatever the composer batches, each draw paints what it would alone and over what was recorded
/// before it: it stands in one run, whose scissor cuts it where its clips do and whose bounds hold
/// its pixels, and of two draws that share a pixel the earlier one's rows come first.
#[test]
fn overlapping_draws_keep_their_order() {
    let mut shared = 0;
    for seed in 1..=2000 {
        let mut drawn = Vec::new();
        let buf = run(
            |b, store| drawn = record_list(&mut SeededRng::new(seed), b, store),
            &params(1.0, UVec2::splat(u32::from(SIDE))),
        );
        // Per draw, the run it stands in and its rows there.
        let mut places: Vec<Option<(usize, Span)>> = vec![None; drawn.len()];
        for (nth, run) in buf.runs.iter().enumerate() {
            for row in run.rows.range() {
                let id = drawn_by(&buf, run.lane, row);
                let at = || format!("seed {seed}, draw {id} {:?} in {run:?}", drawn[id]);
                let place = places[id].get_or_insert_with(|| (nth, Span::new(row as u32, 0)));
                assert_eq!(place.0, nth, "a second run: {}", at());
                place.1.len += 1;
                let shown = drawn[id].within(drawn[id].clip);
                assert_eq!(drawn[id].within(cut_of(&buf, run, row)), shown, "{}", at());
                if let Some(shown) = shown {
                    assert_eq!(shown.clamp_to(run.bounds), shown, "{}", at());
                }
            }
        }
        for (later, over) in drawn.iter().enumerate() {
            let Some(top) = over.within(over.clip) else {
                continue;
            };
            let place = places[later];
            assert!(
                place.is_some(),
                "seed {seed}: no run draws {later} {over:?}"
            );
            for (earlier, under) in drawn[..later].iter().enumerate() {
                let overlaps = under
                    .within(under.clip)
                    .is_some_and(|bottom| bottom.intersects(top));
                if overlaps {
                    shared += 1;
                    let order =
                        |place: Option<(usize, Span)>| place.map(|(run, rows)| (run, rows.start));
                    assert!(
                        order(places[earlier]) < order(place),
                        "seed {seed}: {earlier} {under:?} paints after {later} {over:?}"
                    );
                }
            }
        }
    }
    assert!(shared > 10_000, "premise: {shared} pairs share a pixel");
}
