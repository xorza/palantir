use crate::gpu::pipeline::quad_pipeline::{ExtraSpans, QuadExtras, QuadPipeline};
use crate::renderer::render_buffer::quad_draw_row::QuadInstance;
use palantir_core::{Rect, RgbaF32, Span, Spread};

/// Extras follow the frame's 3 quads in order: the clear at 3, the outline at 4; no dim takes no
/// instance. A frame with none lays nothing and its clear reads `None`.
#[test]
fn extras_follow_the_quads_in_order() {
    let quad = |x: f32| QuadInstance::of_rect(Rect::new(x, 0.0, 1.0, 1.0));
    let mut tail = Vec::new();
    let spans = ExtraSpans::lay(
        3,
        QuadExtras {
            clear: Some(quad(3.0)),
            dim: None,
            outlines: &[quad(4.0)],
        },
        &mut tail,
    );
    assert_eq!(
        spans,
        ExtraSpans {
            clear: Some(3),
            dim: None,
            outlines: Span::new(4, 1),
        }
    );
    assert_eq!(
        tail.iter().map(|q| q.header.rect.min.x).collect::<Vec<_>>(),
        [3.0, 4.0]
    );
    let spans = ExtraSpans::lay(3, QuadExtras::default(), &mut tail);
    assert!(tail.is_empty());
    assert_eq!(spans.clear, None);
    assert_eq!(spans.outlines.len, 0);
}

/// A shadow builds a pipeline for each set of open mask slots it is asked for, and no others. So do
/// the wide entry and the general one: built over slot 0, neither is built over slot 1 until
/// asked. A fill reads no page, so its one pipeline serves every set.
#[test]
fn a_table_shadow_builds_one_pipeline_a_set_of_mask_slots() {
    use crate::gpu::atlas::atlas_textures::AtlasTextures;
    use crate::gpu::atlas::page_slots::PageSlots;
    use crate::gpu::pipeline::atlas_binding::{AtlasGroup, AtlasSlots};
    use crate::gpu::pipeline::clip_variant::Clipping;
    use crate::gpu::pipeline::frame_variant::FrameVariant;
    use crate::gpu::pipeline::quad_pipeline::QuadVariants;
    use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
    use crate::gpu::pipeline::quad_pipeline::quad_draw::ShadowEntry;
    use crate::gpu::resource::texture_binding::TextureBinding;
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::gpu::texel::TargetFormat;
    use crate::renderer::render_buffer::fill_form::FillForm;

    let gpu = headless_test_gpu();
    let atlas = AtlasGroup::new(&gpu, &AtlasTextures::new(&gpu));
    let layout = atlas.pipeline_layout(&gpu, &TextureBinding::new(&gpu));
    let program = QuadPipeline::new(&gpu, &layout);
    let mut variants = QuadVariants::NONE;
    let tables = QuadDraw::Shadow(ShadowEntry::Tables);
    let fill = QuadDraw::Fill(FillForm::BOX_SOLID);
    let target = |mask| {
        FrameVariant {
            clipping: Clipping::Off,
            slots: AtlasSlots {
                mask,
                color: PageSlots::FIRST,
            },
        }
        .target(TargetFormat::RGBA8_SRGB.get())
    };
    for slots in PageSlots::all() {
        program.ensure_draw(&mut variants, &gpu, target(slots), tables);
        for other in PageSlots::all() {
            assert_eq!(
                variants.is_built(tables, Clipping::Off, other),
                other.idx() <= slots.idx(),
                "built through {slots:?}, asking {other:?}"
            );
        }
    }
    let second = PageSlots::new(0b10);
    for entry in [ShadowEntry::TablesWide, ShadowEntry::General] {
        let shadow = QuadDraw::Shadow(entry);
        program.ensure_draw(&mut variants, &gpu, target(PageSlots::FIRST), shadow);
        assert!(variants.is_built(shadow, Clipping::Off, PageSlots::FIRST));
        assert!(
            !variants.is_built(shadow, Clipping::Off, second),
            "{entry:?} over slot 0 reads no table on slot 1"
        );
        program.ensure_draw(&mut variants, &gpu, target(second), shadow);
        assert!(variants.is_built(shadow, Clipping::Off, second));
    }
    program.ensure_draw(&mut variants, &gpu, target(PageSlots::FIRST), fill);
    for slots in PageSlots::all() {
        assert!(variants.is_built(fill, Clipping::Off, slots));
    }
}

/// Each fill form's pipeline is labeled by its own shape and brush.
#[test]
fn each_fill_form_labels_its_shape_and_brush() {
    use crate::gpu::pipeline::quad_pipeline::draw_label;
    use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
    use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
    use crate::renderer::render_buffer::shape_form::ShapeForm;

    for form in FillForm::ALL {
        let shape = match form.shape() {
            ShapeForm::Box => "box",
            ShapeForm::Triangle => "triangle",
            ShapeForm::Rect => unreachable!("no fill draws a rect"),
        };
        let brush = match form.brush() {
            FillBrush::Solid => "solid",
            FillBrush::Gradient => "gradient",
        };
        assert_eq!(
            draw_label(QuadDraw::Fill(form)),
            format!("palantir.quad.pipeline.{shape}_{brush}"),
        );
    }
}

/// A fill is transparent, and its template's interior collapses, at an alpha of zero of either
/// sign whatever its color; the smallest f16 above zero, `2⁻²⁴ ≈ 5.96e-8`, and an opaque fill
/// paint. Run on the GPU over the instance's packing.
#[test]
fn a_transparent_fill_is_its_alpha_at_zero() {
    const PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<vec2<u32>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<u32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
probe_out[id.x] = u32(fill_is_transparent(probe_in[id.x]));
}
";
    let pack = |color: RgbaF32| bytemuck::cast::<_, [u32; 2]>(color.to_f16());
    let smallest = RgbaF32::new(0.0, 0.0, 0.0, 5.960_464_5e-8);
    let cases = [
        (RgbaF32::TRANSPARENT, 1),
        (RgbaF32::new(1.0, 0.5, 0.25, 0.0), 1),
        (RgbaF32::new(0.0, 0.0, 0.0, -0.0), 1),
        (smallest, 0),
        (RgbaF32::new(0.2, 0.4, 0.6, 1.0), 0),
    ];
    let inputs: Vec<[u32; 2]> = cases.iter().map(|&(color, _)| pack(color)).collect();
    let got: Vec<u32> = QuadPipeline::SHADER.probe(PROBE, &inputs);
    let want: Vec<u32> = cases.iter().map(|&(_, want)| want).collect();
    assert_eq!(got, want);
}

const SPREAD_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<vec2<f32>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<f32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_apply_spread(q.x, u32(q.y));
}
";

/// Each spread folds a parameter past `0..=1` back in, on the GPU: `Pad` holds it at the nearer
/// end, `Repeat` starts over, and `Reflect` runs start to end first and back after, as SVG 2
/// defines it, so 1.5 reads 0.5 on the way back and 2 the start again. Within 1e-6, the rounding of
/// the f32 products.
#[test]
fn a_spread_folds_the_parameter_past_its_ends() {
    let cases = [
        (Spread::Reflect, -0.25, 0.25),
        (Spread::Reflect, 0.0, 0.0),
        (Spread::Reflect, 0.25, 0.25),
        (Spread::Reflect, 1.0, 1.0),
        (Spread::Reflect, 1.25, 0.75),
        (Spread::Reflect, 2.0, 0.0),
        (Spread::Repeat, -0.25, 0.75),
        (Spread::Repeat, 0.25, 0.25),
        (Spread::Repeat, 1.25, 0.25),
        (Spread::Pad, -0.25, 0.0),
        (Spread::Pad, 0.25, 0.25),
        (Spread::Pad, 1.25, 1.0),
    ];
    let inputs: Vec<[f32; 2]> = cases
        .iter()
        .map(|&(spread, t, _)| [t, f32::from(spread as u8)])
        .collect();
    let got: Vec<f32> = QuadPipeline::SHADER.probe(SPREAD_PROBE, &inputs);
    for ((spread, t, want), got) in cases.iter().zip(got) {
        assert!(
            (got - want).abs() <= 1e-6,
            "{spread:?} at {t}: {got} against {want}"
        );
    }
}

const LINEAR_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 2>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<f32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_linear_t(q[0].xy, q[1]);
}
";

/// A linear gradient's parameter on the GPU holds its end stops past the box, where the antialiased
/// rim reads: left to right, 1/400 of the box out is 0 on the left and 1 on the right. Right to
/// left, the direction `(-1, 0)` runs from the projection -1 to 0, so 0.25 along the box reads
/// `(-0.25 + 1) / 1 = 0.75`.
#[test]
fn a_linear_gradient_holds_its_ends_past_the_box() {
    let (right, left) = ([1.0, 0.0, 0.0, 1.0], [-1.0, 0.0, -1.0, 0.0]);
    let cases = [
        (right, -0.0025, 0.0),
        (right, 0.0, 0.0),
        (right, 0.25, 0.25),
        (right, 1.0, 1.0),
        (right, 1.0025, 1.0),
        (left, -0.0025, 1.0),
        (left, 0.25, 0.75),
        (left, 1.0025, 0.0),
    ];
    let inputs: Vec<[[f32; 4]; 2]> = cases
        .iter()
        .map(|&(axis, x, _)| [[x, 0.5, 0.0, 0.0], axis])
        .collect();
    let got: Vec<f32> = QuadPipeline::SHADER.probe(LINEAR_PROBE, &inputs);
    for ((axis, x, want), got) in cases.iter().zip(got) {
        assert_eq!(got, *want, "{axis:?} at {x}");
    }
}

const RADIAL_PROBE: &str = "
@group(0) @binding(14) var<storage, read> probe_in: array<array<vec4<f32>, 2>>;
@group(0) @binding(15) var<storage, read_write> probe_out: array<f32>;
@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let q = probe_in[id.x];
    probe_out[id.x] = palantir_radial_t(q[0].xy, q[1], u32(q[0].z));
}
";

/// A radial gradient's parameter on the GPU: the distance from its center over its radius, spread,
/// so at `(1, 0.5)` from a center `(0.5, 0.5)` a radius of 1 reads 0.5 and one of 0.25 past the end,
/// 1 under `Pad` and `fract(2) = 0` under `Repeat`. A radius of 0 on either axis leaves an ellipse of
/// no area, so every point, its center too, is past the last stop whatever the spread: 1.
#[test]
fn a_radial_gradient_of_no_radius_is_its_last_stop() {
    let (center, right) = ([0.5, 0.5], [1.0, 0.5]);
    let cases = [
        (right, [1.0, 1.0], Spread::Pad, 0.5),
        (right, [0.25, 0.25], Spread::Pad, 1.0),
        (right, [0.25, 0.25], Spread::Repeat, 0.0),
        (center, [0.25, 0.25], Spread::Pad, 0.0),
        (right, [0.0, 0.0], Spread::Pad, 1.0),
        (right, [0.0, 0.0], Spread::Repeat, 1.0),
        (right, [0.0, 0.0], Spread::Reflect, 1.0),
        (center, [0.0, 0.0], Spread::Pad, 1.0),
        (center, [1.0, 0.0], Spread::Pad, 1.0),
    ];
    let inputs: Vec<[[f32; 4]; 2]> = cases
        .iter()
        .map(|&([x, y], [rx, ry], spread, _)| {
            [
                [x, y, f32::from(spread as u8), 0.0],
                [center[0], center[1], rx, ry],
            ]
        })
        .collect();
    let got: Vec<f32> = QuadPipeline::SHADER.probe(RADIAL_PROBE, &inputs);
    for ((at, radius, spread, want), got) in cases.iter().zip(got) {
        assert!(
            (got - want).abs() <= 1e-6,
            "{at:?}, radius {radius:?}, {spread:?}: {got} against {want}"
        );
    }
}
