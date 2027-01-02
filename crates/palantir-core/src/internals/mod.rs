//! What only the tests and benches of other crates reach: fixtures, and what the crate keeps to
//! itself. **Not a supported API**; it breaks without notice.

pub(crate) mod by_measure;
pub mod heap;
pub(crate) mod layout_rig;
pub(crate) mod log_capture;
pub(crate) mod moves;
pub mod panic_probe;
pub(crate) mod seeded_rng;
pub mod srgb_reference;
pub(crate) mod waterfall;

use crate::diagnostics::gpu_pass_stats::PassCounts;
use crate::display::system_scale::SystemScale;
use crate::ui::window::Window;
use glam::UVec2;

pub use crate::animation::AnimationMap;
pub use crate::animation::animation_map_typed::{AnimationClock, AnimationMapTyped};
pub use crate::animation::animation_row::{AnimationRow, MotionRow};
pub use crate::animation::animation_spec::AnimationMotion;
pub use crate::animation::spring::Spring;
pub use crate::cascade::PressTarget;
pub use crate::cascade::blur_plan::internals::{mirror, reference_tent};
pub use crate::cascade::cascade_input_hash::CascadeInputHash;
pub use crate::cascade::engine::CascadeCtx;
pub use crate::cascade::internals::OwnedPaint;
pub use crate::cascade::paint::PaintRow;
pub use crate::cascade::rows::entry_row::EntryRow;
pub use crate::cascade::rows::focus_row::FocusRow;
pub use crate::cascade::rows::hit_row::HitRow;
pub use crate::clipboard::internals::{Scripted, ScriptedState};
pub use crate::common::block_arena::BlockArenaCounts;
pub use crate::damage::FULL_REPAINT_THRESHOLD;
pub use crate::damage::backdrop_walk::BackdropWalk;
pub use crate::damage::node_snapshot::NodeSnapshot;
pub use crate::damage::region::MergePolicy;
pub use crate::effect::contract::{ContractSpec, ParamsLayout};
pub use crate::effect::effect_registry::{MaterialFit, ReducedName, ResolvedMaterial};
pub use crate::gpu_paint::internals::NoopPaint;
pub use crate::icons::internals::{ONE_COLOR, TWO_COLORS};
pub use crate::input::Input;
pub use crate::input::capture::{Capture, DRAG_THRESHOLD, PressMotion};
pub use crate::input::frame_edges::{Edge, PointerAround, PointerStep, StepKind};
pub use crate::input::internals::{Heard, listen, listen_drags};
pub use crate::internals::by_measure::ByMeasure;
pub use crate::internals::layout_rig::{LayoutRig, NodeRecorder, TextRun};
pub use crate::internals::log_capture::captured;
pub use crate::internals::moves::Moves;
pub use crate::internals::seeded_rng::SeededRng;
pub use crate::internals::waterfall::Waterfall;
pub use crate::layout::cache::measure_snapshot::{MeasureSnapshot, SubtreeDesc};
pub use crate::layout::counters::ReplayCounts;
pub use crate::layout::measure_cols::{UNMEASURED, same_offer};
pub use crate::primitives::brush::gradient::stops::MAX_STOPS;
pub use crate::primitives::color::oklab::Oklab;
pub use crate::primitives::identity::icon_id::IconId;
pub use crate::primitives::identity::icon_set_id::IconSetId;
pub use crate::primitives::input::interaction::press_edge::PressEdge;
pub use crate::primitives::input::scroll_targets::ScrollTargets;
pub use crate::primitives::layout::bounds_extras::BoundsExtras;
pub use crate::primitives::layout::layout_core::LayoutCore;
pub use crate::primitives::layout::node_layout::NodeLayout;
pub use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
pub use crate::primitives::layout::placement::{Origin, Placement};
pub use crate::primitives::math::domain::internals::assert_close;
pub use crate::primitives::paint::image::image_placement::ImagePlacement;
pub use crate::primitives::paint::material::lens_optics::{LINE_D, LensOptics};
pub use crate::primitives::text::recorded_text::RecordedText;
pub use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
pub use crate::scene::node::Node;
pub use crate::scene::node::node_flags::NodeFlags;
pub use crate::scene::seen_ids::IdEntry;
pub use crate::scene::tree::extras_idx::ExtrasIdx;
pub use crate::scene::tree::node_record::NodeRecord;
pub use crate::scene::tree::paint_animations::{PaintAnimationEntry, PaintAnimations};
pub use crate::shape::draw::Draw;
pub use crate::shape::geometry::box_geometry::{BoxGeometry, BoxOutline};
pub use crate::shape::geometry::closed_geometry::ClosedGeometry;
pub use crate::shape::internals::image_handle;
pub use crate::shape::paint::chrome_row::ChromeRow;
pub use crate::shape::paint::lowered_material::{MaterialRead, WornMaterial};
pub use crate::shape::polyline::{COLOR_PRODUCT_RULE, PolylineColors};
pub use crate::shape::record_store::Resolve;
pub use crate::shape::record_store::recorded_gradients::RecordedGradients;
pub use crate::shape::sealed::DrawWith;
pub use crate::text::family_keys::{FamilyKey, FamilyKeys};
pub use crate::text::font_scope::internals::{INTER, MONO};
pub use crate::text::internals::SHAPED_BUFFER_RING_FRAMES;
pub use crate::text::key::{LineAlign, WrapBound};
pub use crate::text::recorded_run::{RecordedRun, TextRunSlot};
pub use crate::text::request::internals::TestShape;
pub use crate::text::shaping_font::ShapingFont;
pub use crate::text::system::TextSystem;
pub use crate::text::wrap::{LineFit, WrapFloor};
pub use crate::text::{PROBATION_KEEP_FRAMES, RASTER_SLACK_PX};
pub use crate::ui::internals::Ui;
pub use crate::ui::window::state::LENT_ROW;
pub use crate::ui::window_settings::internals::Under;
pub use crate::widget_core::press_list::PressList;
pub use crate::widget_core::widget::internals::{claim_layer, id_recipe};
pub use crate::window::window_commands::internals::ListedOp;

pub mod color {
    pub use crate::primitives::color::CHANNEL_RULE;
}

pub mod contract {
    pub use crate::effect::contract::{BACKDROP, CONTRACT, check};
}

pub mod domain {
    pub use crate::primitives::math::domain::{
        ANGLE_RULE, BOUNDED_LENGTH_RULE, EXTENT_RULE, FONT_LENGTH_RULE, FRACTION_RULE, LANE_RULE,
        LENGTH_RULE, OFFSET_RULE, POSITIVE_RULE, is_approx_zero,
    };
}

pub mod paint {
    pub use crate::cascade::paint::any_on_surface;
}

pub mod rect {
    pub use crate::primitives::geometry::rect::union_area;
}

pub mod stock {
    pub use crate::effect::stock::{effects, glass_wgsl};
}

pub mod widget_id {
    pub use crate::primitives::identity::widget_id::internals::{VIEWPORT, as_hash};
}

pub mod content_hash {
    pub use crate::common::content_hash::internals::{as_u64, from_u64, of};
}

pub mod corners {
    pub use crate::primitives::geometry::corners::internals::RULE;
}

pub mod layer {
    pub use crate::scene::layer::internals::{MAIN_IS_NO_OVERLAY, PAINT_ORDER};
}

pub mod lens {
    pub use crate::primitives::effect::lens::internals::coerced;
}

pub mod spacing {
    pub use crate::primitives::geometry::spacing::internals::RULE;
}

pub mod image_handle {
    pub use crate::image_registry::image_handle::internals::{new, stream, update};
}

pub mod icon_set {
    pub use crate::icons::icon_set::internals::handle;
}

pub mod animation_spec {
    pub use crate::animation::animation_spec::internals::motion;
}

pub mod interned_str {
    pub use crate::primitives::text::interned_str::internals::span;
}

pub mod look_plan {
    pub use crate::theme::look::look_plan::internals::target;
}

pub mod response {
    pub use crate::primitives::input::interaction::response::internals::press;
}

/// The calls the main pass of `window` recorded on its last painted frame, after the
/// recorder's elision: what a change to batching moves.
pub fn main_pass_counts(window: &Window) -> PassCounts {
    window.gpu_pass_stats().sample.pass_counts
}

/// Device pixel ratio of the bench surface.
pub const BENCH_DPR: SystemScale = SystemScale::new(2.0).unwrap();

/// One 1440p display, a 1280 × 720 window at [`BENCH_DPR`].
pub const BENCH_SURFACE: UVec2 = UVec2::new(2560, 1440);
