#![cfg_attr(
    feature = "winit",
    expect(
        rustdoc::bare_urls,
        reason = "the README's showcase recording is a bare GitHub attachment URL, the only form GitHub expands into an inline player"
    )
)]
// Documents every exported item. Scoped to the library: a `[lints]` table would reach the
// examples too.
#![warn(missing_docs)]
// The README's counter example builds a `WinitHost`, so it is a doctest only with that feature.
#![cfg_attr(feature = "winit", doc = include_str!("../README.md"))]
// Winit-host links go unresolved without the feature; other broken links still show.
#![cfg_attr(
    not(feature = "winit"),
    expect(
        rustdoc::broken_intra_doc_links,
        reason = "the winit-only docs stay whole in this build, so their links go unresolved"
    )
)]
//!
//! # Where to start
//!
//! - [`App`] is the lifecycle trait; its [`record`](App::record) runs every frame
//!   and describes the whole UI from scratch.
//! - [`WinitHost`] owns the event loop, windows and GPU device; [`OffscreenHost`]
//!   renders into a `wgpu::Texture` you supply.
//! - [`Ui`] is the recorder handed to `record`; [`Ui::layer`] switches which
//!   [`Layer`] arena (main / popup / modal / menu / tooltip / debug / pointer) receives records.
//! - Widgets are builders ended by `show(ui)`: [`Button`], [`Text`], [`TextEdit`],
//!   [`Slider`], [`Checkbox`], [`ComboBox`], [`Scroll`], [`Popup`], [`Modal`] and
//!   more. Containers are [`Panel`] (h/v/z-stack and canvas) and [`Grid`].
//! - [`Configure`] carries the settings every node shares (identity, size, padding, margin,
//!   alignment, visibility). It is a trait, so it must be in scope.
//! - [`Theme`] is the one serializable style tree.
//! - [`GpuView`] hands a widget-sized `wgpu` render target to your [`GpuPaint`].
//! - [`widget`] is the other half of the surface: what a widget of your own is
//!   built from.
//!
//! # Sizing
//!
//! Layout is a WPF-style two pass (measure, then arrange); [`Sizing`] is its
//! vocabulary:
//!
//! - [`Sizing::fixed`] is an exact extent, allowed to exceed the parent.
//! - [`Sizing::HUG`] is `min(content, available)`, floored at the largest
//!   non-shrinkable thing inside (a fixed descendant, an explicit minimum, the
//!   longest unbreakable word).
//! - [`Sizing::fill`] takes the leftover, split by weight; a sibling whose floor
//!   exceeds its share freezes at the floor and the rest re-divide.
//!
//! Children clamp to their parent; a parent never grows to fit a child.
//!
//! # Styling
//!
//! Three doors, widest first.
//!
//! - **[`Theme`]** is the whole style tree, one per [`ColorScheme`]
//!   ([`Assets::load_theme`] makes one for [`WindowSettings`]; [`UiPreferences::scheme`]
//!   picks which shows; [`Theme::transition`] blends a change), with per-widget bundles
//!   ([`Theme::button`], [`Theme::slider`]).
//! - **`style(&…Theme)`** overrides the bundle for one call site; it takes an
//!   `Option`, so `.style(overrides.as_ref())` works.
//! - **A per-axis setter** ([`Text::color`], [`Separator::color`],
//!   [`Spinner::stroke_width`], [`Modal::scrim`]) overrides one field.
//!
//! The third door exists only where an axis has one meaning: [`Separator`] draws one rule, but
//! [`Slider`] has a track, fill and knob and [`Button`] a color per state, so those take the
//! bundle. [`Chrome`] follows the same rule: widgets with one panel behind them have `chrome()`
//! ([`Panel`], [`Grid`], [`Block`], [`Scroll`], [`Popup`],
//! [`PopupTrigger`], [`Modal`], [`Tooltip`], [`Menu`]).
//!
//! # Feature flags
//!
//! | flag | default | what it does |
//! | --- | --- | --- |
//! | `winit` | yes | The winit-backed [`WinitHost`]; without it only [`OffscreenHost`] exists. Implies `system-clipboard`. |
//! | `system-clipboard` | via `winit` | Backs [`Clipboard`] with the OS clipboard; [`OffscreenHost`] opts in via [`OffscreenHostBuilder::system_clipboard`], and [`WinitHost`] opts out via [`WinitHostBuilder::system_clipboard`]. Otherwise an in-process buffer. |
//! | `gpu-debug-markers` | no | GPU debug groups around every draw step for RenderDoc / Xcode captures; costs two commands and a label copy per step. |
//! | `profile-with-tracy` | no | A Tracy zone per frame pass and a frame set per window. Needs the Tracy viewer. |
//! | `internals` | no | The `internals` module (fixtures, the headless test GPU, the reach-ins tests and benches read), and the benchmark drivers with the facade `palantir-showcase/benches` calls. Every test and bench build of this crate turns it on. **Not a supported API.** |
//! | `png` | no | Reads and writes an [`Image`] as a PNG, and adds the `golden` module for golden-image tests of suites that draw through Palantir. |
//!
//! # Color
//!
//! [`RgbaF32`] holds **straight-alpha linear RGB**. The constructors
//! ([`RgbaF32::srgb`], [`RgbaF32::hex`], [`RgbaF32::from_srgba8`]) read sRGB and
//! linearize; [`RgbaF32::new`] takes values already linear. Blending, anti-aliasing
//! and animation run in linear, and the sRGB encode happens on the GPU at swapchain
//! write, so sRGB values put into [`RgbaF32`] directly come out wrong.

// Self-alias so derive-emitted `::palantir::widget::Animatable` paths resolve in the crate.

extern crate self as palantir;

pub(crate) mod common;

pub(crate) mod animation;
#[cfg(feature = "internals")]
pub mod bench;
pub(crate) mod cascade;
pub(crate) mod clipboard;
pub(crate) mod damage;
pub(crate) mod diagnostics;
/// Per-output display state shared by host and renderer.
pub(crate) mod display;
pub(crate) mod driver;
pub(crate) mod effect;
pub(crate) mod gpu;
pub(crate) mod host;
pub(crate) mod icons;
pub(crate) mod image_registry;
pub(crate) mod input;
/// Everything that does not ship. **Not a supported API.**
#[cfg(feature = "internals")]
pub mod internals;
pub(crate) mod layout;
pub(crate) mod primitives;
pub(crate) mod renderer;
pub(crate) mod scene;
pub(crate) mod shape;
pub(crate) mod text;
pub(crate) mod theme;
pub(crate) mod ui;
pub(crate) mod widget_core;
pub(crate) mod widgets;
pub(crate) mod window;

/// Golden-image regression testing for suites that draw through Palantir.
#[cfg(feature = "png")]
pub mod golden;

pub use diagnostics::gpu_pass_stats::{BatchKind, GpuPassStats, PipelineStats};

// Re-exported so consumers can name the exact `wgpu` types in the public API.
pub use wgpu;

// Re-exported so consumers can name the exact `glam` vectors in the public API.
pub use glam;

// Re-exported whole: `EffectParams` is a `bytemuck::Pod`, which a consumer derives from the
// version palantir checks against.
pub use bytemuck;

/// Format text into the frame's record store with no `String`: `fmt!(ui, "…", args…)` is
/// [`Recorder::fmt`](widget::Recorder::fmt) over `format_args!`.
///
/// ```
/// # use palantir::{Button, Configure, Text, Ui, fmt};
/// # fn demo<A>(ui: &mut Ui<A>, clicks: u32, total: usize) {
/// Text::new(fmt!(ui, "clicks: {clicks}")).show(ui);
/// Button::new().label(fmt!(ui, "{total} items")).show(ui);
/// # }
/// ```
///
/// The result is an [`InternedStr`] valid only for the pass that minted it; see [`Recorder::fmt`](widget::Recorder::fmt) and
/// [`Recorder::intern`](widget::Recorder::intern).
#[macro_export]
macro_rules! fmt {
    ($ui:expr, $($args:tt)*) => {
        match ::core::format_args!($($args)*) {
            // Bound first, so an argument may read the `ui` this then writes.
            args => $crate::widget::Recorder::fmt($ui, args),
        }
    };
}

/// Authoring a widget: the node, its look and its overlays, which only a widget of your own names
/// (see `palantir-showcase2/src/demos/extend/custom_widget.rs`). A type sits here only when no
/// root-exported method takes or returns it, or only a root trait's methods name it, for the
/// trait's implementors; a trait that only bounds a root method's parameter
/// ([`Animatable`](widget::Animatable) on [`Recorder::animate`](widget::Recorder::animate)) sits here too, as an app names it only
/// to implement it.
///
/// Shipped widgets also use crate-private internals that a widget of your own composes instead:
/// the scroll viewport through [`Scroll`], and the GPU view through [`GpuView`].
pub mod widget {
    pub use crate::input::capture::{DOUBLE_CLICK_INTERVAL, DOUBLE_CLICK_RADIUS};
    pub use crate::primitives::math::animatable::Animatable;
    pub use crate::primitives::math::lerp::Lerp;
    pub use crate::theme::check_state::CheckState;
    pub use crate::theme::look::look_plan::LookPlan;
    pub use crate::theme::look::theme_slot::ThemeSlot;
    pub use crate::theme::selection::Selection;
    pub use crate::ui::behavior::Behavior;
    #[expect(
        clippy::module_name_repetitions,
        reason = "what a widget takes, apart from the window's own input"
    )]
    pub use crate::ui::behavior::WidgetInput;
    pub use crate::ui::recorder::Recorder;
    pub use crate::widget_core::activation::Activation;
    pub use crate::widget_core::configurator::Configurator;
    pub use crate::widget_core::configure::ConfigureDefaults;
    pub use crate::widget_core::overlay_scope::{Barrier, OverlayScope, OverlaySpec};
    pub use crate::widget_core::widget::{Authored, Widget};
    pub use crate::widgets::dock::dock_view::{Applying, Emitting};
    pub use crate::widgets::menu::{CallerOwned, TriggerOwned};
    pub use palantir_derive::{Animatable, Lerp};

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
    ///
    /// [`EPS`](domain::EPS) is the one epsilon for "can the eye resolve this",
    /// [`is_invisible`](domain::is_invisible) a magnitude that paints nothing by it, and
    /// [`band_fraction`](domain::band_fraction) where a centered knob sits along its track.
    pub mod domain {
        pub use crate::primitives::color::is_color;
        pub use crate::primitives::math::domain::{
            EPS, band_fraction, is_angle, is_extent, is_factor, is_fraction, is_invisible, is_lane,
            is_length, is_length_lane, is_offset, is_positive, is_refractive_index,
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
pub use clipboard::Clipboard;
pub use clipboard::error::ClipboardError;
pub use common::content_hash::ContentHash;
pub use common::error_chain::ErrorChain;
pub use common::platform::{PLATFORM, Platform};
pub use common::span::Span;
pub use common::span::error::SpanRangeError;
pub use diagnostics::DebugOverlayConfig;
pub use display::Display;
pub use display::system_scale::SystemScale;
pub use display::user_scale::UserScale;
pub use driver::agent_window::AgentWindow;
pub use driver::error::{LocateError, PlayError, StepError};
pub use driver::locate_miss::LocateMiss;
pub use driver::locator::{Found, Locate, Locator};
pub use driver::play_step::PlayStep;
pub use effect::effect_source::{EffectSource, ReducedEffect};
pub use effect::error::{EffectError, EntryMismatch, ParamMismatch, WgslError};
pub use gpu::device::device_requirements::DeviceRequirements;
pub use gpu::device::gpu::Gpu;
pub use gpu::device::gpu_wait::GpuWait;
pub use gpu::device::power_preference::PowerPreference;
pub use gpu::device::requested_gpu::RequestedGpu;
#[cfg(feature = "winit")]
pub use gpu::error::SurfaceError;
pub use gpu::error::{DeviceRequirementsError, GpuRequestError};
pub use gpu::gpu_paint::GpuPaint;
pub use gpu::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
pub use gpu::gpu_paint::gpu_init_ctx::GpuInitCtx;
pub use gpu::surface::render_target::RenderTarget;
pub use gpu::texel::TargetFormat;
pub use host::harness::Harness;
pub use host::harness::harness_builder::{HarnessBuilder, HarnessDepth};
pub use host::harness::harness_session::HarnessSession;
pub use host::offscreen::offscreen_host_builder::OffscreenHostBuilder;
pub use host::offscreen::{OffscreenHost, OffscreenTime};
#[cfg(feature = "winit")]
pub use host::winit::{
    WinitHost,
    error::{HostHandleError, WinitHostError},
    handle::HostHandle,
    remote::Remote,
    winit_host_builder::WinitHostBuilder,
};
pub use icons::error::{IconTableError, SvgParseError};
pub use icons::icon_set::IconSet;
pub use icons::icon_table::{IconDefinition, IconTable};
pub use image_registry::error::ImageSizeError;
pub use image_registry::image_handle::ImageHandle;
pub use palantir_derive::EffectParams;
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
pub use primitives::input::input_policy::InputPolicy;
pub use primitives::input::interaction::click::Click;
pub use primitives::input::interaction::drag::{Drag, DragPhase};
pub use primitives::input::interaction::drag_state::DragState;
pub use primitives::input::interaction::input_delta::InputDelta;
pub use primitives::input::interaction::pointer_action::PointerAction;
pub use primitives::input::interaction::pointer_button_phase::PointerButtonPhase;
pub use primitives::input::interaction::pointer_button_state::PointerButtonState;
pub use primitives::input::interaction::pointer_edge::PointerEdge;
pub use primitives::input::interaction::response::Response;
pub use primitives::input::interaction::scroll_delta::ScrollDelta;
pub use primitives::input::interaction::scroll_input::ScrollInput;
pub use primitives::input::interaction::wheel_delta::WheelDelta;
pub use primitives::input::key_class::{KeyClass, KeyFilter};
pub use primitives::input::keyboard::key::Key;
pub use primitives::input::keyboard::key_press::KeyPress;
pub use primitives::input::keyboard::key_text::KeyText;
pub use primitives::input::keyboard::modifiers::Modifiers;
pub use primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
pub use primitives::input::sense::Sense;
pub use primitives::input::shortcut::error::ParseShortcutError;
pub use primitives::input::shortcut::{Shortcut, ShortcutMods};
pub use primitives::input::tab_end::TabEnd;
pub use primitives::input::watch::{KeyboardWake, PointerWake};
pub use primitives::input::zoom_factor::ZoomFactor;
pub use primitives::layout::align::{Align, HAlign, VAlign};
pub use primitives::layout::anchor::{Anchor, AnchorAlign};
pub use primitives::layout::axis::Axis;
pub use primitives::layout::clip_mode::ClipMode;
pub use primitives::layout::grid_cell::GridCell;
pub use primitives::layout::justify::Justify;
pub use primitives::layout::sizing::{SizeSpec, Sizing};
pub use primitives::layout::track::Track;
pub use primitives::layout::visibility::Visibility;
pub use primitives::math::num::Number;
pub use primitives::paint::border::Border;
pub use primitives::paint::chrome::Chrome;
pub use primitives::paint::content_type::ContentType;
pub use primitives::paint::image::Image;
pub use primitives::paint::image::error::ImageDataError;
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
pub use shape::paint_animation::{
    PaintAnimation, PaintChannels, PaintRange, PaintRepeat, PaintSteps, PaintTiming,
};
pub use shape::polyline::PolylineShape;
pub use shape::rect::RectShape;
pub use shape::text::TextShape;
pub use shape::triangle::TriangleShape;
pub use text::error::FontLoadError;
pub use text::font_family::FontFamily;
pub use text::font_scope::FontScope;
pub use text::font_slant::FontSlant;
pub use text::font_source::FontSource;
pub use text::font_weight::FontWeight;
pub use text::glyph_font::GlyphFont;
pub use text::glyphs::TextGlyphs;
pub use text::glyphs::glyph_line::GlyphLine;
pub use text::placed_glyph::{GlyphRasterKey, PlacedGlyph};
pub use text::probe::Caret;
pub use text::probe::TextProbe;
pub use text::run::TextRun;
pub use text::shaper::TextShaper;
pub use text::wrap::TextWrap;
pub use theme::Theme;
pub use theme::button::ButtonTheme;
pub use theme::checkbox::CheckboxTheme;
pub use theme::close_shown::CloseShown;
pub use theme::color_picker::ColorPickerTheme;
pub use theme::color_scheme::ColorScheme;
pub use theme::combo_box::ComboBoxTheme;
pub use theme::dock::DockTheme;
pub use theme::drag_value::DragValueTheme;
pub use theme::error::ThemeEffectError;
pub use theme::expander::ExpanderTheme;
pub use theme::float_material::FloatMaterial;
pub use theme::focus_ring::FocusRingTheme;
pub use theme::loaded_theme::LoadedTheme;
pub use theme::look::WidgetLook;
pub use theme::look::animated_look::AnimatedLook;
pub use theme::look::engagement::Engagement;
pub use theme::look::press_effect::PressEffect;
pub use theme::look::slot_defaults::SlotDefaults;
pub use theme::look::stateful_look::StatefulLook;
pub use theme::menu::MenuTheme;
pub use theme::menu::menu_item::MenuItemTheme;
pub use theme::menu_bar::MenuBarTheme;
pub use theme::metrics::Metrics;
pub use theme::metrics::RadiusSteps;
pub use theme::metrics::ShadowGeometry;
pub use theme::metrics::SpaceSteps;
pub use theme::metrics::StrokeSteps;
pub use theme::metrics::TextSteps;
pub use theme::modal::ModalTheme;
pub use theme::palette::Palette;
pub use theme::popup::PopupTheme;
pub use theme::progress_bar::ProgressBarTheme;
pub use theme::radio::RadioTheme;
pub use theme::scrollbar::ScrollbarTheme;
pub use theme::segmented::SegmentedTheme;
pub use theme::separator::SeparatorTheme;
pub use theme::slider::{SliderColors, SliderTheme};
pub use theme::spinner::SpinnerTheme;
pub use theme::splitter::SplitterTheme;
pub use theme::switch::SwitchTheme;
pub use theme::tabs::TabsTheme;
pub use theme::text_edit::TextEditTheme;
pub use theme::text_style::TextStyle;
pub use theme::text_style_overrides::TextStyleOverrides;
pub use theme::toggle::ToggleTheme;
pub use theme::tooltip::TooltipTheme;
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
pub use ui::record_pass::RecordPass;
pub use ui::recorder::Recording;
pub use ui::routes::OpenEdit;
pub use ui::ui_preferences::UiPreferences;
pub use ui::window::Window;
pub use ui::window_settings::WindowSettings;
pub use widget_core::click_outside::ClickOutside;
pub use widget_core::configure::Configure;
pub use widget_core::inner_response::InnerResponse;
pub use widget_core::menu_landing::MenuLanding;
pub use widget_core::overlay_response::{OverlayClose, OverlayResponse};
pub use widget_core::value_response::ValueResponse;
pub use widgets::block::Block;
pub use widgets::bound_num::BoundNum;
pub use widgets::button::Button;
pub use widgets::checkbox::Checkbox;
pub use widgets::color_button::ColorButton;
pub use widgets::color_field::ColorField;
pub use widgets::color_picker::ColorPicker;
pub use widgets::color_picker::swatch_row::SwatchRow;
pub use widgets::color_strip::ColorStrip;
pub use widgets::color_swatch::ColorSwatch;
pub use widgets::combo_box::{ComboBox, ComboBoxList};
pub use widgets::dock::allowed_splits::AllowedSplits;
pub use widgets::dock::dock_layout::DockLayout;
pub use widgets::dock::dock_operation::{DockDrop, DockOperation};
pub use widgets::dock::dock_path::DockPath;
pub use widgets::dock::dock_state::{DockState, TabAddress};
pub use widgets::dock::dock_tab::DockTab;
pub use widgets::dock::dock_tabs::{DockTabMenu, DockTabs};
pub use widgets::dock::dock_view::DockView;
pub use widgets::dock::error::DockError;
pub use widgets::dock::split_side::SplitSide;
pub use widgets::dock::tab_group::{TabGroup, TabGroupId};
pub use widgets::drag_value::DragValue;
pub use widgets::editable_label::{EditableLabel, EditableLabelResponse};
pub use widgets::expander::Expander;
pub use widgets::expander::ExpanderResponse;
pub use widgets::gpu_view::GpuView;
pub use widgets::grid::Grid;
pub use widgets::menu::Menu;
pub use widgets::menu::menu_item::MenuItem;
pub use widgets::menu::menu_separator::MenuSeparator;
pub use widgets::menu_bar::{MenuBar, MenuBarMenus};
pub use widgets::modal::Modal;
pub use widgets::panel::Panel;
pub use widgets::popup::Popup;
pub use widgets::popup::popup_trigger::PopupTrigger;
pub use widgets::progress_bar::ProgressBar;
pub use widgets::radio_group::{RadioGroup, RadioLook, RadioOption, RadioOptions};
pub use widgets::scroll::Scroll;
pub use widgets::scroll::bars::BarMode;
pub use widgets::scroll::zoom_config::{ZoomConfig, ZoomModifier, ZoomPivot};
pub use widgets::separator::Separator;
pub use widgets::slider::Slider;
pub use widgets::spinner::Spinner;
pub use widgets::splitter::Splitter;
pub use widgets::splitter::split_half::SplitHalf;
pub use widgets::splitter::split_size::SplitSize;
pub use widgets::switch::Switch;
pub use widgets::tabs::tab_chip::TabChip;
pub use widgets::tabs::tab_item::TabItem;
pub use widgets::tabs::tab_key::TabKey;
pub use widgets::tabs::tab_move::TabMove;
pub use widgets::tabs::tab_strip::{TabOverflow, TabStrip, TabStripResponse};
pub use widgets::tabs::tabbed_view::{TabbedView, TabbedViewResponse};
pub use widgets::text::Text;
pub use widgets::text_edit::{TextEdit, TextEditResponse};
pub use widgets::tooltip::Tooltip;
pub use widgets::tooltip::TooltipResponse;
pub use window::cursor_icon::CursorIcon;
pub use window::error::ScreenshotError;
pub use window::screenshot::{Screenshot, ScreenshotId};
pub use window::vsync::Vsync;
pub use window::waker::Waker;
pub use window::window_commands::WindowCommand;
pub use window::window_config::WindowConfig;
pub use window::window_geometry::WindowGeometry;
pub use window::window_placement::WindowPlacement;
pub use window::window_token::WindowToken;
