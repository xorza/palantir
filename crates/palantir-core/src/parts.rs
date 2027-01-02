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
pub use crate::clipboard::system_clipboard::{Content, SystemClipboard};
pub use crate::common::bit_set::BitSet;
pub use crate::common::block_arena::BlockArena;
pub use crate::common::content_epoch::ContentEpoch;
pub use crate::common::counters::Probe;
pub use crate::common::expiry_wheel::{ExpiryWheel, TicketSeq};
pub use crate::common::flag_set::flag_set;
pub use crate::common::hash::Hasher;
pub use crate::common::load_epochs::LoadEpochs;
pub use crate::common::sync::{CondvarExt, MutexExt};
pub use crate::common::tracy::FrameSet;
pub use crate::common::worker::Worker;
pub use crate::damage::dirty_backdrops::DirtyBackdrops;
pub use crate::damage::engine::{DamageEngine, DamageInput};
pub use crate::damage::frame_baseline::FrameBaseline;
pub use crate::damage::region::{CollapsedDamage, DAMAGE_RECT_CAP, DamageRegion};
pub use crate::damage::{Damage, DamageBase};
pub use crate::diagnostics::gpu_pass_stats::{BackdropTimes, GpuSample, PassCounts};
pub use crate::display::DisplayFacts;
pub use crate::display::frame_stamp::FrameStamp;
pub use crate::effect::MAX_IMAGE_SLOTS;
pub use crate::effect::contract::{
    BACKDROPS_GROUP, HALO_OVERRIDE, IMAGES_GROUP, TRIANGLE_OVERRIDE, WORDS_GROUP,
};
pub use crate::effect::effect_module::EffectModule;
pub use crate::effect::effect_registry::{
    ChangesSince, EffectChange, EffectRegistry, LoadedModules,
};
pub use crate::gpu_paint::gpu_views::GpuViews;
pub use crate::gpu_paint::painted_view::ViewPaint;
pub use crate::icons::icon_raster_key::IconRasterKey;
pub use crate::icons::icon_rasterizer::IconRasterizer;
pub use crate::icons::icon_registry::IconRegistry;
pub use crate::image_registry::ImageRegistry;
pub use crate::image_registry::image_handle::ImageToken;
pub use crate::image_registry::image_store::ImageStore;
pub use crate::image_registry::texture_limit::TextureLimit;
pub use crate::input::arranged::Arranged;
pub use crate::input::input_queue::MAX_HELD;
pub use crate::input::listens::Arrival;
pub use crate::layout::engine::LayoutEngine;
pub use crate::layout::frame_layout::FrameLayout;
pub use crate::layout::plane_layout::PlaneLayout;
pub use crate::primitives::brush::fill_axis::FillAxis;
pub use crate::primitives::brush::fill_kind::FillKind;
pub use crate::primitives::brush::gradient::color_ramp::RampColors;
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
pub use crate::primitives::math::libm_ext::{Libm, LibmVec2};
pub use crate::primitives::math::num::F32Px;
pub use crate::primitives::packed::half_simd::F16x4;
pub use crate::primitives::paint::antialias::AA_HALF_WIDTH;
pub use crate::primitives::paint::image::image_placement::FitRect;
pub use crate::primitives::paint::material::lens_optics::{
    SPECTRUM_RED, SPECTRUM_SAMPLES, SPECTRUM_VIOLET,
};
pub use crate::primitives::paint::raster_image::RasterOutcome;
pub use crate::primitives::text::interned_text::InternedText;
pub use crate::scene::endpoint::Endpoint;
pub use crate::scene::forest::Forest;
pub use crate::scene::plane::Plane;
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
pub use crate::shape::paint::lowered_shadow::{LoweredShadow, LoweredShadowGeometry};
pub use crate::shape::paint::lowered_stroke::LoweredStroke;
pub use crate::shape::record::{ShapeRecord, TextAnchor};
pub use crate::shape::record_store::RecordStore;
pub use crate::shape::record_store::recorded_gradient::RecordedGradient;
pub use crate::shape::record_store::recorded_gradients::GradientId;
pub use crate::shape::stroke_bounds::{MITER_LIMIT, StrokeJoints, StrokeReach};
pub use crate::text::font_scan::FontScan;
pub use crate::text::key::TextShapeKey;
pub use crate::text::raster_edge_max::RasterEdgeMax;
pub use crate::text::request::TextShapeRequest;
pub use crate::text::run_placement::RunPlacement;
pub use crate::text::shaped_ref::ShapedTextRef;
pub use crate::text::shaped_text::ShapedText;
pub use crate::text::subpixel_origin::SubpixelOrigin;
pub use crate::text::{RENDERED_RUN_KEEP_FRAMES, RENDERED_RUN_KEEP_SPREAD_MASK, TEXT_SCALE_STEP};
pub use crate::ui::commands::{Ask, Asked, Command};
pub use crate::ui::frame_asks::{FrameAsks, RecordWake};
pub use crate::ui::frame_cause::FrameCause;
pub use crate::ui::frame_report::{FrameActivity, FrameProcessing, RecordedFrame};
pub use crate::ui::host_facts::HostFacts;
pub use crate::ui::record_pass::RecordPass;
pub use crate::ui::resources::UiResources;
pub use crate::ui::routing::dispatcher::Dispatcher;
pub use crate::ui::window::window_clock::{MAX_ANIMATION_DT, WindowClock};
pub use crate::window::ime_area::ImeArea;
pub use crate::window::screenshot::{MAX_PENDING_SCREENSHOTS, ScreenshotId, ScreenshotRequest};
pub use crate::window::window_commands::{Answer, OpenAsk, WindowCommands, WindowOp};
pub use crate::window::window_directory::WindowDirectory;
pub use crate::window::window_place::WindowPlace;
#[expect(
    clippy::module_name_repetitions,
    reason = "a handle's insides are its parts, as this module's are palantir's"
)]
pub use crate::{
    text::shaper::ShaperParts,
    ui::{recorder_parts::RecorderParts, window::window_parts::WindowParts},
};

pub mod antialias {
    pub use crate::primitives::paint::antialias::turned_reach;
}

pub mod assets {
    pub use crate::ui::assets::new;
}

pub mod color {
    pub use crate::primitives::color::{premultiplied, tinted};
}

pub mod commands {
    pub use crate::ui::commands::{next, take_skip};
}

pub mod contract {
    pub use crate::effect::contract::MATERIAL_FLAG;
}

pub mod corners {
    pub use crate::primitives::geometry::corners::{fit, fit_to, saturating};
}

pub mod blur_plan {
    pub use crate::cascade::blur_plan::level_extent;
}

pub mod dash {
    pub use crate::primitives::paint::line_style::{is_solid, period};
}

pub mod display {
    pub use crate::display::edge_rounding;
}

pub mod fit {
    pub use crate::primitives::geometry::fit::place_artwork;
}

pub mod frame_pacing {
    pub use crate::display::frame_pacing::{
        reduced_frame_interval, reduced_frame_slack, refresh_interval,
    };
}

pub mod input_event {
    pub use crate::primitives::input::input_event::{text, with_text};
}

pub mod inspected_widget {
    pub use crate::ui::inspected_widget::visible;
}

pub mod key_text {
    pub use crate::primitives::input::keyboard::key_text::push;
}

pub mod loop_policy {
    pub use crate::ui::loop_policy::found;
}

pub mod num {
    pub use crate::primitives::math::num::fast_round;
}

pub mod paint {
    pub use crate::cascade::paint::screens;
}

pub mod platform {
    pub use crate::common::platform::{commands_with_super, option_composes};
}

pub mod pointer_kind {
    pub use crate::input::capture::drag_threshold;
}

pub mod rect {
    pub use crate::primitives::geometry::rect::{inscribed_for_corners, turned_cover};
}

pub mod reduction {
    pub use crate::primitives::reduction::of;
}

pub mod sense {
    pub use crate::primitives::input::sense::{clicks, hovers, routing};
}

pub mod shortcut {
    pub use crate::primitives::input::shortcut::{held, key_down};
}

pub mod spacing {
    pub use crate::primitives::geometry::spacing::saturating;
}

pub mod span {
    pub use crate::common::span::u32_range;
}

pub mod system_scale {
    pub use crate::display::system_scale::from_platform;
}

pub mod text {
    pub use crate::text::paint_slack;
}

pub mod text_glyphs {
    pub use crate::text::glyphs::{extract_glyphs, keep, rasterize_within};
}

pub mod thread {
    pub use crate::common::thread::{map_each, spawn};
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

pub mod translate_scale {
    pub use crate::primitives::geometry::translate_scale::in_units_of;
}

pub mod user_scale {
    pub use crate::display::user_scale::applied_to;
}

pub mod vec2 {
    pub use crate::primitives::math::domain::vec2::offset;
}

pub mod waker {
    pub use crate::window::waker::new;
}

pub mod wgsl {
    pub use crate::effect::wgsl::{
        ANTIALIAS, ARC_SEGMENTS, CLIP_DEPTH_BITS, COLOR, COMPOSITE, FRAME, FRAME_GROUP,
        GRADIENT_FILL, GRADIENT_LUT, SDF, SHAPE_TEMPLATE, TURN, VIEWPORT,
    };
}

pub mod wheel_delta {
    pub use crate::primitives::input::interaction::wheel_delta::is_finite;
}

pub mod window_command {
    pub use crate::window::window_commands::token;
}

pub mod window_config {
    pub use crate::window::window_config::assert_valid;
}

pub mod ui {
    pub use crate::ui::{of_frame, open, record_pass};
}
