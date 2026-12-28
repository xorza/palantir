//! What only the tests and benches of other crates reach: fixtures, and what the crate keeps to
//! itself. **Not a supported API**; it breaks without notice.

pub(crate) mod compose_rig;
pub(crate) mod paint_capture;

pub use crate::common::expiry_window::EXPIRY_FRAMES;
pub use crate::device::backbuffer_out::BackbufferOut;
pub use crate::device::copy_pitch::CopyPitch;
pub use crate::device::pass_traffic::PassTraffic;
pub use crate::gpu::atlas::atlas_format::{AtlasFormat, PerFormat};
pub use crate::gpu::atlas::atlas_textures::move_draw::{MoveDraw, MoveRect, MoveRun};
pub use crate::gpu::atlas::atlas_textures::{AtlasTextures, texture_format};
pub use crate::gpu::atlas::page_list::move_budget::MoveBudget;
pub use crate::gpu::atlas::page_list::{PageList, PageListConfig};
pub use crate::gpu::atlas::page_slots::PageSlots;
pub use crate::gpu::atlas::row_texture::RowTexture;
pub use crate::gpu::atlas::scratch_cache::ScratchId;
pub use crate::gpu::atlas::tenant::Tenant;
pub use crate::gpu::atlas::{AtlasPool, PoolConfig};
pub use crate::gpu::atlas_memory::{AtlasMemory, AtlasUse, Bytes};
pub use crate::gpu::backdrop::backdrop_blur::{BackdropBlur, BlurJob, LEVEL_FORMAT, ResultTarget};
pub use crate::gpu::backdrop::backdrops::{
    BackdropFrame, BackdropSlot, Backdrops, Kept, RESULTS, ResultKey, SpectrumCell, held_clear,
};
pub use crate::gpu::bench_gpu::{BenchAdapter, BenchGpu, PassTimer, TARGET_FORMAT, Timing};
pub use crate::gpu::frame::schedule::RunSpan;
pub use crate::gpu::frame::schedule::internals::WalkCounts;
pub use crate::gpu::pipeline::atlas_binding::{AtlasGroup, AtlasSlots};
pub use crate::gpu::pipeline::clip_variant::{ClipVariant, Clipping};
pub use crate::gpu::pipeline::curve_pipeline::{
    CURVE_IDXS, CurvePipeline, IDXS_PER_INSTANCE, UNIQUE_VERTICES_PER_INSTANCE,
};
pub use crate::gpu::pipeline::effect_pipeline::backdrop_groups::ResultTexture;
pub use crate::gpu::pipeline::effect_pipeline::wgpu_effect_store::{
    FormatEffects, WgpuEffectStore,
};
pub use crate::gpu::pipeline::frame_variant::FrameVariant;
pub use crate::gpu::pipeline::pass_recorder::PassRecorder;
pub use crate::gpu::pipeline::quad_pipeline::QuadPipeline;
pub use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacements;
pub use crate::gpu::pipeline::quad_pipeline::cutout_plan::{BakeTable, CutoutKey};
pub use crate::gpu::pipeline::quad_pipeline::cutout_tables::CutoutTables;
pub use crate::gpu::pipeline::quad_pipeline::quad_draw::QuadDraw;
pub use crate::gpu::pipeline::raster_pipeline::raster_quad::{RasterQuad, SpunRasterQuad};
pub use crate::gpu::pipeline::raster_pipeline::{RasterDraws, RasterPipeline, RasterVariants};
pub use crate::gpu::pipeline::viewport_push::ViewportPush;
pub use crate::gpu::raster::text_backend::encode::cache::internals::{ChurnBench, SweepBench};
pub use crate::gpu::raster::text_backend::{TextBackend, TextBatchInput};
pub use crate::gpu::resource::frame_group::FrameGroup;
pub use crate::gpu::resource::gpu_ctx::{GpuCtx, RowCopy};
pub use crate::gpu::resource::map_state::MapState;
pub use crate::gpu::resource::shader_body::ShaderBody;
pub use crate::gpu::resource::shelf_packer::ShelfPacker;
pub use crate::gpu::resource::upload_staging::UploadStaging;
pub use crate::gpu::resource::wgpu_image_store::{BAND_USAGE, FRAME_SHARE_BYTES, USAGE};
pub use crate::gpu::surface::texel_readback::TexelReadback;
pub use crate::gpu::test_gpu::{
    TestGpu, headless_test_adapter, headless_test_gpu, isolated_headless_test_gpu,
};
pub use crate::gpu::texel::TargetSpec;
pub use crate::internals::compose_rig::ComposeRig;
pub use crate::internals::paint_capture::{PaintCall, PaintCapture};
pub use crate::renderer::backdrop_captures::{BackdropTicket, TicketResult};
pub use crate::renderer::frontend::composer::rect_grid::RectGrid;
pub use crate::renderer::frontend::composer::tile_index::{TILE_CAP, TILE_SIZE};
pub use crate::renderer::frontend::encoder::Encoder;
pub use crate::renderer::frontend::encoder::gradient_resolver::GradientResolver;
pub use crate::renderer::frontend::paint_sink::{DrawAnimation, PaintSink};
pub use crate::renderer::frontend::payload::brush_source::BrushSource;
pub use crate::renderer::frontend::payload::draw_closed_payload::DrawClosedPayload;
pub use crate::renderer::frontend::payload::draw_closed_payload::closed_effect::{
    ClosedEffect, EffectCaptureDraw, EffectRead,
};
pub use crate::renderer::frontend::payload::draw_closed_payload::closed_fill::ClosedFill;
pub use crate::renderer::frontend::payload::draw_closed_payload::closed_image::ClosedImage;
pub use crate::renderer::frontend::payload::draw_icon_payload::DrawIconPayload;
pub use crate::renderer::frontend::payload::draw_mesh_payload::DrawMeshPayload;
pub use crate::renderer::frontend::payload::draw_shadow_payload::DrawShadowPayload;
pub use crate::renderer::frontend::payload::draw_stroke_payload::{
    DrawStrokePayload, PolylinePath, StrokePath,
};
pub use crate::renderer::frontend::payload::draw_text_payload::DrawTextPayload;
pub use crate::renderer::frontend::payload::push_clip_payload::PushClipPayload;
pub use crate::renderer::frontend::payload::resolved_gradient::ResolvedGradient;
pub use crate::renderer::frontend::payload::spin::Spin;
pub use crate::renderer::render_buffer::backdrop_row::{
    BackdropCapture, BackdropRow, BackdropSource,
};
pub use crate::renderer::render_buffer::clip_chain::ClipChain;
pub use crate::renderer::render_buffer::curve_instance::{CurveInstance, SEGMENTS_PER_INSTANCE};
pub use crate::renderer::render_buffer::draw_run::{DrawRun, Lane};
pub use crate::renderer::render_buffer::effect_draw_row::{EffectInstance, EffectKey};
pub use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
pub use crate::renderer::render_buffer::gpu_fill::GpuFill;
pub use crate::renderer::render_buffer::icon_draw_row::IconDrawRow;
pub use crate::renderer::render_buffer::image_draw_row::{ImageDrawRow, ImageInstance};
pub use crate::renderer::render_buffer::image_flags::ImageFlags;
pub use crate::renderer::render_buffer::mesh_draw_row::{MeshDrawRow, MeshInstance};
pub use crate::renderer::render_buffer::paint_tier::PaintTier;
pub use crate::renderer::render_buffer::quad_draw_row::{QuadDrawRow, QuadInstance, QuadKey};
pub use crate::renderer::render_buffer::rounded_clip::RoundedClip;
pub use crate::renderer::render_buffer::shape_form::ShapeForm;
pub use crate::renderer::render_buffer::template_cover::TemplateCover;
pub use crate::renderer::render_buffer::text_draw_row::{TextClip, TextDrawRow};
pub use crate::renderer::row_table::bake::LUT_ROW_TEXELS;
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

pub mod shape_template {
    pub use crate::gpu::pipeline::shape_template::CONSTANT;
}

pub mod texel {
    pub use crate::gpu::texel::{extent, origin};
}
