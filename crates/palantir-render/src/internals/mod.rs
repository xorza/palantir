//! What only the tests and benches of other crates reach: fixtures, and what the crate keeps to
//! itself. **Not a supported API**; it breaks without notice.

pub(crate) mod compose_rig;
pub(crate) mod paint_capture;

pub use crate::common::expiry_window::EXPIRY_FRAMES;
pub use crate::device::backbuffer_out::BackbufferOut;
pub use crate::device::hidden_fragments::HiddenFragments;
pub use crate::device::pass_traffic::PassTraffic;
pub use crate::gpu::atlas::atlas_format::{AtlasFormat, PerFormat};
pub use crate::gpu::atlas::atlas_textures::AtlasTextures;
pub use crate::gpu::atlas::page_list::move_budget::MoveBudget;
pub use crate::gpu::atlas::page_list::{PageList, PageListConfig};
pub use crate::gpu::atlas::tenant::Tenant;
pub use crate::gpu::atlas::{AtlasPool, PoolConfig};
pub use crate::gpu::atlas_memory::{AtlasMemory, AtlasUse, Bytes};
pub use crate::gpu::backdrop::backdrops::{
    BackdropFrame, Backdrops, Kept, RESULTS, ResultKey, held_clear,
};
pub use crate::gpu::bench_gpu::{BenchGpu, Timing};
pub use crate::gpu::pipeline::clip_variant::Clipping;
pub use crate::gpu::pipeline::curve_pipeline::{
    CURVE_IDXS, CurvePipeline, IDXS_PER_INSTANCE, UNIQUE_VERTICES_PER_INSTANCE,
};
pub use crate::gpu::pipeline::effect_pipeline::backdrop_groups::ResultTexture;
pub use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::WgpuEffectStore;
pub use crate::gpu::pipeline::pipeline_key::PipelineKey;
pub use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
pub use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacements;
pub use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
pub use crate::gpu::pipeline::raster_pipeline::RasterForm;
pub use crate::gpu::pipeline::raster_pipeline::raster_quad::{RasterQuad, SpunRasterQuad};
pub use crate::gpu::resource::shader_body::ShaderBody;
pub use crate::gpu::resource::texture_binding::TextureBinding;
pub use crate::gpu::test_gpu::{
    TestGpu, headless_test_adapter, headless_test_gpu, isolated_headless_test_gpu,
    isolated_headless_test_gpu_capped,
};
pub use crate::gpu::texel::TargetSpec;
pub use crate::internals::paint_capture::{PaintCall, PaintCapture};
pub use crate::renderer::backdrop_captures::{BackdropTicket, TicketResult};
pub use crate::renderer::frontend::composer::paint_order::internals::{Closes, GroupCloses};
pub use crate::renderer::frontend::encoder::Encoder;
pub use crate::renderer::frontend::encoder::gradient_resolver::GradientResolver;
pub use crate::renderer::frontend::payload::brush_source::BrushSource;
pub use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
pub use crate::renderer::frontend::payload::draw_closed_payload::closed_effect::{
    EffectCaptureDraw, EffectRead,
};
pub use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
pub use crate::renderer::frontend::payload::draw_closed_payload::closed_image::ClosedImage;
pub use crate::renderer::frontend::payload::draw_icon_payload::DrawIconPayload;
pub use crate::renderer::frontend::payload::draw_mesh_payload::DrawMeshPayload;
pub use crate::renderer::frontend::payload::draw_shadow_payload::DrawShadowPayload;
pub use crate::renderer::frontend::payload::draw_stroke_payload::{DrawStrokePayload, StrokePath};
pub use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
pub use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;
pub use crate::renderer::frontend::payload::resolved_gradient::ResolvedGradient;
pub use crate::renderer::frontend::payload::spin::Spin;
pub use crate::renderer::render_buffer::backdrop_row::{BackdropRow, BackdropSource};
pub use crate::renderer::render_buffer::curve_instance::{CurveInstance, SEGMENTS_PER_INSTANCE};
pub use crate::renderer::render_buffer::draw_run::Lane;
pub use crate::renderer::render_buffer::effect_draw_row::EffectInstance;
pub use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
pub use crate::renderer::render_buffer::icon_draw_row::IconDrawRow;
pub use crate::renderer::render_buffer::image_draw_row::{ImageDrawRow, ImageInstance};
pub use crate::renderer::render_buffer::image_flags::ImageFlags;
pub use crate::renderer::render_buffer::mesh_draw_row::{MeshDrawRow, MeshInstance};
pub use crate::renderer::render_buffer::quad_draw_row::QuadInstance;
pub use crate::renderer::render_buffer::rounded_clip::RoundedClip;
pub use crate::renderer::render_buffer::shape_form::ShapeForm;
pub use crate::renderer::render_buffer::text_draw_row::TextDrawRow;
pub use crate::renderer::row_table::lut_row::LutRow;
pub use crate::renderer::row_table::{RowTableConfig, SOFT_ROWS};

pub mod color_pass {
    pub use crate::gpu::resource::color_pass::begin;
}

pub mod executor {
    pub use crate::common::executor::block_on;
}

pub mod repaint_scissors {
    pub use crate::renderer::repaint_scissors::cull_margin;
}
