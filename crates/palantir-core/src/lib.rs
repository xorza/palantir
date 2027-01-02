//! The core of [`palantir`](https://docs.rs/palantir): what an app describes its UI with and a
//! widget is built from, and the passes over it, from the record to the damage.
//!
//! Promises no stability: `palantir`, which re-exports what an app names, pins it to its own
//! version. Depend on [`palantir`](https://docs.rs/palantir).
#![expect(
    unreachable_pub,
    unnameable_types,
    reason = "what the tests and benches of other crates reach is exported under `internals` alone"
)]

// The derives name `::palantir::widget::Animatable`, which this crate's own code finds here.
extern crate self as palantir;

pub(crate) mod animation;
pub(crate) mod cascade;
pub(crate) mod clipboard;
pub(crate) mod common;
pub(crate) mod damage;
pub(crate) mod diagnostics;
pub(crate) mod display;
pub(crate) mod effect;
pub(crate) mod gpu_paint;
pub(crate) mod icons;
pub(crate) mod image_registry;
pub(crate) mod input;
pub(crate) mod layout;
pub(crate) mod panels;
pub(crate) mod primitives;
pub(crate) mod scene;
pub(crate) mod shape;
pub(crate) mod text;
pub(crate) mod theme;
pub(crate) mod ui;
pub(crate) mod widget_core;
pub(crate) mod window;

/// What only the tests and benches of other crates reach. **Not a supported API.**
#[cfg(feature = "internals")]
pub mod internals;
/// What only another palantir crate names. **Not a supported API.**
pub mod parts;

/// Golden-image regression testing for suites that draw through Palantir.
#[cfg(feature = "png")]
pub mod golden;

// Re-exported so consumers can name the exact `wgpu` types in the public API.
pub use wgpu;

// Re-exported so consumers can name the exact `glam` vectors in the public API.
pub use glam;

// Re-exported whole: `EffectParams` is a `bytemuck::Pod` and `Layout` a `bytemuck::NoUninit`, which
// a consumer derives from the version palantir checks against.
pub use bytemuck;

/// Format text into the frame's record store with no `String`: `fmt!(ui, "…", args…)` is
/// [`Recorder::intern_fmt`](widget::Recorder::intern_fmt) over `format_args!`.
///
/// ```
/// # use palantir_core::{GlyphFont, RgbaF32, Shape, Ui, fmt};
/// # fn demo<A>(ui: &mut Ui<A>, clicks: u32) {
/// let label = fmt!(ui, "clicks: {clicks}");
/// ui.add_shape(Shape::text(label, GlyphFont::new(14.0)), RgbaF32::WHITE);
/// # }
/// ```
///
/// The result is an [`InternedStr`] valid only for the pass that minted it; see
/// [`Recorder::intern`](widget::Recorder::intern).
#[macro_export]
macro_rules! fmt {
    ($ui:expr, $($args:tt)*) => {
        match ::core::format_args!($($args)*) {
            // Bound first, so an argument may read the `ui` this then writes.
            args => $crate::widget::Recorder::intern_fmt($ui, args),
        }
    };
}

/// Authoring a widget: the node, its look and its overlays, which only a widget of your own names
/// (see `examples/palantir-showcase/src/pages/custom_widget`). A type sits here only when no
/// root-exported method takes or returns it, or only a root trait's methods name it, for the
/// trait's implementors; a trait that only bounds a root method's parameter
/// ([`Animatable`](widget::Animatable) on [`Recorder::animate`](widget::Recorder::animate)) sits here too, as an app names it only
/// to implement it.
///
/// The shipped widgets stand on this and the crate root alone, so a widget of your own can do what
/// they do.
pub mod widget {
    pub use crate::gpu_paint::gpu_views::ViewContent;
    pub use crate::input::capture::{DOUBLE_CLICK_INTERVAL, DOUBLE_CLICK_RADIUS};
    pub use crate::panels::kept_data::KeptData;
    pub use crate::panels::layout::Layout;
    pub use crate::panels::layout_list::LayoutList;
    pub use crate::panels::layout_with::LayoutWith;
    pub use crate::panels::measure_ctx::MeasureCtx;
    pub use crate::panels::measured_children::MeasuredChildren;
    pub use crate::panels::own_size::OwnSize;
    pub use crate::panels::place_ctx::PlaceCtx;
    pub use crate::panels::placed_children::PlacedChildren;
    pub use crate::primitives::input::axis_keys::{AxisKeys, KeyPair, Travel};
    pub use crate::primitives::layout::layout_child::LayoutChild;
    pub use crate::primitives::layout::len_req::LenReq;
    pub use crate::primitives::layout::measured::Measured;
    pub use crate::primitives::layout::room::Room;
    pub use crate::primitives::math::animatable::Animatable;
    pub use crate::primitives::math::lerp::Lerp;
    pub use crate::primitives::value_check::BrokenNumber;
    pub use crate::text::hard_lines::is_hard_break;
    pub use crate::theme::look::look_plan::LookPlan;
    pub use crate::theme::selection::Selection;
    pub use crate::theme::theme_part::ThemePart;
    pub use crate::theme::theme_slots::{ThemeSlot, ThemeSlots, ThemeText};
    pub use crate::theme::theme_value_error::{BrokenValue, ThemeValueError};
    pub use crate::ui::end_event::EndEvent;
    pub use crate::ui::recorder::Recorder;
    pub use crate::ui::routing::handler::{EventHandler, Handler, HandlerCtx};
    pub use crate::ui::routing::on::On;
    #[expect(
        clippy::module_name_repetitions,
        reason = "what a widget takes, apart from the window's own input"
    )]
    pub use crate::ui::routing::widget_input::WidgetInput;
    pub use crate::ui::texel_surface::TexelSurface;
    pub use crate::ui::value_event::ValueEvent;
    pub use crate::widget_core::activation::Activation;
    pub use crate::widget_core::configure::ConfigureDefaults;
    pub use crate::widget_core::overlay_scope::{Barrier, OverlayScope, OverlaySpec};
    pub use crate::widget_core::widget::{Authored, Widget};
    #[expect(
        clippy::module_name_repetitions,
        reason = "what a widget records by, a `Layout` of an app's among it"
    )]
    pub use crate::widget_core::widget_layout::{Leaf, WidgetLayout};
    pub use palantir_derive::{Animatable, Lerp, ThemeSlots};

    /// The kinds a numeric input meets, each a predicate a `# Panics` doc links. A setter given a
    /// value outside its kind panics, in release too, so check a run-time value first.
    ///
    /// | Kind | Rule |
    /// |---|---|
    /// | [`is_offset`](domain::is_offset) | finite |
    /// | [`is_length`](domain::is_length) | finite, `>= 0` |
    /// | [`is_extent`](domain::is_extent) | `>= 0`, `+inf` allowed |
    /// | [`is_length_lane`](domain::is_length_lane) | a length that rounds to at most `65504` in f16 |
    /// | [`is_lane`](domain::is_lane) | rounds to within `±65504` in f16, on top of its own kind |
    /// | [`is_positive`](domain::is_positive) | finite, `> 0` |
    /// | [`is_factor`](domain::is_factor) | finite, `>= 0` |
    /// | [`is_refractive_index`](domain::is_refractive_index) | finite, `>= 1` |
    /// | [`is_angle`](domain::is_angle) | finite |
    /// | [`is_color`](domain::is_color) | every channel a lane |
    /// | [`is_fraction`](domain::is_fraction) | `0..=1` |
    /// | [`is_font_length`](domain::is_font_length) | finite and above `EPS`: a font size or a line height that draws |
    ///
    /// [`EPS`](domain::EPS) is the one epsilon for "can the eye resolve this",
    /// [`is_invisible`](domain::is_invisible) a magnitude that paints nothing by it, and
    /// [`band_fraction`](domain::band_fraction) where a centered knob sits along its track.
    pub mod domain {
        pub use crate::primitives::color::is_color;
        pub use crate::primitives::math::domain::{
            EPS, band_fraction, is_angle, is_extent, is_factor, is_font_length, is_fraction,
            is_invisible, is_lane, is_length, is_length_lane, is_offset, is_positive,
            is_refractive_index,
        };
    }

    /// The checks of a number by its kind, each of the [reader](mod@file) of the same name:
    /// `#[derive(ThemeSlots)]` calls the one a field's reader names, and a
    /// [`ThemeSlots::check_values`] written by hand calls them itself.
    pub mod value_check {
        pub use crate::primitives::value_check::{
            angle, corners, extent, extent2, font_size, fraction, length, margin, offset,
            offset_points3, offset2, padding, positive, size,
        };
    }

    /// Readers of the numbers a file holds, for `#[serde(deserialize_with = ...)]` on a field of a
    /// theme part, as the stock theme checks its own: a file is untrusted, and a value outside its
    /// kind fails the load where a setter would panic. [`seconds`](file::seconds) is for
    /// `#[serde(with = ...)]`.
    pub mod file {
        pub use crate::primitives::file::{
            angle, corners, extent, extent2, font_size, fraction, length, margin, offset,
            offset_points3, offset2, padding, positive, seconds, size,
        };
    }
}

pub use animation::animated::Animated;
pub use animation::animation_key::AnimationKey;
pub use animation::animation_request::AnimationRequest;
pub use animation::animation_slot::AnimationSlot;
pub use animation::animation_spec::AnimationSpec;
pub use animation::easing::Easing;
pub use animation::motion_role::MotionRole;
pub use animation::paint_curve::PaintCurve;
pub use clipboard::error::ClipboardError;
pub use common::content_hash::ContentHash;
pub use common::error_chain::ErrorChain;
pub use common::platform::{PLATFORM, Platform};
pub use common::span::Span;
pub use common::span::error::SpanRangeError;
pub use diagnostics::DebugOverlayConfig;
pub use diagnostics::gpu_pass_stats::{BatchKind, GpuPassStats, PipelineStats};
pub use display::Display;
pub use display::system_scale::SystemScale;
pub use display::user_scale::UserScale;
pub use effect::effect_source::{EffectSource, ReducedEffect};
pub use effect::error::{EffectError, EntryMismatch, ParamMismatch, WgslError};
pub use gpu_paint::GpuPaint;
pub use gpu_paint::gpu_frame_ctx::GpuFrameCtx;
pub use gpu_paint::gpu_init_ctx::GpuInitCtx;
pub use icons::error::{IconTableError, ParseSvgError};
pub use icons::icon_set::IconSet;
pub use icons::icon_table::IconTable;
pub use image_registry::error::ImageSizeError;
pub use image_registry::image_handle::ImageHandle;
pub use image_registry::image_state::ImageState;
pub use palantir_derive::EffectParams;
pub use panels::layers::Layers;
pub use primitives::brush::Brush;
pub use primitives::brush::gradient::color_ramp::ColorRamp;
pub use primitives::brush::gradient::conic_geometry::ConicGeometry;
pub use primitives::brush::gradient::gradient_geometry::GradientGeometry;
pub use primitives::brush::gradient::linear_geometry::LinearGeometry;
pub use primitives::brush::gradient::radial_geometry::RadialGeometry;
pub use primitives::brush::gradient::stops::{GradientStops, Stop};
pub use primitives::brush::gradient::{Gradient, Interpolation, Spread};
pub use primitives::color::RgbaF32;
pub use primitives::color::color_coords::ColorCoords;
pub use primitives::color::color_model::ColorModel;
pub use primitives::color::error::ParseColorError;
pub use primitives::color::srgba_u8::SrgbaU8;
pub use primitives::effect::backdrop_fallback::BackdropFallback;
pub use primitives::effect::backdrop_reach::BackdropReach;
pub use primitives::effect::effect_kind::{BackdropEffect, ColorEffect, EffectKind};
pub use primitives::effect::effect_name::EffectName;
pub use primitives::effect::effect_params::{EffectParam, EffectParams, ParamType, ParamValue};
pub use primitives::effect::frosted_params::FrostedParams;
pub use primitives::effect::glass_params::GlassParams;
pub use primitives::effect::lens::Lens;
pub use primitives::effect::press_params::PressParams;
pub use primitives::geometry::corners::Corners;
pub use primitives::geometry::cubic_bezier::CubicBezier;
pub use primitives::geometry::fit::Fit;
pub use primitives::geometry::mesh::Mesh;
pub use primitives::geometry::quadratic_bezier::QuadraticBezier;
pub use primitives::geometry::rect::Rect;
pub use primitives::geometry::size::Size;
pub use primitives::geometry::spacing::Spacing;
pub use primitives::geometry::translate_scale::TranslateScale;
pub use primitives::identity::icon_handle::IconHandle;
pub use primitives::identity::widget_id::WidgetId;
pub use primitives::input::focus_policy::FocusPolicy;
pub use primitives::input::ime_preedit::ImePreedit;
pub use primitives::input::input_event::InputEvent;
pub use primitives::input::interaction::click::Click;
pub use primitives::input::interaction::drag::{Drag, DragPhase};
pub use primitives::input::interaction::input_delta::InputDelta;
pub use primitives::input::interaction::press_state::PressState;
pub use primitives::input::interaction::response::Response;
pub use primitives::input::interaction::scroll_input::ScrollInput;
pub use primitives::input::interaction::wheel_delta::WheelDelta;
pub use primitives::input::key_class::{KeyClass, KeyFilter};
pub use primitives::input::key_scope::KeyScope;
pub use primitives::input::keyboard::key::Key;
pub use primitives::input::keyboard::key_press::KeyPress;
pub use primitives::input::keyboard::key_text::KeyText;
pub use primitives::input::keyboard::modifiers::Modifiers;
pub use primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
pub use primitives::input::pointer_wake::PointerWake;
pub use primitives::input::sense::Sense;
pub use primitives::input::shortcut::error::ParseShortcutError;
pub use primitives::input::shortcut::{Shortcut, ShortcutMods};
pub use primitives::input::tab_end::TabEnd;
pub use primitives::input::zoom_factor::ZoomFactor;
pub use primitives::layout::align::{Align, HAlign, VAlign};
pub use primitives::layout::anchor::{Anchor, AnchorAlign};
pub use primitives::layout::axis::Axis;
pub use primitives::layout::clip_mode::ClipMode;
pub use primitives::layout::sizing::{SizeSpec, Sizing};
pub use primitives::layout::visibility::Visibility;
pub use primitives::math::num::Number;
pub use primitives::paint::border::Border;
pub use primitives::paint::chrome::Chrome;
pub use primitives::paint::content_type::ContentType;
pub use primitives::paint::error::{InkError, PaintError};
pub use primitives::paint::image::Image;
pub use primitives::paint::image::error::ImageDataError;
#[cfg(feature = "png")]
pub use primitives::paint::image::error::{DecodePngError, PngDecoderError};
pub use primitives::paint::image::image_filter::{ImageDownsample, ImageFilter};
pub use primitives::paint::line_style::{Dash, LineCap, LineJoin};
pub use primitives::paint::material::Material;
pub use primitives::paint::material::material_effect::MaterialEffect;
pub use primitives::paint::material::material_paint::MaterialPaint;
pub use primitives::paint::paint::Paint;
pub use primitives::paint::raster_image::RasterImage;
pub use primitives::paint::shadow::{Shadow, ShadowKind};
pub use primitives::paint::stroke::Stroke;
pub use primitives::preference::Preference;
pub use primitives::reduction::{Reduction, Reductions};
pub use primitives::text::interned_str::InternedStr;
pub use primitives::text::text_input::TextInput;
pub use scene::layer::Layer;
pub use shape::PaintedBy;
pub use shape::Shape;
pub use shape::arc::ArcShape;
pub use shape::circle::CircleShape;
pub use shape::curve::CurveShape;
pub use shape::effect_paint::EffectPaint;
pub use shape::icon_paint::IconPaint;
pub use shape::image_paint::ImagePaint;
pub use shape::mesh::MeshShape;
pub use shape::paint_animation::{PaintAnimation, PaintRepeat};
pub use shape::polyline::PolylineShape;
pub use shape::rect::RectShape;
pub use shape::text::TextShape;
pub use shape::triangle::TriangleShape;
pub use text::error::FontLoadError;
pub use text::font_family::FontFamily;
pub use text::font_scope::FontScope;
pub use text::font_slant::FontSlant;
pub use text::font_weight::FontWeight;
pub use text::glyph_font::GlyphFont;
pub use text::glyphs::TextGlyphs;
pub use text::glyphs::glyph_line::GlyphLine;
pub use text::placed_glyph::{GlyphRasterKey, PlacedGlyph};
pub use text::probe::Caret;
pub use text::probe::TextProbe;
pub use text::run::TextRun;
pub use text::shaper::TextShaper;
pub use text::text_pos::{TextAffinity, TextPos};
pub use text::wrap::TextWrap;
pub use theme::base_theme::BaseTheme;
pub use theme::color_scheme::ColorScheme;
pub use theme::error::ThemeError;
pub use theme::float_material::FloatMaterial;
pub use theme::focus_ring::FocusRingTheme;
pub use theme::loaded_theme::LoadedTheme;
pub use theme::look::WidgetLook;
pub use theme::look::animated_look::AnimatedLook;
pub use theme::look::engagement::Engagement;
pub use theme::look::press_effect::PressEffect;
pub use theme::look::slot_defaults::SlotDefaults;
pub use theme::look::stateful_look::StatefulLook;
pub use theme::metrics::Metrics;
pub use theme::metrics::RadiusSteps;
pub use theme::metrics::ShadowGeometry;
pub use theme::metrics::SpaceSteps;
pub use theme::metrics::StrokeSteps;
pub use theme::metrics::TextSteps;
pub use theme::palette::Palette;
pub use theme::text_style::TextStyle;
pub use theme::text_style_overrides::TextStyleOverrides;
pub use theme::theme_set::ThemeSet;
pub use ui::Ui;
pub use ui::added_shape::AddedShape;
pub use ui::app::App;
pub use ui::assets::Assets;
pub use ui::commands::{Commands, UiCommands};
pub use ui::edit_end::EditEnd;
pub use ui::frame::Frame;
pub use ui::frame_report::{FramePaint, FrameReport};
pub use ui::inspected_widget::InspectedWidget;
pub use ui::layer_scope::LayerScope;
pub use ui::loop_policy::LoopPolicy;
pub use ui::overlay_close::OverlayClose;
pub use ui::recorder::Recording;
pub use ui::routing::route::OpenEdit;
pub use ui::routing::to_action::ToAction;
pub use ui::shown_frame::ShownFrame;
pub use ui::ui_preferences::UiPreferences;
pub use ui::window::Window;
pub use ui::window_settings::WindowSettings;
pub use widget_core::click_outside::ClickOutside;
pub use widget_core::configure::Configure;
pub use window::cursor_icon::CursorIcon;
pub use window::error::{OpenWindowError, ScreenshotError};
pub use window::screenshot::Screenshot;
pub use window::vsync::Vsync;
pub use window::waker::Waker;
pub use window::window_commands::WindowCommand;
pub use window::window_config::WindowConfig;
pub use window::window_geometry::WindowGeometry;
pub use window::window_placement::WindowPlacement;
pub use window::window_token::WindowToken;
