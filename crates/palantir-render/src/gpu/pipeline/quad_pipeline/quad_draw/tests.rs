use crate::device::hidden_fragments::HiddenFragments;
use crate::gpu::pipeline::quad_pipeline::quad_draw::ShadowEntry;
use crate::gpu::pipeline::quad_pipeline::quad_draw::{
    self, DrawInput, QuadDraw, QuadDraws, ShapeCells,
};
use crate::gpu::pipeline::runs::{Run, Runs};
use crate::renderer::render_buffer::clip_chain::ClipChain;
use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
use crate::renderer::render_buffer::quad_draw_row::{
    QuadDrawRow, QuadDrawRows, QuadInstance, QuadKey,
};
use crate::renderer::render_buffer::shape_form::ShapeForm;
use palantir_core::parts::RgbaF16;
use palantir_core::{Rect, RgbaF32, Span};

fn rows(quads: &[(QuadKey, QuadInstance)]) -> QuadDrawRows {
    let mut rows = QuadDrawRows::default();
    for &(key, instance) in quads {
        rows.push(QuadDrawRow {
            key,
            scissor: None,
            instance,
        });
    }
    rows
}

/// One draw per quad: a shadow takes its entry, or the general one drawn whole, a fill its form.
/// A group's span splits into one run per draw, so two shadows of one entry share a run and two
/// entries do not; `Solid Shadow Solid` stays three.
#[test]
fn each_quad_draws_through_its_form_or_its_shadow_entry() {
    let fill = QuadKey::Fill(FillForm::BOX_SOLID);
    let triangle_form = FillForm::new(ShapeForm::Triangle, FillBrush::Solid);
    let keys = [
        fill,
        QuadKey::Shadow,
        QuadKey::Shadow,
        QuadKey::Shadow,
        QuadKey::Fill(triangle_form),
        fill,
    ];
    let entries = [
        ShadowEntry::General,
        ShadowEntry::Tables,
        ShadowEntry::Tables,
        ShadowEntry::TablesWide,
        ShadowEntry::General,
        ShadowEntry::General,
    ];
    let solid = QuadDraw::Fill(FillForm::BOX_SOLID);
    let quads = rows(&keys.map(|key| (key, QuadInstance::default())));
    let fill_draws = |draws: &mut Vec<QuadDraw>, shadow_cells| -> QuadDraws {
        let input = DrawInput {
            quads: &quads,
            entries: &entries,
            shadow_cells,
            hidden: HiddenFragments::Dropped,
        };
        quad_draw::fill(draws, input)
    };
    let mut draws = Vec::new();
    let taken = fill_draws(&mut draws, ShapeCells::Template);
    assert_eq!(taken.iter().len(), 4);
    assert_eq!(
        taken.iter().collect::<Vec<_>>(),
        [
            solid,
            QuadDraw::Fill(triangle_form),
            QuadDraw::Shadow(ShadowEntry::Tables),
            QuadDraw::Shadow(ShadowEntry::TablesWide),
        ],
        "each draw taken once, in `QuadDraw::ALL` order"
    );
    assert_eq!(
        draws,
        [
            solid,
            QuadDraw::Shadow(ShadowEntry::Tables),
            QuadDraw::Shadow(ShadowEntry::Tables),
            QuadDraw::Shadow(ShadowEntry::TablesWide),
            QuadDraw::Fill(triangle_form),
            solid,
        ]
    );
    let run = |key, start, len| Run {
        key,
        instances: Span::new(start, len),
    };
    let runs: Vec<_> = Runs::new(Span::new(0, 6), |i| draws[i as usize]).collect();
    assert_eq!(
        runs,
        [
            run(solid, 0, 1),
            run(QuadDraw::Shadow(ShadowEntry::Tables), 1, 2),
            run(QuadDraw::Shadow(ShadowEntry::TablesWide), 3, 1),
            run(QuadDraw::Fill(triangle_form), 4, 1),
            run(solid, 5, 1),
        ]
    );

    let taken = fill_draws(&mut draws, ShapeCells::OneQuad);
    let general = QuadDraw::Shadow(ShadowEntry::General);
    assert_eq!(
        taken.iter().collect::<Vec<_>>(),
        [solid, QuadDraw::Fill(triangle_form), general]
    );
    assert_eq!(
        draws[1..4],
        [general; 3],
        "one quad: every shadow the general entry"
    );
    assert_eq!(
        draws[0], solid,
        "a form does not move with the shadows' cells"
    );
}

/// On a device that drops hidden fragments, a solid box draws its core apart from 65536 px² on,
/// whatever its sides, and only where it hides what is under it: opaque, with no rounded clip. A
/// gradient, a triangle and a shadow of that size take their own draws. On a device that shades
/// them each quad draws whole.
#[test]
fn a_large_opaque_box_draws_its_core_apart() {
    let boxed = |w: f32, h: f32, alpha: f32| QuadInstance {
        fill: RgbaF16::of(RgbaF32::srgba(1.0, 1.0, 1.0, alpha)),
        ..QuadInstance::of_rect(Rect::new(3.0, 5.0, w, h))
    };
    let large = boxed(256.0, 256.0, 1.0);
    let mut clipped = large;
    clipped.header.clip = ClipChain::new(Span::new(0, 1));
    let solid = FillForm::BOX_SOLID;
    let gradient = FillForm::new(ShapeForm::Box, FillBrush::Gradient);
    let triangle = FillForm::new(ShapeForm::Triangle, FillBrush::Solid);
    let whole = QuadDraw::Fill;
    let general = QuadDraw::Shadow(ShadowEntry::General);
    // Each quad, its draw whole, and its draw where hidden fragments drop.
    let cases = [
        (QuadKey::Fill(solid), large, whole(solid), QuadDraw::Core),
        (
            QuadKey::Fill(solid),
            boxed(1024.0, 64.0, 1.0),
            whole(solid),
            QuadDraw::Core,
        ),
        (
            QuadKey::Fill(solid),
            boxed(256.0, 255.0, 1.0),
            whole(solid),
            whole(solid),
        ),
        (
            QuadKey::Fill(solid),
            boxed(256.0, 256.0, 0.99),
            whole(solid),
            whole(solid),
        ),
        (QuadKey::Fill(solid), clipped, whole(solid), whole(solid)),
        (
            QuadKey::Fill(gradient),
            large,
            whole(gradient),
            whole(gradient),
        ),
        (
            QuadKey::Fill(triangle),
            large,
            whole(triangle),
            whole(triangle),
        ),
        (QuadKey::Shadow, large, general, general),
    ];
    let quads = rows(&cases.map(|(key, quad, _, _)| (key, quad)));
    let draws_where = |hidden| {
        let mut draws = Vec::new();
        let input = DrawInput {
            quads: &quads,
            entries: &[ShadowEntry::General; 8],
            shadow_cells: ShapeCells::Template,
            hidden,
        };
        let taken = quad_draw::fill(&mut draws, input);
        (draws, taken.iter().any(|draw| draw == QuadDraw::Core))
    };
    let (draws, takes_core) = draws_where(HiddenFragments::Shaded);
    assert_eq!(draws, cases.map(|case| case.2));
    assert!(!takes_core);
    let (draws, takes_core) = draws_where(HiddenFragments::Dropped);
    assert_eq!(draws, cases.map(|case| case.3));
    assert!(takes_core);
}

/// Each draw's index is its place in `ALL`: the four fill forms, the core, then the shadow entries,
/// so each pipeline slot and each bit of a `QuadDraws` is one draw's.
#[test]
fn each_draw_indexes_its_place() {
    for (at, draw) in QuadDraw::ALL.into_iter().enumerate() {
        assert_eq!(draw.idx() as usize, at, "{draw:?}");
    }
    assert_eq!(
        QuadDraw::ALL[4..],
        [
            QuadDraw::Core,
            QuadDraw::Shadow(ShadowEntry::General),
            QuadDraw::Shadow(ShadowEntry::Tables),
            QuadDraw::Shadow(ShadowEntry::TablesWide),
        ]
    );
}
