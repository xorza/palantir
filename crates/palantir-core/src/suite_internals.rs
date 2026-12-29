//! What only the tests of other crates reach and only a test build holds. **Not a supported API**;
//! it breaks without notice.

pub use crate::cascade::blur_plan::suite_internals::{mirror, reference_tent};
pub use crate::clipboard::suite_internals::{Scripted, ScriptedState};
pub use crate::gpu_paint::suite_internals::NoopPaint;
pub use crate::icons::suite_internals::{ONE_COLOR, TWO_COLORS};
pub use crate::input::listens::suite_internals::NoOne;
pub use crate::input::suite_internals::{Heard, listen};
pub use crate::internals::layout_rig::{GridTracks, LayoutRig, NodeRecorder, TextRun};
pub use crate::internals::log_capture::captured;
pub use crate::internals::moves::Moves;
pub use crate::primitives::math::domain::suite_internals::assert_close;
pub use crate::shape::suite_internals::image_handle;
pub use crate::text::font_scope::suite_internals::{INTER, MONO};
pub use crate::text::request::suite_internals::TestShape;
pub use crate::ui::commands::suite_internals::ClipboardAsk;
pub use crate::ui::window_settings::suite_internals::Under;

pub use crate::widget_core::widget::suite_internals::{claim_layer, id_recipe};

pub mod heap {
    pub use crate::internals::heap::vec_bytes;
}

pub mod panic_probe {
    pub use crate::internals::panic_probe::{assert_panics_with, panic_site};
}

pub mod srgb_reference {
    pub use crate::internals::srgb_reference::{decode, encode};
}

pub mod content_hash {
    pub use crate::common::content_hash::suite_internals::{as_u64, from_u64, of};
}

pub mod corners {
    pub use crate::primitives::geometry::corners::suite_internals::RULE;
}

pub mod layer {
    pub use crate::scene::layer::suite_internals::{MAIN_IS_NO_OVERLAY, PAINT_ORDER};
}

pub mod lens {
    pub use crate::primitives::effect::lens::suite_internals::coerced;
}

pub mod spacing {
    pub use crate::primitives::geometry::spacing::suite_internals::RULE;
}

pub mod widget_id {
    pub use crate::primitives::identity::widget_id::suite_internals::{VIEWPORT, as_hash};
}
