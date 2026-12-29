//! What only another palantir crate names. **Not a supported API**; it breaks without notice.

pub use crate::device::ahead_builds::AheadBuilds;
pub use crate::device::device_floor::DeviceFloor;
pub use crate::device::error::SurfaceStartError;
pub use crate::gpu::frame::gpu_timings::FrameTiming;
pub use crate::gpu::frame::submission::{FrameOverlay, Route, Submission};
pub use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
pub use crate::gpu::pipeline::quad_pipeline::cutout_plan::Census;
pub use crate::gpu::render_owner_id::{RenderOwnerId, RenderOwners};
pub use crate::gpu::resource::texture_binding::TextureBinding;
pub use crate::gpu::resource::wgpu_image_store::WgpuImageStore;
pub use crate::gpu::surface::capture::Capture;
pub use crate::gpu::surface::owned_target::OwnedTarget;
pub use crate::gpu::surface::present_damage::PresentDamage;
pub use crate::gpu::surface::surface_manager::{
    FirstWindow, HostGpuConfig, SurfaceManager, SurfaceStartup,
};
pub use crate::gpu::surface::window_surface::{
    Acquired, SurfaceFrame, TargetContents, WindowSurface,
};
pub use crate::gpu::wgpu_backend::WgpuBackend;
pub use crate::gpu::wgpu_backend::backend_resources::BackendResources;
pub use crate::gpu::wgpu_backend::render_stream::RenderStream;
pub use crate::renderer::backdrop_captures::{BackdropCaptures, BackdropDamage, Settled};
pub use crate::renderer::frontend::{BuildPlan, FrameScene, Frontend};
pub use crate::renderer::render_buffer::RenderBuffer;
pub use crate::renderer::repaint_scissors::RepaintScissors;
pub use crate::renderer::row_table::RowTable;

pub mod device_requirements {
    pub use crate::device::device_requirements::met_by;
}

pub mod gpu {
    pub use crate::device::gpu::{poll, wait_until};
}

pub mod render_target {
    pub use crate::gpu::surface::render_target::{format, gives_copy, size};
}
