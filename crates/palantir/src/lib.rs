#![cfg_attr(
    feature = "winit",
    expect(
        rustdoc::bare_urls,
        reason = "the README's showcase recording is a bare GitHub attachment URL, the only form GitHub expands into an inline player"
    )
)]
// Asks a doc of the facade's own items, and `cargo surface` of each one it re-exports. Set here, as
// the workspace's `[lints]` would reach the tests and the examples too.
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
//! - [`Ui`] records the widgets, and [`Frame::begin`] gives it as it opens the window;
//!   [`Ui::layer`] switches which [`Layer`] arena (main / popup / modal / menu / tooltip / debug /
//!   pointer) receives records.
//! - Widgets are builders ended by `show(ui)`: [`Button`], [`Text`], [`TextEdit`],
//!   [`Slider`], [`Checkbox`], [`ComboBox`], [`Scroll`], [`Popup`], [`Modal`] and
//!   more. Containers are [`Panel`] (stacks, wrapping stacks and layers), [`Grid`] and
//!   [`Canvas`]; an arrangement of your own is a [`widget::Layout`].
//! - [`Configure`] carries the settings every node shares (identity, size, padding, margin,
//!   alignment, visibility). It is a trait, so it must be in scope.
//! - [`Theme`] is the serializable style tree: the window's [`BaseTheme`] and every widget's look,
//!   [`WidgetsTheme`].
//! - [`GpuView`] shows your [`GpuPaint`], a `wgpu` renderer, in a widget, and any number of views
//!   share what it built.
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
//!   ([`Assets::load_theme`] makes one for [`WindowSettings`]; [`UiPreferences::color_scheme`]
//!   picks which shows; [`BaseTheme::transition`] blends a change), with per-widget bundles
//!   ([`WidgetsTheme::button`], [`WidgetsTheme::slider`]). Your own widgets' looks join it as a
//!   [`widget::ThemePart`] of a [`ThemeSet`].
//! - **`style(&…Theme)`** overrides the bundle for one call site; it takes an
//!   `Option`, so `.style(overrides.as_ref())` works.
//! - **A per-axis setter** ([`Text::color`], [`Separator::color`],
//!   [`Spinner::stroke_width`], [`Modal::scrim`]) overrides one field.
//!
//! The third door exists only where an axis has one meaning: [`Separator`] draws one rule, but
//! [`Slider`] has a track, fill and knob and [`Button`] a color per state, so those take the
//! bundle. [`Chrome`] follows the same rule: widgets with one panel behind them have `chrome()`
//! ([`Panel`], [`Grid`], [`Canvas`], [`Block`], [`Scroll`], [`Popup`],
//! [`PopupTrigger`], [`Modal`], [`Tooltip`], [`Menu`]).
//!
//! # Feature flags
//!
//! | flag | default | what it does |
//! | --- | --- | --- |
//! | `winit` | yes | The winit-backed [`WinitHost`]; without it only [`OffscreenHost`] exists. Implies `system-clipboard`. |
//! | `system-clipboard` | via `winit` | Backs the clipboard with the desktop's; [`OffscreenHost`] opts in via [`OffscreenHostBuilder::system_clipboard`], and [`WinitHost`] opts out via [`WinitHostBuilder::system_clipboard`]. Otherwise an in-process buffer. |
//! | `gpu-debug-markers` | no | GPU debug groups around every draw step for RenderDoc / Xcode captures; costs two commands and a label copy per step. |
//! | `profile-with-tracy` | no | A Tracy zone per frame pass and a frame set per window. Needs the Tracy viewer. |
//! | `internals` | no | The `internals` module (fixtures, the headless test GPU, the reach-ins tests and benches read, and the bench kit). Every test and bench build of this crate turns it on. **Not a supported API.** |
//! | `png` | no | Reads and writes an [`Image`] as a PNG, and adds the `golden` module for golden-image tests of suites that draw through Palantir. |
//!
//! # Color
//!
//! [`RgbaF32`] holds **straight-alpha linear RGB**. The constructors
//! ([`RgbaF32::srgb`], [`RgbaF32::hex`], [`RgbaF32::from_srgba8`]) read sRGB and
//! linearize; [`RgbaF32::new`] takes values already linear. Blending, anti-aliasing
//! and animation run in linear, and the sRGB encode happens on the GPU at swapchain
//! write, so sRGB values put into [`RgbaF32`] directly come out wrong.

#[cfg(feature = "png")]
pub use palantir_core::golden;
pub use palantir_core::{
    AddedShape, Align, Anchor, AnchorAlign, Animated, AnimatedLook, AnimationKey, AnimationRequest,
    AnimationSlot, AnimationSpec, App, ArcShape, Assets, Axis, BackdropEffect, BackdropFallback,
    BackdropReach, BaseTheme, BatchKind, Border, Brush, Caret, Chrome, CircleShape, Click,
    ClickOutside, ClipMode, ClipboardError, ColorCoords, ColorEffect, ColorModel, ColorRamp,
    ColorScheme, Commands, Configure, ConicGeometry, ContentHash, ContentType, Corners,
    CubicBezier, CursorIcon, CurveShape, Dash, DebugOverlayConfig, Display, Drag, DragPhase,
    Easing, EditEnd, EffectError, EffectKind, EffectName, EffectPaint, EffectParam, EffectParams,
    EffectSource, Engagement, EntryMismatch, ErrorChain, Fit, FloatMaterial, FocusPolicy,
    FocusRingTheme, FontFamily, FontLoadError, FontScope, FontSlant, FontWeight, Frame, FramePaint,
    FrameReport, FrostedParams, GlassParams, GlyphFont, GlyphLine, GlyphRasterKey, GpuFrameCtx,
    GpuInitCtx, GpuPaint, GpuPainter, GpuPassStats, Gradient, GradientGeometry, GradientStops,
    HAlign, IconHandle, IconPaint, IconSet, IconTable, IconTableError, Image, ImageDataError,
    ImageDownsample, ImageFilter, ImageHandle, ImagePaint, ImageSizeError, ImageState, ImePreedit,
    InkError, InputDelta, InputEvent, InspectedWidget, InternedStr, Interpolation, Key, KeyClass,
    KeyFilter, KeyPress, KeyScope, KeyText, Layer, LayerScope, Layers, Lens, LineCap, LineJoin,
    LinearGeometry, LoadedTheme, LoopPolicy, Material, MaterialEffect, MaterialPaint, Mesh,
    MeshShape, Metrics, Modifiers, MotionRole, Number, OpenEdit, OpenWindowError, OverlayClose,
    PLATFORM, Paint, PaintAnimation, PaintCurve, PaintError, PaintRepeat, PaintedBy, Palette,
    ParamMismatch, ParamType, ParamValue, ParseColorError, ParseShortcutError, ParseSvgError,
    PipelineStats, PlacedGlyph, Platform, PointerButton, PointerEvent, PointerKind, PointerWake,
    PolylineShape, Preference, PressEffect, PressParams, PressState, QuadraticBezier,
    RadialGeometry, RadiusSteps, RasterImage, Recording, Rect, RectShape, ReducedEffect, Reduction,
    Reductions, Response, RgbaF32, Screenshot, ScreenshotError, ScrollInput, Sense, Shadow,
    ShadowGeometry, ShadowKind, Shape, Shortcut, ShortcutMods, ShownFrame, Size, SizeSpec, Sizing,
    SlotDefaults, SpaceSteps, Spacing, Span, SpanRangeError, Spread, SrgbaU8, StatefulLook, Stop,
    Stroke, StrokeSteps, SystemScale, TabEnd, TextAffinity, TextGlyphs, TextInput, TextPos,
    TextProbe, TextRun, TextShape, TextShaper, TextSteps, TextStyle, TextStyleOverrides, TextWrap,
    ThemeError, ThemeSet, ToAction, TranslateScale, TriangleShape, Ui, UiCommands, UiPreferences,
    UserScale, VAlign, Visibility, Vsync, Waker, WgslError, WheelDelta, WidgetId, WidgetLook,
    Window, WindowCommand, WindowConfig, WindowGeometry, WindowPlacement, WindowSettings,
    WindowToken, ZoomFactor, bytemuck, fmt, glam, wgpu, widget,
};
#[cfg(feature = "png")]
pub use palantir_core::{DecodePngError, PngDecoderError};
pub use palantir_host::{
    AgentWindow, AppQuery, AppRead, Found, Harness, HarnessBuilder, HarnessDepth, HarnessSession,
    Locate, LocateError, LocateMiss, Locator, OffscreenHost, OffscreenHostBuilder, OffscreenTime,
    PlayError, PlayStep, StepError,
};
#[cfg(feature = "winit")]
pub use palantir_host::{
    HostHandle, HostHandleError, Remote, WinitHost, WinitHostBuilder, WinitHostError,
};
#[cfg(feature = "winit")]
pub use palantir_render::SurfaceError;
pub use palantir_render::{
    DeviceRequirements, DeviceRequirementsError, Drawn, DrawnFill, DrawnPaint, DrawnPath, Gpu,
    GpuRequestError, GpuWait, PowerPreference, RenderTarget, RequestedGpu, TargetFormat,
};
pub use palantir_widgets::{
    AllowedSplits, BarMode, Block, Button, Canvas, CanvasLayout, CanvasScope, Checkbox,
    ColorButton, ColorField, ColorPicker, ColorStrip, ColorSwatch, ComboBox, DockDrop, DockError,
    DockLayout, DockOperation, DockPath, DockState, DockTab, DockTabs, DockView, DragValue, Edit,
    EditableLabel, Expander, Fractional, Glyph, GlyphPaint, GpuView, Grid, GridCell, GridLayout,
    GridScope, Justify, Menu, MenuBar, MenuBarMenus, MenuItem, MenuLanding, MenuSeparator, Modal,
    Numeric, Panel, PipLook, Popup, PopupTrigger, ProgressBar, RadioGroup, RadioLook, RadioOption,
    RadioOptions, Scroll, Separator, Slider, Spinner, SplitHalf, SplitSide, SplitSize, Splitter,
    Stack, SwatchRow, Switch, TabAddress, TabChip, TabGroup, TabGroupId, TabItem, TabKey, TabMove,
    TabOperation, TabOverflow, TabStrip, TabbedView, Text, TextEdit, TextEvent, Tooltip, Track,
    WrapStack, ZoomConfig, ZoomModifier, ZoomPivot,
};
pub use palantir_widgets::{
    ButtonTheme, CheckboxTheme, CloseShown, ColorPickerTheme, ComboBoxTheme, DockTheme,
    DragValueTheme, ExpanderTheme, MenuBarTheme, MenuItemTheme, MenuTheme, ModalTheme, PopupTheme,
    ProgressBarTheme, RadioTheme, ScrollbarTheme, SegmentedTheme, SeparatorTheme, SliderColors,
    SliderTheme, SpinnerTheme, SplitterTheme, SwitchTheme, TabsTheme, TextEditTheme, Theme,
    ToggleTheme, TooltipTheme, WidgetsTheme,
};

/// Everything that does not ship. **Not a supported API.**
#[cfg(feature = "internals")]
pub mod internals;
