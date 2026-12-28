//! What only another palantir crate names. **Not a supported API**; it breaks without notice.

pub use crate::animation::pass_stamp::PassStamp;
pub use crate::cascade::Cascade;
pub use crate::cascade::blur_plan::BlurPlan;
pub use crate::cascade::cascade_key::CascadeKey;
pub use crate::cascade::cascade_source::CascadeSource;
pub use crate::cascade::engine::CascadeEngine;
pub use crate::cascade::plane_backdrop::PlaneBackdrop;
pub use crate::cascade::plane_cascade::PlaneCascade;
pub use crate::clipboard::Clipboard;
pub use crate::clipboard::error::ClipboardError;
pub use crate::clipboard::system_clipboard::{Content, SystemClipboard};
pub use crate::common::bit_set::BitSet;
pub use crate::common::block_arena::BlockArena;
pub use crate::common::clock_sweep::{
    AGE_EVICTIONS_MAX, AGE_SCAN_MAX, ClockSweep, GRACE_FRAMES, Verdict,
};
pub use crate::common::counters::{BenchOnly, TestOnly};
pub use crate::common::expiry_wheel::{ExpiryWheel, TicketSeq};
pub use crate::common::expiry_window::{EXPIRY_FRAMES, ExpiryWindow};
pub use crate::common::flag_set::flag_set;
pub use crate::common::generational_slab::{GenerationalSlab, SlabKey};
pub use crate::common::hash::Hasher;
pub use crate::common::keyed_slab::KeyedSlab;
pub use crate::common::sync::{CondvarExt, MutexExt};
pub use crate::common::tracy::FrameSet;
pub use crate::damage::dirty_backdrops::DirtyBackdrops;
pub use crate::damage::engine::{DamageEngine, DamageInput};
pub use crate::damage::frame_baseline::FrameBaseline;
pub use crate::damage::region::{CollapsedDamage, DAMAGE_RECT_CAP, DamageRegion};
pub use crate::damage::render_plan::RenderPlan;
pub use crate::damage::{Damage, DamageBase};
pub use crate::device::backbuffer_out::BackbufferOut;
pub use crate::device::copy_pitch::CopyPitch;
pub use crate::device::device_floor::DeviceFloor;
pub use crate::device::device_requirements::IMMEDIATES_BYTES;
pub use crate::device::error::SurfaceStartError;
pub use crate::device::gpu::FilledBuffer;
pub use crate::device::gpu_instance::GpuInstance;
pub use crate::device::gpu_paint::gpu_paint_ref::GpuPaintRef;
pub use crate::device::gpu_paint::gpu_views::{GpuViews, RecordedView, ViewContent};
pub use crate::device::pass_traffic::PassTraffic;
pub use crate::device::requested_gpu::GpuRequest;
pub use crate::device::tiler_family::TilerFamily;
pub use crate::diagnostics::gpu_pass_stats::{BackdropTimes, PassCounts};
pub use crate::display::frame_stamp::FrameStamp;
pub use crate::effect::MAX_IMAGE_SLOTS;
pub use crate::effect::contract::{
    BACKDROPS_GROUP, HALO_OVERRIDE, IMAGES_GROUP, TRIANGLE_OVERRIDE, WORDS_GROUP,
};
pub use crate::effect::effect_module::EffectModule;
pub use crate::effect::effect_registry::{ChangesSince, EffectChange, EffectRegistry};
pub use crate::icons::icon_raster_key::IconRasterKey;
pub use crate::icons::icon_rasterizer::IconRasterizer;
pub use crate::icons::icon_registry::IconRegistry;
pub use crate::image_registry::ImageRegistry;
pub use crate::image_registry::image_store::ImageStore;
pub use crate::image_registry::texture_limit::TextureLimit;
pub use crate::input::arranged::Arranged;
pub use crate::input::input_queue::MAX_HELD;
pub use crate::input::listens::Arrival;
pub use crate::layout::Layout;
pub use crate::layout::engine::LayoutEngine;
pub use crate::layout::plane_layout::PlaneLayout;
pub use crate::layout::text::text_runs::TextRuns;
pub use crate::primitives::brush::fill_kind::FillKind;
pub use crate::primitives::brush::gradient::color_ramp::RampColors;
pub use crate::primitives::color::color_model::HUE_BLOCK;
pub use crate::primitives::color::rgba_f16::RgbaF16;
pub use crate::primitives::effect::effect_kind::KindId;
pub use crate::primitives::geometry::circular_arc::{ArcExtent, CircularArc};
pub use crate::primitives::geometry::fit::FitMap;
pub use crate::primitives::geometry::mesh::MeshVertex;
pub use crate::primitives::geometry::rect::EdgeRounding;
pub use crate::primitives::geometry::urect::URect;
pub use crate::primitives::identity::backdrop_key::BackdropKey;
pub use crate::primitives::identity::backdrop_keys::BackdropKeys;
pub use crate::primitives::identity::effect_id::EffectId;
pub use crate::primitives::identity::icon_ref::IconRef;
pub use crate::primitives::identity::texture_id::TextureId;
pub use crate::primitives::identity::widget_id::WidgetIdSet;
pub use crate::primitives::input::interaction::scroll_delta::page_step;
pub use crate::primitives::layout::layout_mode::LayoutMode;
pub use crate::primitives::layout::scroll_axes::ScrollAxes;
pub use crate::primitives::math::libm_ext::{Libm, LibmVec2};
pub use crate::primitives::math::num::F32Px;
pub use crate::primitives::packed::fill_axis::FillAxis;
pub use crate::primitives::packed::half_simd::F16x4;
pub use crate::primitives::paint::antialias::AA_HALF_WIDTH;
pub use crate::primitives::paint::image::image_placement::FitRect;
pub use crate::primitives::paint::material::lens_optics::{
    SPECTRUM_RED, SPECTRUM_SAMPLES, SPECTRUM_VIOLET,
};
pub use crate::primitives::paint::raster_image::RasterOutcome;
pub use crate::primitives::text::interned_text::InternedText;
pub use crate::primitives::wgsl::{FRAME_GROUP, SHAPE_TEMPLATE};
pub use crate::scene::forest::Forest;
pub use crate::scene::node::Node;
pub use crate::scene::node::node_mode::NodeMode;
pub use crate::scene::scrollbars_def::{BarGeometry, PanBand, ScrollBounds, ScrollbarsDef};
pub use crate::scene::tree::Tree;
pub use crate::scene::tree::iter::TreeItem;
pub use crate::scene::tree::node_id::NodeId;
pub use crate::scene::tree::paint_animations::PaintAnimationCursor;
pub use crate::shape::geometry::box_geometry::PlacedBox;
pub use crate::shape::geometry::closed_geometry::PlacedClosed;
pub use crate::shape::geometry::curve_basis::CurveBasis;
pub use crate::shape::geometry::placed_stroke::PlacedStroke;
pub use crate::shape::geometry::stroke_geometry::{
    PolylineColorSpan, PolylineGeometry, StrokeGeometry,
};
pub use crate::shape::geometry::triangle_geometry::PlacedTriangle;
pub use crate::shape::paint::capture_params::CaptureReach;
pub use crate::shape::paint::closed_paint::{ClosedPaint, RecordedRead};
pub use crate::shape::paint::curve_ramp::CurveRamp;
pub use crate::shape::paint::image_source::ImageSource;
pub use crate::shape::paint::lowered_border::LoweredBorder;
pub use crate::shape::paint::lowered_brush::LoweredBrush;
pub use crate::shape::paint::lowered_material::LoweredMaterial;
pub use crate::shape::paint::lowered_paint::LoweredPaint;
pub use crate::shape::paint::lowered_ring::LoweredRing;
pub use crate::shape::paint::lowered_shadow::{LoweredShadow, ShadowGeometry};
pub use crate::shape::paint::lowered_stroke::LoweredStroke;
pub use crate::shape::record::{ShapeRecord, TextAnchor};
pub use crate::shape::record_store::RecordStore;
pub use crate::shape::record_store::recorded_gradient::RecordedGradient;
pub use crate::shape::record_store::recorded_gradients::GradientId;
pub use crate::shape::stroke_bounds::{MITER_LIMIT, StrokeJoints, StrokeReach};
pub use crate::text::font_scan::FontScan;
pub use crate::text::hard_lines::is_hard_break;
pub use crate::text::key::TextShapeKey;
pub use crate::text::raster_edge_max::RasterEdgeMax;
pub use crate::text::request::TextShapeRequest;
pub use crate::text::run_placement::RunPlacement;
pub use crate::text::shaped_ref::ShapedTextRef;
pub use crate::text::shaped_text::ShapedText;
pub use crate::text::subpixel_origin::SubpixelOrigin;
pub use crate::text::text_pos::{TextAffinity, TextPos};
pub use crate::text::{RENDERED_RUN_KEEP_FRAMES, RENDERED_RUN_KEEP_SPREAD_MASK, TEXT_SCALE_STEP};
pub use crate::ui::commands::{Answer, Ask, Command};
pub use crate::ui::frame_asks::{FrameAsks, RecordWake};
pub use crate::ui::frame_cause::FrameCause;
pub use crate::ui::frame_report::{FrameActivity, FrameProcessing, RecordedFrame};
pub use crate::ui::host_facts::HostFacts;
pub use crate::ui::layout_reads::{RowFit, ScrollHold};
pub use crate::ui::record_pass::RecordPass;
pub use crate::ui::resources::{LoadEpochs, UiResources};
pub use crate::ui::routing::dispatcher::Dispatcher;
pub use crate::ui::routing::route::{KeyMatch, On};
pub use crate::ui::window::window_clock::{MAX_ANIMATION_DT, WindowClock};
pub use crate::widget_core::widget::MaterialBox;
pub use crate::window::ime_area::ImeArea;
pub use crate::window::screenshot::{MAX_PENDING_SCREENSHOTS, ScreenshotId, ScreenshotRequest};
pub use crate::window::window_commands::WindowCommands;
pub use crate::window::window_directory::WindowDirectory;
pub use crate::window::window_place::WindowPlace;

pub mod antialias {
    pub use crate::primitives::paint::antialias::turned_reach;
}

pub mod arrow {
    pub use crate::primitives::geometry::arrow::{points, rotated};
}

pub mod clock_sweep {
    pub use crate::common::clock_sweep::GRACE_FRAMES;
}

pub mod contract {
    pub use crate::effect::contract::MATERIAL_FLAG;
}

pub mod corners {
    pub use crate::primitives::geometry::corners::fit;
}

pub mod domain {
    pub use crate::primitives::math::domain::{
        fraction_or, idx, is_approx_zero, is_invisible, is_length, length, length_at_least,
        positive, power_of_two_in, share_of,
    };

    pub mod f64 {
        pub use crate::primitives::math::domain::f64::{bounds, positive, range};
    }
}

pub mod executor {
    pub use crate::common::executor::block_on;
}

pub mod extent {
    pub use crate::text::extent::block_height;
}

pub mod frame_pacing {
    pub use crate::display::frame_pacing::{
        reduced_frame_interval, reduced_frame_slack, refresh_interval,
    };
}

pub mod num {
    pub use crate::primitives::math::num::fast_round;
}

pub mod paint {
    pub use crate::cascade::paint::screens;
}

pub mod text {
    pub use crate::text::paint_slack;
}

pub mod thread {
    pub use crate::common::thread::spawn;
}

pub mod tracy {
    pub use crate::common::tracy::{mark_main_frame, zone};
    #[cfg(feature = "profile-with-tracy")]
    #[expect(
        clippy::module_name_repetitions,
        reason = "`zone!` expands to the crate's own macros by its name"
    )]
    pub use tracy_client;
}

pub mod vec2 {
    pub use crate::primitives::math::domain::vec2::{band_fraction, fraction_or, offset};
}

pub mod wgsl {
    pub use crate::primitives::wgsl::{
        ANTIALIAS, ARC_SEGMENTS, ATLAS_PAGES, CLIP_DEPTH_BITS, COLOR, COMPOSITE, FRAME,
        FRAME_GROUP, GRADIENT_FILL, GRADIENT_LUT, SDF, SHAPE_TEMPLATE, TURN, VIEWPORT,
    };
}
