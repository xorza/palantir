//! `GpuView` fixture: an app's `GpuPaint` renders into the framework-owned target, composited
//! through the image pipeline.

#![expect(
    clippy::cast_sign_loss,
    reason = "test fixtures cast non-negative sizes, coordinates, indices and color channels"
)]
use palantir::wgpu;

use palantir::glam::UVec2;
use palantir::{
    Configure, GpuFrameCtx, GpuInitCtx, GpuPaint, GpuPainter, GpuView, Panel, SrgbaU8, SystemScale,
    TranslateScale,
};

use crate::fixtures;
use crate::visual_rig::VisualRig;

/// A `GpuPaint` with a real pipeline, depth attachment and draw (as the `cube` showcase), so wgpu validation sees what an app's paint does.
#[derive(Debug, Default)]
struct DepthTriangle {
    last_size: UVec2,
    last_scale_factor: f32,
    last_raster_factor: f32,
}

/// A view's depth attachment and the target texture size it was made for.
struct Depth {
    view: wgpu::TextureView,
    size: wgpu::Extent3d,
}

const TRIANGLE_SHADER: &str = "
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // Oversized triangle covering the whole clip space.
    var p = array<vec2<f32>, 3>(vec2(-1.0, -3.0), vec2(-1.0, 1.0), vec2(3.0, 1.0));
    return vec4<f32>(p[i], 0.5, 1.0);
}
@fragment
fn fs() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 1.0, 0.0, 1.0);
}
";

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

impl GpuPaint for DepthTriangle {
    /// The side of the square it draws, in logical px, `None` for the whole target.
    type Params = Option<f32>;
    type Shared = wgpu::RenderPipeline;
    type View = Option<Depth>;

    fn init(&mut self, ctx: &GpuInitCtx<'_>) -> wgpu::RenderPipeline {
        let device = ctx.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("visual.gpu_view.triangle.shader"),
            source: wgpu::ShaderSource::Wgsl(TRIANGLE_SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("visual.gpu_view.triangle.pipeline_layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("visual.gpu_view.triangle.pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: ctx.target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    fn paint(
        &mut self,
        pipeline: &mut wgpu::RenderPipeline,
        depth: &mut Option<Depth>,
        logical_square: &Option<f32>,
        ctx: &mut GpuFrameCtx<'_>,
    ) {
        self.last_size = ctx.physical_size;
        self.last_scale_factor = ctx.scale_factor;
        self.last_raster_factor = ctx.raster_factor;
        // Depth matches the target texture, which can be larger than `physical_size`, like the cube.
        let target_size = ctx.target.texture().size();
        if depth.as_ref().map(|depth| depth.size) != Some(target_size) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("visual.gpu_view.triangle.depth"),
                size: target_size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            *depth = Some(Depth {
                view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
                size: target_size,
            });
        }
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("visual.gpu_view.triangle.pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: ctx.target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    // Clear the whole capacity target to BLUE; slack outside `physical_size` must not show in the composite.
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLUE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth.as_ref().unwrap().view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let viewport = logical_square.map_or(ctx.physical_size, |logical_side| {
            UVec2::splat((logical_side * ctx.raster_factor).round().max(1.0) as u32)
                .min(ctx.physical_size)
        });
        let (w, h) = (viewport.x.max(1), viewport.y.max(1));
        pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, w, h);
        pass.set_pipeline(pipeline);
        pass.draw(0..3, 0..1);
    }
}

fn triangle(rig: &VisualRig) -> GpuPainter<DepthTriangle> {
    rig.host.assets().load_painter(DepthTriangle::default())
}

/// Two views of one painter, side by side in one frame, each draw by their own params: the left a
/// 16 px square in its corner, the right the whole of it.
#[test]
fn two_views_of_one_painter_each_show_their_own_params() {
    let mut rig = VisualRig::new(UVec2::new(64, 32));
    let painter = triangle(&rig);
    let image = rig
        .frame(|ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                for (i, square) in [Some(16.0), None].into_iter().enumerate() {
                    GpuView::new(&painter, square)
                        .id_salt(i)
                        .size(32.0)
                        .show(ui);
                }
            });
        })
        .image;
    let (green, blue) = (SrgbaU8::rgb(0, 255, 0), SrgbaU8::rgb(0, 0, 255));
    for (x, y, want) in [
        (8, 8, green),
        (24, 24, blue),
        (40, 8, green),
        (56, 24, green),
    ] {
        fixtures::assert_px(
            image.texel(UVec2::new(x, y)),
            want,
            format_args!("pixel ({x},{y})"),
        );
    }
}

/// A `GpuView` the window clips reaches the screen through its capacity crop. A 64×200 view in a
/// 64×50 window shows 64×50, and the clipped height buckets to 64, so 14 rows of BLUE slack the
/// paint never covers; the composite must sample `used/capacity` and read green throughout.
#[test]
fn gpu_view_pipeline_depth_and_capacity_crop() {
    let mut rig = VisualRig::new(UVec2::new(64, 50));
    let painter = triangle(&rig);
    let image = rig
        .frame(|ui| {
            GpuView::new(&painter, None).size((64.0, 200.0)).show(ui);
        })
        .image;
    assert_eq!(painter.read().last_size, UVec2::new(64, 50));
    // (63,49) discriminates: a full [0,1] UV would sample blue slack at texel ≈63.
    for &(x, y) in &[(32u32, 25u32), (63, 49), (0, 49), (63, 0)] {
        fixtures::assert_px(
            image.texel(UVec2::new(x, y)),
            SrgbaU8::rgb(0, 255, 0),
            format_args!("pixel ({x},{y}) is green, not the capacity slack"),
        );
    }
}

/// A view past the device's texture cap is downsampled, so its composite magnifies: a bilinear
/// read near the crop's edge would blend in the BLUE slack below it. A 100 000 px tall view in a
/// 64×64 window shows a few texels per axis, and the clipped height buckets past them.
#[test]
fn gpu_view_magnified_composite_reads_no_slack() {
    let mut rig = VisualRig::new(UVec2::new(64, 64));
    let painter = triangle(&rig);
    let image = rig
        .frame(|ui| {
            GpuView::new(&painter, None)
                .size((64.0, 100_000.0))
                .show(ui);
        })
        .image;
    let shown = painter.read().last_size;
    assert!(
        shown.y < 64 && !shown.y.is_power_of_two(),
        "the fixture needs a magnified composite over a slack row, got {shown}",
    );
    for &(x, y) in &[(32u32, 32u32), (32, 63), (63, 63), (0, 0)] {
        fixtures::assert_px(
            image.texel(UVec2::new(x, y)),
            SrgbaU8::rgb(0, 255, 0),
            format_args!("pixel ({x},{y}) is green, not the capacity slack"),
        );
    }
}

#[test]
fn gpu_view_callback_receives_composed_raster_factor() {
    let mut rig = VisualRig::new(UVec2::new(96, 96));
    let painter = triangle(&rig);
    let image = rig
        .scale(SystemScale::new(2.0).unwrap())
        .frame(|ui| {
            Panel::zstack()
                .auto_id()
                .size(32.0)
                .transform(TranslateScale::from_scale(1.5))
                .show(ui, |ui| {
                    GpuView::new(&painter, Some(16.0)).show(ui);
                });
        })
        .image;

    assert_eq!(painter.read().last_size, UVec2::new(96, 96));
    assert_eq!(painter.read().last_scale_factor, 2.0);
    assert_eq!(painter.read().last_raster_factor, 3.0);

    for &(x, y, expected) in &[
        (36, 36, SrgbaU8::rgb(0, 255, 0)),
        (60, 60, SrgbaU8::rgb(0, 0, 255)),
    ] {
        fixtures::assert_px(
            image.texel(UVec2::new(x, y)),
            expected,
            format_args!("pixel ({x},{y})"),
        );
    }
}
