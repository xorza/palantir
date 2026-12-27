//! The recorder: [`Ui`], the handle a widget authors a frame through, and the retained state that
//! frame reads and writes. `window_frames` holds it and runs the frame. It records through `Node`
//! and shapes, never through a widget, so it sits below the authoring layer.

pub(crate) mod added_shape;
pub(crate) mod app;
#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod edit_end;
pub(crate) mod frame_cause;
pub(crate) mod frame_report;
pub(crate) mod frame_runtime;
mod frame_stats_readout;
mod host_seam;
pub(crate) mod inspected_widget;
pub(crate) mod layer_scope;
pub(crate) mod layout_reads;
pub(crate) mod loop_policy;
mod overlay_stack;
pub(crate) mod record_pass;
pub(crate) mod resolved_preferences;
pub(crate) mod resources;
pub(crate) mod ui_preferences;
mod window;
pub(crate) mod window_frames;

use crate::animation::animated::Animated;
use crate::animation::animation_map_typed::AnimationClock;
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::animation::motion_role::MotionRole;
use crate::animation::pass_stamp::PassStamp;
use crate::cascade::Cascade;
use crate::clipboard::Clipboard;
use crate::diagnostics::DebugOverlayConfig;
use crate::diagnostics::frame_stats::FrameStats;
use crate::diagnostics::gpu_pass_stats::GpuPassStats;
use crate::display::Display;
use crate::display::user_scale::UserScale;
use crate::effect::effect_source::EffectSource;
use crate::effect::error::EffectError;
use crate::gpu::gpu_paint::gpu_views::RecordedView;
use crate::icons::icon_set::IconSet;
use crate::icons::icon_table::IconTable;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_handle::ImageHandle;
use crate::input::Input;
use crate::input::key_reader::KeyReader;
use crate::primitives::effect::effect_kind::EffectKind;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::effect_params::EffectParams;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_policy::InputPolicy;
use crate::primitives::input::interaction::pointer_action::PointerAction;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyClass;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerEvent;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
use crate::primitives::input::watch::{KeyboardWake, PointerWake};
use crate::primitives::layout::layout_mode::{GridDefId, ScrollbarsDefId};
use crate::primitives::layout::track::Track;
use crate::primitives::math::animatable::Animatable;
use crate::primitives::math::domain::vec2;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::primitives::reduction::Reductions;
use crate::primitives::text::interned_str::InternedStr;
use crate::primitives::text::text_input::TextInput;
use crate::renderer::frontend::FrameScene;
use crate::scene::forest::Forest;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::layer::Layer;
use crate::scene::node::Node;
use crate::scene::node::inherited::Inherited;
use crate::scene::scrollbars_def::ScrollbarsDef;
use crate::scene::seen_ids::ResolvedId;
use crate::scene::tree::NodeChrome;
use crate::shape::PaintedBy;
use crate::shape::paint::lowered_ring::LoweredRing;
use crate::shape::record_store::Resolve;
use crate::text::error::FontLoadError;
use crate::text::font_family::FontFamily;
use crate::text::font_source::FontSource;
use crate::text::probe::TextProbe;
use crate::text::run::TextRun;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::error::ThemeEffectError;
use crate::ui::added_shape::AddedShape;
use crate::ui::frame_runtime::FrameRuntime;
use crate::ui::host_seam::HostSeam;
use crate::ui::inspected_widget::InspectedWidget;
use crate::ui::layer_scope::LayerScope;
use crate::ui::layout_reads::{LayoutReads, RowFit, ScrollHold};
use crate::ui::overlay_stack::OverlayStack;
use crate::ui::record_pass::RecordPass;
use crate::ui::resources::UiResources;
use crate::ui::ui_preferences::UiPreferences;
use crate::ui::window::memory::Memory;
use crate::ui::window::window_theme::{Motion, WindowTheme};
use crate::window::cursor_icon::CursorIcon;
use crate::window::error::ScreenshotError;
use crate::window::ime_area::{ImeArea, ImeRequest};
use crate::window::screenshot::{Screenshot, ScreenshotId};
use crate::window::vsync::Vsync;
use crate::window::waker::Waker;
use crate::window::window_config::WindowConfig;
use crate::window::window_geometry::WindowGeometry;
use crate::window::window_token::WindowToken;
use glam::Vec2;
use std::fmt;
use std::num::NonZeroU32;
use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

/// Recorder and input/response broker. Coordinates are logical pixels; `Display::scale_factor`
/// converts to physical at the wgpu boundary. Fields are private so widgets share one method
/// surface.
///
/// It repeats the reads of the crate's `Input`, each sugar over the one there, as call sites read
/// better; a new read is written twice. Refused: a public `Ui::input()`, as egui's
/// `ui.input(|i| …)` reads, which makes each call longer; a trait for the reads, which each caller
/// imports and which takes `const fn` off them.
#[derive(Debug)]
pub struct Ui {
    forest: Forest,
    /// This window's theme for each scheme, the scheme it shows and the transition between them.
    window_theme: WindowTheme,
    memory: Memory,
    resources: UiResources,
    input: Input,
    frame_runtime: FrameRuntime,
    host: HostSeam,
    overlays: OverlayStack,
    layout_reads: LayoutReads,
}

/// Widget-facing authoring API; mostly one-line delegations to sealed subsystems. The host's side
/// is on `WindowFrames`.
impl Ui {
    fn new(resources: UiResources) -> Self {
        let preferences = resources.settings().resolve();
        Self {
            forest: Forest::new(resources.text().family_keys()),
            window_theme: WindowTheme::new(preferences.scheme),
            resources,
            memory: Memory::default(),
            input: Input::new(),
            frame_runtime: FrameRuntime::new(preferences),
            host: HostSeam::default(),
            overlays: OverlayStack::default(),
            layout_reads: LayoutReads::default(),
        }
    }

    /// Which pass of its frame this record is; read it before work that must not replay.
    #[inline]
    pub const fn record_pass(&self) -> RecordPass {
        self.frame_runtime.record_pass
    }

    pub(crate) const fn frame_scene(&self) -> FrameScene<'_> {
        FrameScene {
            forest: &self.forest,
            layout: &self.input.arranged.layout,
            cascade: &self.input.arranged.cascade,
            stamp: self.frame_runtime.stamp(),
        }
    }

    pub(crate) const fn cascade(&self) -> &Cascade {
        &self.input.arranged.cascade
    }

    pub(crate) const fn input(&self) -> &Input {
        &self.input
    }

    /// A handle that asks this window for a frame from any thread: see [`Waker`].
    pub fn waker(&self) -> Waker {
        self.host.waker.clone()
    }

    /// The theme this frame shows: the one of the scheme it shows ([`Self::color_scheme`]), or a
    /// blend on its way there under [`Theme::transition`]. `.clone()` is a refcount bump, so a
    /// style can outlive the `show(ui)` reborrow; a handle kept past the frame makes the next blend
    /// copy the theme:
    ///
    /// ```
    /// # use palantir::{Button, Ui};
    /// # fn file_button(ui: &mut Ui) {
    /// let theme = ui.theme().clone();
    /// Button::new().label("File").style(&theme.button).show(ui);
    /// # }
    /// ```
    #[inline]
    pub const fn theme(&self) -> &Rc<Theme> {
        self.window_theme.shown()
    }

    /// This window's theme for `scheme`, shown or not. [`Theme::stock`] until set.
    #[inline]
    pub const fn scheme_theme(&self, scheme: ColorScheme) -> &Rc<Theme> {
        self.window_theme.get(scheme)
    }

    /// Replace this window's theme for `scheme`; takes an `Rc` so swapping prebuilt themes copies
    /// nothing, and a theme equal to the one the slot holds changes nothing. The other scheme's
    /// waits until its scheme shows.
    ///
    /// The shown scheme's moves there from the next frame, this one keeping what it shows, under
    /// [`Theme::transition`], as Flutter's `AnimatedTheme` shows each frame's lerp. A turn of the
    /// scheme runs the same way, under the transition of the theme it turns to. A change mid-way
    /// starts from the blend shown.
    ///
    /// Where transitions snap, it applies at once to the widgets recorded after the call, and asks
    /// for a frame that records the rest under it. Transitions snap ([`AnimationSpec::SNAP`])
    /// before the window's second frame, in the first frame after the window was hidden, and with
    /// motion reduced ([`Reductions::motion`]) or power reduced ([`Reductions::power`]). A theme
    /// that differs in its transition alone counts as a change.
    ///
    /// A live edit, one theme a frame, blends too: under [`AnimationSpec::THEME`] at 60 Hz it
    /// trails by 89 ms and adds 5 µs a frame over a snap on a laptop. Refused: a second method that
    /// snaps one change, and a window-wide spec, a mode each caller must restore. Set it on a
    /// change: a call each frame with an equal theme starts nothing, but builds and compares a
    /// whole theme.
    ///
    /// ```
    /// # use palantir::{ColorScheme, Preference, Theme, Ui, UiPreferences};
    /// # fn one_look(ui: &mut Ui) {
    /// // An app with one look sets it and pins its scheme.
    /// ui.set_scheme_theme(ColorScheme::Dark, Theme::stock(ColorScheme::Dark))
    ///     .expect("a stock theme names no press effect");
    /// ui.set_preferences(UiPreferences {
    ///     scheme: Preference::Fixed(ColorScheme::Dark),
    ///     ..ui.preferences()
    /// });
    /// # }
    /// ```
    ///
    /// Each effect its press slots name ([`PressEffect`](crate::PressEffect)) builds with its
    /// alternatives at the next frame that draws, the other scheme's theme's included, so no later
    /// press, turn of the scheme or switch of a preference stalls on a build. A theme another set
    /// replaces before that frame builds nothing. Refused: a build at the first press, which stalls
    /// that frame; a build at the set, which a later set before the frame makes for nothing.
    ///
    /// # Errors
    ///
    /// A [`ThemeEffectError`] when a press slot names an effect not loaded, or not one over
    /// [`PressParams`](crate::PressParams), or a slot's material is not loaded, is not a
    /// material's, or takes another count of parameter lanes than the material holds; the theme
    /// held before stays.
    pub fn set_scheme_theme(
        &mut self,
        scheme: ColorScheme,
        theme: impl Into<Rc<Theme>>,
    ) -> Result<(), ThemeEffectError> {
        let theme = theme.into();
        theme.check_effects(self.resources.effects())?;
        let motion = self.theme_motion(self.frame_runtime.render_frame_idx);
        if self.window_theme.set(scheme, theme, motion) {
            self.frame_runtime.request_repaint();
        }
        Ok(())
    }

    /// Whether a change of the shown theme made in render frame `changed_in`, or after it and before
    /// the next, may animate. Not before the window's second frame: a change before or during the
    /// first lands on a window that showed nothing, and one right after it is the system's first
    /// answer (`SystemFollow::start`'s timeout).
    const fn theme_motion(&self, changed_in: u64) -> Motion {
        if !self.motion_snaps(MotionRole::Decorative) && changed_in > 1 {
            Motion::Animate
        } else {
            Motion::Snap
        }
    }

    /// Whether a value transition of `role` lands on its end this frame: a decorative one while
    /// motion is reduced, or power is and the motion preference follows the system
    /// (`ResolvedPreferences::transitions`); any one when the window shows again after a hidden
    /// span, where a motion that ran unseen would finish late.
    #[inline]
    const fn motion_snaps(&self, role: MotionRole) -> bool {
        self.host.window_frame.edges.shown_again
            || (matches!(role, MotionRole::Decorative)
                && self.frame_runtime.preferences.transitions.is_reduced())
    }

    /// The person's picks over the system's answers; each
    /// [`Preference::System`](crate::Preference::System) until set. App-global.
    #[inline]
    pub fn preferences(&self) -> UiPreferences {
        self.resources.settings().preferences()
    }

    /// Hold the person's picks and ask every window for a frame when one moved. App-global.
    /// Persisting the picks is the app's.
    pub fn set_preferences(&mut self, preferences: UiPreferences) {
        if self.resources.settings().set_preferences(preferences) {
            self.frame_runtime.request_repaint();
        }
    }

    /// The scheme this frame shows: [`UiPreferences::scheme`] resolved against
    /// [`Self::system_color_scheme`], or [`ColorScheme::FALLBACK`] where nothing reports one.
    #[inline]
    pub const fn color_scheme(&self) -> ColorScheme {
        self.window_theme.scheme()
    }

    /// The scheme the system reports, whatever the preference; `None` where nothing reports one,
    /// as in a [`Harness`](crate::Harness) until its test sets one.
    #[inline]
    pub fn system_color_scheme(&self) -> Option<ColorScheme> {
        self.resources.settings().system_color_scheme()
    }

    /// The reductions this frame runs under: [`UiPreferences`]' three resolved against
    /// [`Self::system_reductions`] at the frame's start, so no frame mixes two. App-global.
    #[inline]
    pub const fn reductions(&self) -> Reductions {
        self.frame_runtime.preferences.reductions
    }

    /// The reductions the system asks for, whatever the preferences; each `Unreduced` where
    /// nothing reports it, as transparency on Linux, and every one in a
    /// [`Harness`](crate::Harness) until its test sets it.
    #[inline]
    pub fn system_reductions(&self) -> Reductions {
        self.resources.settings().system_reductions()
    }

    /// Whether this frame runs with the frame rate reduced: [`UiPreferences::frame_rate`] resolved
    /// against [`Reductions::power`] at the frame's start. Then every host starts a frame at most
    /// at 30 Hz, on whole refresh periods, input frames included
    /// ([`FrameReport::earliest_repaint_at`](crate::FrameReport::earliest_repaint_at)), and paint
    /// loops run at that rate. App-global.
    #[inline]
    pub const fn is_frame_rate_reduced(&self) -> bool {
        self.frame_runtime.preferences.frame_rate.is_reduced()
    }

    /// At a frame's start, after its clock: move a theme transition one `dt` on, then adopt the
    /// scheme the app-global settings resolve to. A change of the shown theme moves the theme
    /// epoch, so the frame records again under it. A frame that snaps motion
    /// (`Self::motion_snaps`) snaps the theme; a scheme change starts its transition at the theme
    /// shown. The frame a running transition owes is asked for after the frame's plan takes this
    /// one's requests (`WindowFrames::open_frame`).
    fn advance_theme(&mut self) {
        // A scheme it adopts was picked, or answered by the system, after the frame before started.
        let motion = self.theme_motion(self.frame_runtime.render_frame_idx - 1);
        self.window_theme.advance(
            self.frame_runtime.dt,
            self.frame_runtime.preferences.scheme,
            motion,
        );
    }

    // `peek_*` reads without declaring a wake. Plain reads and the event streams declare "wake me
    // when this changes"; forgetting that freezes pointer-derived paint, while forgetting a peek
    // only costs frames. Watches are cleared pre-record: re-call each active frame.

    /// Keep `shortcut` watched without reading it, for a menu item that shows a chord its parent
    /// reads outside the record. Duplicate watchers collapse.
    #[inline]
    pub(crate) fn watch_shortcut(&mut self, shortcut: impl Into<Shortcut>) {
        self.input.watch_shortcut(shortcut.into());
    }

    /// This frame's pointer events, of every class a reader watched last frame, and a watch of
    /// `wake`: an event of those classes, off-target too, is kept for the next frame and wakes it.
    /// Watches are cleared before each record pass, so a reader reads in every frame it wants
    /// events in. Gated like [`Self::keyboard_events`]: an overlay's scope empties it for the
    /// planes strictly below, since watches bypass hit-testing.
    #[inline]
    pub fn pointer_events(&mut self, wake: PointerWake) -> &[PointerEvent] {
        self.input.watch_pointer(wake);
        self.input.pointer_events_at(self.forest.cur_plane())
    }

    /// This frame's presses, in arrival order, and a watch of `wake`. A press reaches the stream
    /// when a widget is focused, or a reader watched its key, its chord or [`KeyboardWake::KEY`]
    /// in the pass before, so a reader with nothing focused passes `KEY`; a focused widget passes
    /// [`KeyboardWake::NONE`]. Gated like [`Self::pointer_events`].
    #[inline]
    pub fn keyboard_events(&mut self, wake: KeyboardWake) -> &[KeyPress] {
        self.input.watch_keyboard(wake);
        self.input.keyboard_events_at(self.forest.cur_plane())
    }

    /// `true` if `key` went down this frame, OS repeats included, whatever the modifiers, and the
    /// press was granted to this record position's scope. Outside every scope, a press no scope on
    /// the focus path claims: a focused button keeps its Enter from an app that declares no scope.
    ///
    /// A key reads in the pointer's words, pressed, [held](Self::key_held) and
    /// [released](Self::key_released), each whatever the modifiers, as Dear ImGui's
    /// `IsKeyPressed`, `IsKeyDown` and `IsKeyReleased` and egui's `key_pressed`, `key_down` and
    /// `key_released` read; a chord, whose modifiers match exactly, is a
    /// [shortcut](Self::shortcut_pressed). A press is routed; held and released are facts of the
    /// keyboard, as [`Self::modifiers`] is. Each watches its key, so an off-focus press or release
    /// wakes a frame.
    #[inline]
    pub fn key_pressed(&mut self, key: Key) -> bool {
        let reader = self.key_reader();
        self.input.key_pressed_at(reader, key)
    }

    /// `true` if `key` is down now, whatever the modifiers: from its press to its release, or to
    /// the surface losing the keyboard. Not routed.
    #[inline]
    pub fn key_held(&mut self, key: Key) -> bool {
        self.input.key_held(key)
    }

    /// `true` if `key` came up this frame, or was held when the surface lost the keyboard. A tap
    /// whose press and release share a frame reads pressed and released, not held. Not routed.
    #[inline]
    pub fn key_released(&mut self, key: Key) -> bool {
        self.input.key_released(key)
    }

    /// `true` if a press this frame matches `shortcut`, its modifiers exactly, and was granted to
    /// this record position's scope, as [`Self::key_pressed`] routes it.
    ///
    /// The read also watches the chord, so an off-focus press of it wakes the next frame. A read
    /// skipped behind a chord that fired, as the right side of `a || b` is, still watches.
    #[inline]
    pub fn shortcut_pressed(&mut self, shortcut: impl Into<Shortcut>) -> bool {
        let reader = self.key_reader();
        self.input.shortcut_pressed_at(reader, shortcut.into())
    }

    /// [`Self::key_pressed`] read as `reader` rather than the record position.
    #[inline]
    pub(crate) fn key_pressed_as(&mut self, reader: WidgetId, key: Key) -> bool {
        let reader = self.key_reader_as(reader);
        self.input.key_pressed_at(reader, key)
    }

    /// [`Self::shortcut_pressed`] read inside `reader`, as the scope around it, rather than at the
    /// record position: for a read made outside the node whose scope it speaks for.
    #[inline]
    pub(crate) fn shortcut_pressed_as(
        &mut self,
        reader: WidgetId,
        shortcut: impl Into<Shortcut>,
    ) -> bool {
        let reader = self.key_reader_as(reader);
        self.input.shortcut_pressed_at(reader, shortcut.into())
    }

    /// How many presses this frame match `shortcut`, OS repeats among them, read as
    /// [`Self::shortcut_pressed_as`] reads one.
    #[inline]
    pub(crate) fn shortcut_presses_as(
        &mut self,
        reader: WidgetId,
        shortcut: impl Into<Shortcut>,
    ) -> u32 {
        let reader = self.key_reader_as(reader);
        self.input.shortcut_presses_at(reader, shortcut.into())
    }

    /// Whether a press this frame matches `shortcut` and was granted to the scope `owner` itself:
    /// for an overlay that acts on the key, which one with no scope yet, as on the frame it opens,
    /// must not read as the content around it. Watches the chord, as [`Self::shortcut_pressed`]
    /// does.
    pub(crate) fn shortcut_granted_to(
        &mut self,
        owner: WidgetId,
        shortcut: impl Into<Shortcut>,
    ) -> bool {
        self.input.shortcut_granted_to(owner, shortcut.into())
    }

    /// A key activated the focused control `response` answers for: it reads as a click, and the
    /// control's focus ring shows. The one way a key activates a control.
    pub(crate) fn activate_by_key(&mut self, response: &mut Response) {
        response.activate();
        self.input.acted_by_key();
    }

    /// [`Input::class_struck_at`] read inside `reader`, as [`Self::shortcut_pressed_as`] is.
    #[inline]
    pub(crate) fn class_struck_as(&mut self, reader: WidgetId, class: KeyClass) -> bool {
        let reader = self.key_reader_as(reader);
        self.input.class_struck_at(reader, class)
    }

    fn key_reader(&self) -> KeyReader {
        KeyReader {
            plane: self.forest.cur_plane(),
            parent: self.forest.cur_parent_id(),
        }
    }

    fn key_reader_as(&self, reader: WidgetId) -> KeyReader {
        KeyReader {
            plane: self.forest.cur_plane(),
            parent: Some(reader),
        }
    }

    /// Re-record this frame after measure, once at most (roughly a 2x frame); prefer a layout
    /// driver. A widget's first record has no rect, so what reads it takes this pass, as egui's
    /// `Grid` takes through `request_discard`. Asked in the frame's second pass, it asks for the next
    /// frame. An app that asks in every pass has a relayout loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says.
    ///
    /// # Panics
    ///
    /// Panics outside a record pass.
    #[track_caller]
    pub fn request_relayout(&mut self) {
        // `FrameRuntime::begin_pass` clears the flag before the app runs, so a call outside a
        // record would be dropped silently.
        assert!(
            self.forest.is_recording(),
            "Ui::request_relayout outside a record pass: it re-runs *this* \
             frame's record, so there is nothing for it to retry",
        );
        self.frame_runtime.request_relayout();
    }

    /// Record this frame again if `hold`'s offset does not rest where it is in this frame's layout.
    pub(crate) fn hold_scroll(&mut self, hold: ScrollHold) {
        self.layout_reads.hold_scroll(hold);
    }

    /// Record this frame again if its layout moves `trigger`, whose [`Response`] an overlay hangs
    /// from. A rect that is not the one `trigger` has now came from elsewhere, and no layout makes
    /// it true.
    pub(crate) fn hold_anchor(&mut self, trigger: WidgetId, rect: Option<Rect>) {
        if self.input.arranged.cascade.screen_rect(trigger) == rect {
            self.hold_widget(trigger);
        }
    }

    /// Whether `fit`'s content overflows its room; this frame records again if its layout answers
    /// otherwise.
    pub(crate) fn hold_fit(&mut self, fit: RowFit) -> bool {
        let overflows = fit.overflows(&self.input.arranged);
        self.layout_reads.fit(fit, overflows);
        overflows
    }

    /// Record this frame again if its layout moves `widget`, which an overlay hangs from.
    pub(crate) fn hold_widget(&mut self, widget: WidgetId) {
        let rect = self.input.arranged.cascade.screen_rect(widget);
        self.layout_reads.anchor(widget, rect);
    }

    /// Monotonic time of the current frame, accumulated from host `dt`s. Pair with
    /// [`Self::request_repaint`] for continuous animation.
    #[inline]
    pub const fn now(&self) -> Duration {
        self.frame_runtime.stamp().time
    }

    /// Request the mouse cursor for this frame. Last writer wins; reset to
    /// [`CursorIcon::Default`] each record pass. Ignored headless.
    #[inline]
    pub const fn request_cursor(&mut self, cursor: CursorIcon) {
        self.host.window_requests.levels.cursor = cursor;
    }

    /// The cursor requested so far this record pass.
    #[inline]
    pub const fn cursor(&self) -> CursorIcon {
        self.host.window_requests.levels.cursor
    }

    /// Set this window's presentation pacing, a retained level; a real change recreates the
    /// swapchain after the frame.
    #[inline]
    pub const fn set_vsync(&mut self, vsync: Vsync) {
        self.host.window_requests.levels.vsync = vsync;
    }

    /// This window's presentation pacing, as last set or as the swapchain was opened.
    #[inline]
    pub const fn vsync(&self) -> Vsync {
        self.host.window_requests.levels.vsync
    }

    /// Ask the host for another frame after this one. Cleared at the top of every `frame`. An app
    /// that asks in every frame though nothing changes has an idle loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says.
    #[track_caller]
    pub const fn request_repaint(&mut self) {
        self.frame_runtime.ask_next(Location::caller());
    }

    /// Ask for an image of this frame, or between frames of the next that paints: the whole window
    /// for `None`, else `region` in logical pixels, clamped to the window that frame paints, and
    /// get the id to read the image by. The image arrives through [`Self::screenshot_taken`] in a
    /// frame after the device finishes the copy; on an [`OffscreenHost`](crate::OffscreenHost),
    /// [`wait_for_gpu`](crate::OffscreenHost::wait_for_gpu) and then one frame lands it. A frame
    /// paints in full when it asks. Asking a region again before a frame painted it, as a replayed
    /// record pass does, returns the same id.
    ///
    /// # Errors
    ///
    /// [`ScreenshotError::EmptyRegion`] for an empty region, or one wholly outside the window,
    /// and [`ScreenshotError::Full`] while the window owes eight images already; no image lands
    /// for either. An ask whose region lies outside the window of the frame that paints it, as one
    /// the window shrank past, lands nothing either.
    ///
    /// # Panics
    ///
    /// Panics if `region` is not finite: its corner and its size are *offsets*. A negative size is
    /// an empty region. The frame that takes the image panics where its pixels, 4 bytes each, pass
    /// the device's `max_buffer_size`, which
    /// [`DeviceRequirements::limits`](crate::DeviceRequirements) takes from the adapter.
    #[track_caller]
    pub fn request_screenshot(
        &mut self,
        region: Option<Rect>,
    ) -> Result<ScreenshotId, ScreenshotError> {
        if let Some(region) = region {
            vec2::offset(region.min);
            vec2::offset(Vec2::new(region.size.w, region.size.h));
            let window = self.frame_runtime.stamp().display.logical_rect();
            let holds_none = if window.is_paint_empty() {
                region.is_paint_empty()
            } else {
                region.clamp_to(window).is_paint_empty()
            };
            if holds_none {
                return Err(ScreenshotError::EmptyRegion);
            }
        }
        let id = self.host.screenshots.ask(region)?;
        self.frame_runtime.request_repaint();
        Ok(id)
    }

    /// The image the ask `id` of [`Self::request_screenshot`] got, during the one frame it lands
    /// in, as a response's `clicked` holds for the frame of the click; `None` in every other
    /// frame. Images land in the order asked, one per frame.
    pub fn screenshot_taken(&self, id: ScreenshotId) -> Option<&Screenshot> {
        self.host
            .window_frame
            .screenshot
            .as_deref()
            .filter(|screenshot| screenshot.id() == id)
    }

    /// Ask for a frame at `now + after` that runs the app, though nothing else asks one. The
    /// soonest ask holds, and only until a frame runs the app, for whatever cause: ask in each
    /// record that still needs the wake. A poll that asks for 100 ms in every record then wakes
    /// 100 ms after the last one. One shorter than a refresh asks for the next frame, as
    /// [`Self::request_repaint`] does.
    #[track_caller]
    pub fn request_repaint_after(&mut self, after: Duration) {
        self.frame_runtime
            .ask_record_after(after, Location::caller());
    }

    /// Open a top-level OS window addressed by `token`, unique among live windows. Deferred to the
    /// host after this frame, which applies every window's opens and closes in call order, the
    /// last call per token winning: a later `config` replaces an earlier one, a later
    /// [`Self::close_window`] cancels the open, and an open after a close of a live window
    /// recreates it. An open of a live `token` is ignored with a warning. A window the platform or
    /// GPU cannot open is logged and stays closed, so [`Self::is_window_open`] answers `false`. A
    /// [`Harness`](crate::Harness) records the command in its `window_commands` and answers `true`
    /// from the next frame on, though it runs no frame of that window; an
    /// [`OffscreenHost`](crate::OffscreenHost) records the command alone.
    ///
    /// # Panics
    ///
    /// Panics unless each size `config` holds is positive on both axes, as
    /// [`WindowConfig::with_inner_size`] asks.
    #[track_caller]
    pub fn open_window(&mut self, token: WindowToken, config: WindowConfig) {
        config.validate();
        self.host.window_requests.commands.open(token, config);
    }

    /// Request that the window addressed by `token` close, deferred and ordered like
    /// [`Self::open_window`]. No-op for an unknown `token`.
    #[inline]
    pub fn close_window(&mut self, token: WindowToken) {
        self.host.window_requests.commands.close(token);
    }

    /// Ask the window addressed by `token` to close, as its title bar's button does: its next frame
    /// reads [`Self::close_requested`], and it closes unless its app calls [`Self::keep_open`]. For
    /// a command of the app's own, as `Ctrl+Q`, that must not close over unsaved work; one that
    /// quits asks each window. Deferred and ordered like [`Self::open_window`]; a
    /// [`Self::close_window`] of `token` stands over it. No-op for an unknown `token`, and in the
    /// frame where `token`'s own window reads [`Self::close_requested`], which answers it. A
    /// [`Harness`](crate::Harness) asks its own window, and an
    /// [`OffscreenHost`](crate::OffscreenHost) records the command alone.
    #[inline]
    pub fn request_close(&mut self, token: WindowToken) {
        self.host.window_requests.commands.request_close(token);
    }

    /// `true` for the frame where the OS asked to close this window, or to quit the app, as Quit on
    /// macOS and the end of the session do, which asks every window, or where the app asked through
    /// [`Self::request_close`]. It auto-closes after the frame
    /// unless you call [`Self::keep_open`]:
    ///
    /// ```
    /// # use palantir::{Ui, WindowToken};
    /// # struct App { unsaved: bool, show_quit_dialog: bool }
    /// # impl App {
    /// # fn demo(&mut self, ui: &mut Ui, win: WindowToken) {
    /// if ui.close_requested() && self.unsaved {
    ///     ui.keep_open();               // veto this frame's auto-close
    ///     self.show_quit_dialog = true; // remember to prompt
    /// }
    /// // …later, on the dialog's "Discard"/"Save" button:
    /// ui.close_window(win);             // close for real
    /// # }
    /// # }
    /// ```
    ///
    /// An [`OffscreenHost`](crate::OffscreenHost) asks no close, so it is always `false` there; a
    /// [`Harness`](crate::Harness) asks one through
    /// [`request_close`](crate::Harness::request_close).
    #[inline]
    pub const fn close_requested(&self) -> bool {
        self.host.window_frame.edges.close_requested
    }

    /// Veto the auto-close pending from [`Self::close_requested`]. A window the person is not in
    /// comes to the front, or asks for attention under Wayland, so what the app asks in it is seen,
    /// and the end of the session waits, as far as the system lets an app hold it.
    #[inline]
    pub const fn keep_open(&mut self) {
        self.host.window_requests.close_vetoed = true;
    }

    /// This window's geometry for persist-and-restore: the place and the size it returns to from
    /// maximized or full screen, its live ones while it is neither. Position is `None` where the
    /// platform reports none (Wayland). The size is in the window manager's logical pixels (see
    /// [`Display::system_logical_size`]), since the platform never hears about
    /// [`Self::set_user_scale`]. An [`OffscreenHost`](crate::OffscreenHost) learns its size with
    /// its first frame, so before that the size is zero, which
    /// [`WindowConfig::with_geometry`] refuses.
    pub fn window_geometry(&self) -> WindowGeometry {
        let place = self.host.window_frame.place;
        WindowGeometry {
            inner_size: place
                .restored_size
                .unwrap_or_else(|| self.display().system_logical_size()),
            placement: place.placement,
        }
    }

    /// This app's debug-overlay flags, by value; modify then [`Self::set_debug_overlay`].
    ///
    /// ```
    /// # use palantir::{Checkbox, Configure, Ui};
    /// # fn demo(ui: &mut Ui) {
    /// let mut overlay = ui.debug_overlay();
    /// Checkbox::new(&mut overlay.damage_rect).label("damage rects").show(ui);
    /// Checkbox::new(&mut overlay.frame_stats).label("frame stats").show(ui);
    /// ui.set_debug_overlay(overlay);
    /// # }
    /// ```
    #[inline]
    pub fn debug_overlay(&self) -> DebugOverlayConfig {
        self.resources.settings().debug_overlay()
    }

    /// Replace this app's debug-overlay flags, visible in every window.
    #[inline]
    pub fn set_debug_overlay(&mut self, overlay: DebugOverlayConfig) {
        if self.resources.settings().set_debug_overlay(overlay) {
            self.frame_runtime.request_repaint();
        }
    }

    /// This window's most recent GPU instrumentation sample, published by the backend; empty
    /// unless the host collects GPU stats.
    pub fn gpu_pass_stats(&self) -> &GpuPassStats {
        &self.host.gpu_pass_stats
    }

    /// This frame's diagnostic counters, for the [`frame_stats`] overlay.
    ///
    /// [`frame_stats`]: crate::diagnostics::frame_stats
    fn frame_stats(&self) -> FrameStats {
        FrameStats {
            record_frame_idx: self.frame_runtime.record_frame_idx,
            render_frame_idx: self.frame_runtime.render_frame_idx,
            fps: self.frame_runtime.fps_ema,
            settle_frames: self.frame_runtime.settle_frames(),
            gpu: self.host.gpu_pass_stats.last_pass(),
        }
    }

    /// Whether the window addressed by `token` is live, as of this frame's start. In a
    /// [`Harness`](crate::Harness), whether the app opened it and has not closed it since.
    #[inline]
    pub fn is_window_open(&self, token: WindowToken) -> bool {
        self.resources.windows().contains(token)
    }

    /// Attach `shape` to the active node, covered by `paint`: each shape takes the paints its
    /// pipeline draws, listed as [`PaintedBy`]'s implementors. Direct text counts toward layout
    /// only on a leaf; container-owned text is an overlay shaped against the container's padded
    /// width. The added shape, `None` where the pair paints nothing, can still be animated at paint
    /// time ([`AddedShape::animate`]).
    ///
    /// The shape checks `paint` and records into the node, or drops it where it paints nothing: a
    /// transparent paint, a rect of no size that casts no shadow, empty text.
    ///
    /// # Panics
    ///
    /// When `paint` holds a value outside its kind, as [`Paint`](crate::Paint) lists, or draws
    /// what the shape's pipeline cannot, as [`PaintedBy`] lists; when a text's font size or line
    /// height is not a [length](crate::widget::domain::is_length); when it is an
    /// [`EffectPaint`](crate::EffectPaint) whose effect is not loaded, or loaded with other
    /// parameters or kind; while power is reduced, the same for the alternative it paints instead.
    ///
    /// ```
    /// # use palantir::{PaintAnimation, PaintCurve, PaintRepeat, Shape};
    /// # use palantir::{Rect, RgbaF32, Ui};
    /// # use std::time::Duration;
    /// # fn demo(ui: &mut Ui) {
    /// let rect = Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0));
    /// if let Some(shape) = ui.add_shape(rect, RgbaF32::WHITE) {
    ///     shape.animate(
    ///         PaintAnimation::alpha(0.4, 1.0)
    ///             .with_period(Duration::from_secs(2))
    ///             .with_curve(PaintCurve::SINE),
    ///     );
    /// }
    /// # }
    /// ```
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a shape and a paint are builder values, taken by value as a builder is; the draw borrows them for the call"
    )]
    pub fn add_shape<S: PaintedBy<P>, P>(&mut self, shape: S, paint: P) -> Option<AddedShape<'_>> {
        let paint = S::prepare(paint);
        shape.check(&paint);
        let draw = shape.draw(&paint);
        let reads_time = draw.reads_time();
        let resolve = Resolve {
            effects: self.resources.effects(),
            reductions: self.frame_runtime.preferences.reductions,
            material_fallback: self.theme().material_fallback,
        };
        let slot = self.forest.add_draw(draw, resolve)?;
        Some(AddedShape::new(self, slot, reads_time))
    }

    /// Load an icon set and get back an owning [`IconSet`]. Load once and hold it: each load is a
    /// set of its own, and dropping the last clone unloads the data and rasters at the next submit.
    /// No `Result`: a malformed icon is reported when drawn.
    #[inline]
    pub fn load_icons(&self, table: IconTable) -> IconSet {
        self.resources.icons().register(table)
    }

    /// Load an image and get back an owning [`ImageHandle`]; dropping the last clone frees the GPU
    /// texture. Keep `image` to refill it for [`ImageHandle::update`]. The whole image uploads in the
    /// frame that asks; [`Self::stream_image`] spreads a large one over several.
    ///
    /// # Errors
    ///
    /// An image axis exceeds the device's 2D texture limit.
    #[inline]
    pub fn load_image(&self, image: &Image) -> Result<ImageHandle, ImageSizeError> {
        self.resources.load_image(image)
    }

    /// [`Self::load_image`] in bands of rows, at most 8 MiB of texels a frame over every image that
    /// streams, so no frame pays for a large one. The image paints nothing until the last band
    /// lands, which [`ImageHandle::is_resident`] tells: draw a smaller one until then. While an
    /// image streams, each window that frames asks for another frame, which records. One that fits
    /// what the frame has left is resident at once.
    ///
    /// Takes the image, which it keeps until the last band lands: a device lost meanwhile starts it
    /// again on the next, where one that is too small for it leaves it not resident.
    ///
    /// # Errors
    ///
    /// An image axis exceeds the device's 2D texture limit.
    #[inline]
    pub fn stream_image(&self, image: Image) -> Result<ImageHandle, ImageSizeError> {
        self.resources.stream_image(image)
    }

    /// Register a font and return the [`FontFamily`] of its first face. Permanent (fontdb face ids
    /// are never reused). A collection registers every face, reachable via
    /// [`FontFamily::named`](crate::FontFamily::named). Re-shapes this frame's text, and every
    /// window runs another frame for it, so load a font once: a load each frame keeps them running.
    ///
    /// ```
    /// # fn load(ui: &palantir::Ui, iosevka: &'static [u8]) -> Result<(), palantir::FontLoadError> {
    /// let mono = ui.load_font(iosevka)?; // the bytes of `include_bytes!("Iosevka.ttf")`
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// Bytes only: a font on disk is read by the caller.
    ///
    /// # Errors
    ///
    /// [`FontLoadError::NoFaces`] when the bytes hold no parsable face,
    /// [`FontLoadError::FamilyNameTooLong`] when every family it names is longer than a
    /// [`FontFamily`] holds.
    #[inline]
    pub fn load_font(&self, source: impl Into<FontSource>) -> Result<FontFamily, FontLoadError> {
        self.resources.text().load_font(source)
    }

    /// Load the effect `source` under `name`, for the app's life, as a font loads; the same name
    /// again replaces it. The WGSL is parsed with palantir's prelude and validated, `fn effect` is
    /// checked against the contract ([`EffectSource`]), and its parameter struct against `U`,
    /// member for member. On a host with a device, its pipelines build when its source says
    /// ([`EffectSource::prebuild`]), and a wanted effect reloaded builds again before its next
    /// frame. Every window runs another frame for a load, so load an effect on a change: a load each
    /// frame keeps them running. Names that start with `palantir.` are palantir's stock effects
    /// ([`EffectName::RIPPLE`]). App-global. Refused: a handle that unloads an effect when it
    /// drops, a second route to one effect beside its name.
    ///
    /// # Errors
    ///
    /// An [`EffectError`] case; the effect loaded under `name` before, if any, stays.
    ///
    /// # Panics
    ///
    /// When `name` was loaded before with another parameter type, kind or count of image slots;
    /// when an alternative `source` names
    /// ([`ReducedEffect::Other`](crate::ReducedEffect::Other)) is not loaded yet, or with other
    /// ones.
    #[inline]
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a builder chain hands the source by value, and the registry keeps what checking \
                  it makes, not the source"
    )]
    pub fn load_effect<U: EffectParams, K: EffectKind>(
        &self,
        name: EffectName<U, K>,
        source: EffectSource<U, K>,
    ) -> Result<(), EffectError> {
        self.resources.effects().load(name, &source)
    }

    /// Whether an effect is loaded under `name`. App-global.
    ///
    /// # Panics
    ///
    /// When it was loaded with another parameter type or kind.
    #[inline]
    #[track_caller]
    pub fn has_effect<U: EffectParams, K: EffectKind>(&self, name: EffectName<U, K>) -> bool {
        self.resources.effects().contains(name)
    }

    /// Whether a face answers to `family`. Without one, shaping falls back to
    /// [`FontFamily::SANS`](crate::FontFamily::SANS) and warns once.
    #[inline]
    pub fn has_font(&self, family: FontFamily) -> bool {
        self.resources.text().has_font(family)
    }

    /// Every family the shaper's database knows, system fonts included. Cold.
    #[inline]
    pub fn font_families(&self) -> Vec<FontFamily> {
        self.resources.text().font_families()
    }

    /// The largest width or height [`Self::load_image`] accepts (the device's
    /// `max_texture_dimension_2d`); `None` for a CPU recorder. Larger images are rejected.
    #[inline]
    pub fn max_image_dimension(&self) -> Option<NonZeroU32> {
        self.resources.max_image_dimension()
    }

    /// A handle on the host's clipboard, shared by every window of that host. A clone, since a
    /// widget reads it inside a keyboard walk already holding `&mut Ui`.
    ///
    /// Backed by the OS clipboard plus a copy kept in this process of a write it refused.
    /// [`WinitHost`](crate::WinitHost) uses the OS clipboard;
    /// [`OffscreenHost`](crate::OffscreenHost) only when asked via
    /// [`OffscreenHostBuilder::system_clipboard`](crate::OffscreenHostBuilder::system_clipboard).
    /// Without the `system-clipboard` feature only the in-process buffer exists.
    #[inline]
    pub fn clipboard(&self) -> Clipboard {
        self.resources.clipboard().clone()
    }

    /// Record `view`: refresh its row in the window's `GpuViews` and append an image shape
    /// carrying the row's target and `epoch` to the active node.
    pub(crate) fn gpu_view(&mut self, view: RecordedView) {
        let frame = self.frame_runtime.render_frame_idx;
        let target = self.memory.gpu_views.record(view, frame);
        self.forest.add_gpu_view(target.id, target.epoch);
    }

    /// Format `args` into the record-pass text storage and return an arena-backed
    /// [`InternedStr`]. Usually reached through [`fmt!`](crate::fmt).
    ///
    /// Valid only for the pass that minted it, in this window; holding it into a later pass or
    /// another window panics.
    #[must_use]
    #[inline]
    pub fn fmt(&mut self, args: fmt::Arguments<'_>) -> InternedStr {
        self.forest.record_store.text.intern_fmt(args)
    }

    /// Normalize borrowed, owned or interned text into an [`InternedStr`].
    ///
    /// # Panics
    ///
    /// When `text` was interned by an earlier pass or another window.
    #[must_use]
    #[track_caller]
    pub fn intern<'a>(&mut self, text: impl Into<TextInput<'a>>) -> InternedStr {
        self.forest.record_store.text.intern(text.into())
    }

    /// The characters of `text`, a handle this pass interned. The borrow holds `self`; copy to a
    /// scratch `String` first if you also need `&mut Ui`.
    ///
    /// # Panics
    ///
    /// Panics when `text` was interned by an earlier pass or another window.
    #[must_use]
    #[track_caller]
    pub fn text(&self, text: InternedStr) -> &str {
        self.forest.record_store.text.text(text)
    }

    /// Open a side layer that paints above `Main`, escapes ancestor clip and hit-tests on top.
    /// Configure on the returned [`LayerScope`] and finish with [`LayerScope::show`].
    ///
    /// Called inside another layer's body, the new one paints and hit-tests above the one it
    /// opened from, whatever their ranks: a [`Layer::Popup`] opened in a [`Layer::Modal`] dialog
    /// sits over the dialog. Focus rules read the layer it asked for, so a dropdown in a dialog
    /// still traps Tab as a popup does.
    ///
    /// # Panics
    ///
    /// For [`Layer::Main`], which is no overlay: a scope there would record as ordinary content
    /// and drop its placement.
    #[inline]
    #[track_caller]
    pub fn layer(&mut self, layer: Layer) -> LayerScope<'_> {
        assert!(layer != Layer::Main, "{}", Layer::MAIN_IS_NO_OVERLAY);
        LayerScope::new(self, layer)
    }

    /// The overlay bodies recording now.
    pub(crate) const fn overlays(&mut self) -> &mut OverlayStack {
        &mut self.overlays
    }

    /// Close the innermost overlay recording now: the [`Popup`](crate::Popup),
    /// [`Modal`](crate::Modal) or menu whose body this call runs in, which reports
    /// [`OverlayClose::Requested`](crate::OverlayClose::Requested) this frame. A dialog's button
    /// and an activated [`MenuItem`](crate::MenuItem) close their overlay so, as egui's
    /// `Ui::close` closes the innermost closable container
    /// (<https://docs.rs/egui/latest/egui/struct.Ui.html#method.close>). A no-op outside every
    /// overlay, where a row shown in the main tree has nothing to close. Refused: a close handle
    /// passed into each body, a second route to the same close.
    #[inline]
    pub fn close_overlay(&mut self) {
        self.overlays.close_innermost();
    }

    /// Withdraw an [`input_scope`](crate::Configure::input_scope) this pass recorded.
    /// Holds through the end of the next frame; the current pass is unaffected, since
    /// scope paths resolve at pass start against a one-frame-old cascade.
    #[inline]
    pub fn withdraw_input_scope(&mut self, id: WidgetId) {
        self.input.withdraw_input_scope(id);
    }

    /// Take back a [`Self::withdraw_input_scope`] of `id` this frame, for an overlay that closed and
    /// opened again in it. Refused: every claim taking it back, as an app that settles a close after
    /// its record shows the overlay in the frame's second pass too, and the claim it left would
    /// swallow the next frame's input.
    pub(crate) fn reclaim_input_scope(&mut self, id: WidgetId) {
        self.input.reclaim_input_scope(id);
    }

    /// Resolve a widget's identity recipe against the open parent into its record
    /// id. [`Widget::resolve`] is the one caller.
    ///
    /// [`Widget::resolve`]: crate::widget::Widget::resolve
    #[inline]
    pub(crate) fn resolve_ident(&mut self, recipe: IdRecipe) -> ResolvedId {
        self.forest.widget_id(recipe)
    }

    /// Open `node` under `resolved`, painting `chrome` and, for keyboard-sourced
    /// focus, the theme's focus ring. Pairs with [`Self::close_node`]. Widget code
    /// calls `Widget::record`, never this.
    #[inline]
    #[track_caller]
    pub(crate) fn open_node(&mut self, resolved: ResolvedId, node: &Node, chrome: Option<&Chrome>) {
        let ring = if self.input.focus() == Some(resolved.id()) && self.input.focus_visible() {
            self.theme().focus_ring.lowered()
        } else {
            LoweredRing::NONE
        };
        self.forest
            .open_node(resolved, node, NodeChrome { chrome, ring });
    }

    #[inline]
    pub(crate) fn close_node(&mut self) {
        self.forest.close_node();
    }

    /// Intern a grid's track definition into the current layer. Called by [`Widget::grid_tracks`].
    ///
    /// [`Widget::grid_tracks`]: crate::widget::Widget::grid_tracks
    #[inline]
    pub(crate) fn push_grid_def(&mut self, rows: &[Track], cols: &[Track]) -> GridDefId {
        self.forest.push_grid_def(rows, cols)
    }

    /// Intern a bar overlay's definition into the current layer. Called by
    /// [`Widget::scrollbar_def`].
    ///
    /// [`Widget::scrollbar_def`]: crate::widget::Widget::scrollbar_def
    #[inline]
    pub(crate) fn push_scrollbars_def(&mut self, def: ScrollbarsDef) -> ScrollbarsDefId {
        self.forest.push_scrollbars_def(def)
    }

    /// The content extent the scroll viewport `id` measured last frame, before zoom.
    /// `Size::ZERO` for a non-viewport or a widget not yet laid out.
    #[inline]
    pub(crate) fn scroll_content(&self, id: WidgetId) -> Size {
        self.input.arranged.scroll_content(id)
    }

    /// The [`Response`] of the widget `id`, probed now. `rect` and `disabled` are last frame's;
    /// interaction fields are computed against this frame's input, so read it during record. The
    /// widget's own `NodeFlags::is_disabled` is folded in by `Widget::response`.
    pub fn response_for(&self, id: WidgetId) -> Response {
        let mut response = self.input.response(id, self.newest_pos());
        // The cascade lags a frame; fold in this frame's ancestor-disabled so a newly disabled
        // subtree paints disabled at once.
        response.merge_disabled(self.forest.inherited().disabled);
        response
    }

    /// The size the last layout gave the widget `id`, for content drawn from it, as a background or
    /// a layout that turns narrow; `None` before the first and once the widget is gone. Where this
    /// frame's layout answers otherwise, the frame records again with the new size, so what is drawn
    /// fits in the same frame. A size read from [`Response::layout_rect`] is the last frame's and asks for nothing.
    ///
    /// Content that gives the widget another size each time has a relayout loop, which ends as
    /// [`LoopPolicy`](crate::LoopPolicy) says: keep the widget's size apart from what is drawn for
    /// it.
    ///
    /// ```
    /// # use palantir::{Configure, Panel, Sizing, Text, Ui, WidgetId};
    /// # fn record(ui: &mut Ui) {
    /// let pane = WidgetId::from_hash("pane");
    /// let narrow = ui.tracked_size(pane).is_some_and(|size| size.w < 300.0);
    /// Panel::vstack().id(pane).size(Sizing::FILL).show(ui, |ui| {
    ///     Text::new(if narrow { "Go" } else { "Go to the next page" }).show(ui);
    /// });
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// Panics outside a record pass, which has no frame to record again.
    #[track_caller]
    pub fn tracked_size(&mut self, id: WidgetId) -> Option<Size> {
        assert!(
            self.forest.is_recording(),
            "Ui::tracked_size outside a record pass: no frame records again for it"
        );
        let size = self.input.arranged.size(id);
        self.layout_reads.size(id, size);
        size
    }

    /// [`Self::response_for`] of an overlay's barrier, whose interaction a disabled overlay keeps:
    /// disabling takes what the body does, not the way out of it.
    pub(crate) fn barrier_response(&self, id: WidgetId) -> Response {
        self.input.response(id, self.newest_pos())
    }

    /// Where this pass resolved its newest id, which a read of a widget most often follows.
    const fn newest_pos(&self) -> usize {
        self.forest.ids.resolved_count().wrapping_sub(1)
    }

    /// What the next node recorded inherits: whether the scope around it is disabled or invisible.
    pub(crate) fn recording_inherited(&self) -> Inherited {
        self.forest.inherited()
    }

    /// The cross-frame state row for `id`, or `None` if `(id, S)` was never stored.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body, which holds it as `&mut S`.
    #[track_caller]
    pub fn state<S: 'static>(&self, id: WidgetId) -> Option<&S> {
        self.memory.state.try_get::<S>(id)
    }

    /// Lend the cross-frame state row for `id` to `body` alongside the `Ui`, `S::default()` on
    /// first use.
    ///
    /// ```
    /// # use palantir::{Button, Configure, Text, Ui, WidgetId};
    /// # #[derive(Default)]
    /// # struct Page { clicks: u32, note: String }
    /// # fn demo(ui: &mut Ui, page_id: WidgetId) {
    /// ui.with_state::<Page, _>(page_id, |ui, page| {
    ///     if Button::new().label("click").show(ui).clicked() {
    ///         page.clicks += 1;
    ///     }
    ///     Text::new(&page.note).show(ui);
    /// });
    /// # }
    /// ```
    ///
    /// A row is dropped after a frame that recorded `id` is followed by one that does not; a row
    /// under an id no node records lives as long as the `Ui`.
    ///
    /// # Panics
    ///
    /// While the row is lent already: inside `body`, the same `(id, S)` is `body`'s `&mut S`, and a
    /// second lend or a [`Self::state`] read of it panics, as `RefCell::borrow_mut` does.
    #[track_caller]
    pub fn with_state<S: Default + 'static, R>(
        &mut self,
        id: WidgetId,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        self.with_state_or_insert_with(id, |_| S::default(), body)
    }

    /// [`Self::with_state`] for a row a new `id` builds with `init`, which takes the `Ui`, so the
    /// row holds the value rather than an `Option` of it; named as std's `Entry::or_insert_with`.
    /// `init` runs only for a new row.
    ///
    /// # Panics
    ///
    /// As [`Self::with_state`].
    #[track_caller]
    pub fn with_state_or_insert_with<S: 'static, R>(
        &mut self,
        id: WidgetId,
        init: impl FnOnce(&mut Self) -> S,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        let mut value = match self.memory.state.lend::<S>(id) {
            Some(value) => value,
            None => init(self),
        };
        let out = body(self, &mut value);
        // Re-probed: `body` may have inserted rows of the same `S`, reallocating the store.
        self.memory.state.put(id, value);
        out
    }

    /// Store `value` as `id`'s row of `S`, in place of any it had: for a row that holds a value
    /// only while something is under way, so the map, not an `Option` in the row, says when there
    /// is none.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body.
    #[track_caller]
    pub fn set_state<S: 'static>(&mut self, id: WidgetId, value: S) {
        self.memory.state.set(id, value);
    }

    /// Drop `id`'s row of `S`, returning its value; `None` when it has none.
    ///
    /// # Panics
    ///
    /// While the row is lent to a [`Self::with_state`] body.
    #[track_caller]
    pub fn remove_state<S: 'static>(&mut self, id: WidgetId) -> Option<S> {
        self.memory.state.remove::<S>(id)
    }

    /// The one `S` this `Ui` holds, or `None`: the state row of `S` under an id of its type, which
    /// no node records, so it is never swept. Sugar over [`Self::state`], as egui's `IdTypeMap`
    /// keeps a global under `Id::NULL`.
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Self::with_singleton`] body.
    #[track_caller]
    pub fn singleton<S: 'static>(&self) -> Option<&S> {
        self.state::<S>(singleton_id::<S>())
    }

    /// Lend the one `S` to `body` beside the `Ui`, `S::default()` on first use; sugar over
    /// [`Self::with_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent already, as [`Self::with_state`] panics.
    #[track_caller]
    pub fn with_singleton<S: Default + 'static, R>(
        &mut self,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        self.with_state::<S, R>(singleton_id::<S>(), body)
    }

    /// Store `value` as the one `S`, in place of any; sugar over [`Self::set_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Self::with_singleton`] body.
    #[track_caller]
    pub fn set_singleton<S: 'static>(&mut self, value: S) {
        self.set_state(singleton_id::<S>(), value);
    }

    /// Drop the one `S`, returning it; sugar over [`Self::remove_state`].
    ///
    /// # Panics
    ///
    /// While `S` is lent to a [`Self::with_singleton`] body.
    #[track_caller]
    pub fn remove_singleton<S: 'static>(&mut self) -> Option<S> {
        self.remove_state::<S>(singleton_id::<S>())
    }

    /// Advance the animation row `request` names toward its target and return the current value,
    /// and whether the motion is at rest there. [`AnimationSpec::SNAP`] lands on the target now,
    /// settled, and requests no repaint, as every spec of a decorative request does with motion
    /// reduced and under reduced power where motion follows the system
    /// ([`AnimationRequest::with_motion`](crate::AnimationRequest::with_motion)), and every spec on
    /// the first frame after the window was hidden.
    ///
    /// # Panics
    ///
    /// When a target to animate toward is not finite, which would never settle; one landed on at
    /// once is not checked.
    // Keep the snap's return in the widget's block so a static theme does not pay an outlined
    // call plus a large `Animated<V>` return-slot handoff.
    #[inline(always)]
    #[track_caller]
    pub fn animate<V: Animatable>(
        &mut self,
        request: AnimationRequest<V>,
        spec: AnimationSpec,
    ) -> Animated<V> {
        let mut request = request;
        let settled = self.animate_in_place(&mut request, spec);
        Animated {
            value: request.target,
            settled,
        }
    }

    /// [`Self::animate`] into `request.target`, returning whether the motion is at rest; a look
    /// worn each frame moves through no copies (`docs/PERF.md`, "A look animates in place").
    #[track_caller]
    pub(crate) fn animate_in_place<V: Animatable>(
        &mut self,
        request: &mut AnimationRequest<V>,
        spec: AnimationSpec,
    ) -> bool {
        let spec = if self.motion_snaps(request.motion) {
            AnimationSpec::SNAP
        } else {
            spec
        };
        let clock = AnimationClock {
            dt: self.frame_runtime.dt,
            stamp: self.pass_stamp(),
        };
        let settled = self.memory.animation.animate(request, spec, clock);
        if !settled {
            self.frame_runtime.request_repaint();
        }
        settled
    }

    /// Currently focused widget id, or `None`.
    #[inline]
    pub const fn focus(&self) -> Option<WidgetId> {
        self.input.focus()
    }

    /// True when focus sits on `ancestor` or in its subtree, per the most recent cascade (one
    /// frame of lag). Layers are separate trees, so popup focus is not within its anchor.
    #[inline]
    pub fn is_focus_within(&self, ancestor: WidgetId) -> bool {
        self.input.is_focus_within(ancestor)
    }

    /// Whether an overlay that closes gives focus back into `ancestor`'s subtree, if nothing holds it
    /// by then.
    #[inline]
    pub(crate) fn focus_returns_into(&self, ancestor: WidgetId) -> bool {
        self.input.focus_returns_into(ancestor)
    }

    /// Whether the keys of this pass are the widget `id`'s to read: focus is within it, and was as
    /// the pass opened. What gates each read of a focused widget's keys.
    #[inline]
    pub(crate) fn holds_keys(&self, id: WidgetId) -> bool {
        self.input.holds_keys(id)
    }

    /// True when the pointer's hover target is `ancestor` or in its subtree. Occlusion-aware,
    /// empty while another widget holds a press of any button, as
    /// [`Response::hovered`](crate::Response::hovered) reads. A change of it asks for a frame,
    /// also one that a layout made by moving what lies under a still pointer.
    #[inline]
    pub fn is_hover_within(&self, ancestor: WidgetId) -> bool {
        self.input.is_hover_within(ancestor)
    }

    /// The topmost widget that senses the pointer where it is, a held press or not: what a carried
    /// item drops on. In a drag a [hover](Self::is_hover_within) stays with the widget that holds
    /// the press, so this alone says what lies under the pointer; a target found by its rect ignores
    /// what lies on top. A disabled widget is one too, as it covers what is behind it; one that senses
    /// nothing is passed through, so a carried item's own ghost senses nothing. A change of it asks for a frame, as a change of the hover does.
    #[inline]
    pub const fn drop_target(&self) -> Option<WidgetId> {
        self.input.drop_target()
    }

    /// True when the [drop target](Self::drop_target) is `ancestor` or in its subtree: a carried
    /// item let go now drops on it or on something inside it.
    #[inline]
    pub fn is_drop_within(&self, ancestor: WidgetId) -> bool {
        self.input.is_drop_within(ancestor)
    }

    /// Active `Display` (physical surface size and both scale factors).
    #[inline]
    pub const fn display(&self) -> Display {
        self.frame_runtime.stamp().display
    }

    /// The scale the arranged layout and what [`Self::response_for`] reads are in: the display's
    /// once a pass has laid out at it.
    #[inline]
    pub(crate) fn arranged_scale(&self) -> Option<f32> {
        self.input.arranged_scale()
    }

    /// The application's own scale, multiplied onto the platform's; `UserScale::ONE` until set.
    #[inline]
    pub fn user_scale(&self) -> UserScale {
        self.resources.settings().user_scale()
    }

    /// Scale the whole UI by `scale` on top of the platform factor. App-global; takes effect next
    /// frame, so this frame's [`Self::display`] reports the old value.
    ///
    /// ```
    /// # use palantir::{Ui, UserScale};
    /// # fn demo(ui: &mut Ui) {
    /// // Whatever the app binds its own zoom-in chord to.
    /// let scale = ui.user_scale();
    /// ui.set_user_scale(scale.stepped_up());
    /// # }
    /// ```
    ///
    /// Restore a persisted value from the
    /// [`WinitHostBuilder::build`](crate::WinitHostBuilder::build) factory. Each distinct scale
    /// re-rasterizes every glyph; see [`UserScale`].
    #[inline]
    pub fn set_user_scale(&mut self, scale: UserScale) {
        if self.resources.settings().set_user_scale(scale) {
            self.frame_runtime.request_repaint();
        }
    }

    /// This frame's monotonic index over frames authoring code ran on. Retained state stamps it to
    /// notice a gap; paint-only frames advance nothing. See [`Self::render_frame_idx`].
    #[inline]
    pub const fn record_frame_idx(&self) -> u64 {
        self.frame_runtime.record_frame_idx
    }

    /// The last frame's interactive widgets, in paint order, into `out`. Read them between frames.
    ///
    /// # Panics
    ///
    /// Panics inside a record pass, which has cleared the last frame's widgets.
    #[track_caller]
    pub fn inspect(&self, out: &mut Vec<InspectedWidget>) {
        assert!(
            !self.forest.is_recording(),
            "Ui::inspect inside a record pass: the last frame's widgets are gone, read them \
             between frames",
        );
        InspectedWidget::collect(&self.forest, &self.input.arranged.cascade, out);
    }

    /// How soon a second press on the same target makes a double click: what the winit host sets
    /// for the platform, else 500 ms. A driver that sends separate clicks spaces them past it.
    #[inline]
    pub fn double_click_interval(&self) -> Duration {
        self.resources.settings().double_click_interval()
    }

    /// This frame's monotonic index over every frame the window ran, on the screen or not: one with
    /// nothing to present counts, and one that ran no app, so use [`Self::record_frame_idx`] to
    /// detect a skipped reader.
    #[inline]
    pub const fn render_frame_idx(&self) -> u64 {
        self.frame_runtime.render_frame_idx
    }

    /// The record pass that runs, or that ran last.
    #[inline]
    pub(crate) const fn pass_stamp(&self) -> PassStamp {
        self.frame_runtime.pass_stamp()
    }

    /// Shape `run` and return its geometry (caret positions, click-to-offset, selection rects).
    ///
    /// # Panics
    ///
    /// Unless the run's font size and line height are each a
    /// [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "an overlapping second probe is a compile error, not a runtime panic: the probe \
                  holds the shaper's exclusive lease"
    )]
    pub fn probe_text<'a>(&'a mut self, run: TextRun<'a>) -> TextProbe<'a> {
        run.font.validate();
        self.resources.text().layout(&run)
    }

    /// Every edge the pointer produced this frame, widget by widget: the collation counterpart to
    /// [`Self::response_for`]'s polling. Edges, not levels (see
    /// [`PointerEdge`](crate::PointerEdge)). Read during record.
    ///
    /// A disabled widget, itself or by an ancestor as the last cascade holds it, has no edges.
    #[inline]
    pub fn pointer_actions(&self) -> impl Iterator<Item = PointerAction> + '_ {
        self.input.pointer_actions()
    }

    /// Move keyboard focus to `id` now, bypassing [`FocusPolicy`]. Key-class routing moves next
    /// record pass, so a widget that blurs on Escape does not also hand it to the overlay around
    /// it. A widget that cannot take focus (not focusable, disabled or hidden) loses it as the
    /// frame ends. The focus ring keeps its state: shown after a key moved the focus, hidden after a
    /// press.
    #[inline]
    pub const fn set_focus(&mut self, id: WidgetId) {
        self.input.set_focus(id);
    }

    /// Leave nothing focused; same routing lag as [`Self::set_focus`].
    #[inline]
    pub const fn clear_focus(&mut self) {
        self.input.clear_focus();
    }

    /// Ask for IME text for the widget `id` this frame, with `caret` the rect beside which the
    /// platform places its candidate list, in logical px from the origin of the widget's
    /// [layout rect](Response::layout_rect). The frame's own layout places it, so the list follows a
    /// widget that moves in the same frame. A level asked for every frame it is wanted; a frame with
    /// no call, or that does not record `id`, turns IME off.
    ///
    /// # Panics
    ///
    /// Panics unless every component of `caret` is an [offset](crate::widget::domain::is_offset).
    #[inline]
    #[track_caller]
    pub const fn request_ime_area(&mut self, id: WidgetId, caret: Rect) {
        caret.validate();
        self.host.window_requests.ime = Some(ImeRequest { owner: id, caret });
    }

    /// The caret asked for so far this record pass, on the surface as the newest layout places it;
    /// `None` for off, and until a layout holds the widget. Frame-scoped, like [`Self::cursor`]: a
    /// host that embeds the UI enables its input method while it is `Some` after a frame; the winit
    /// host does it itself.
    #[inline]
    pub fn ime_area(&self) -> Option<Rect> {
        self.placed_ime_area().map(|area| area.rect)
    }

    /// [`Self::ime_area`], with the widget that asked.
    pub(crate) fn placed_ime_area(&self) -> Option<ImeArea> {
        let ImeRequest { owner, caret } = self.host.window_requests.ime?;
        let rect = self.input.arranged.on_surface(owner, caret)?;
        Some(ImeArea { owner, rect })
    }

    /// The input method's uncommitted text, for the focused widget to draw at its caret: what its
    /// commit types, so without control characters.
    #[inline]
    pub fn ime_preedit(&self) -> Option<ImePreedit<'_>> {
        self.input.ime_preedit()
    }

    /// Whether focus came from the keyboard (focus ring showing) rather than a press, like CSS
    /// `:focus-visible`.
    #[inline]
    pub const fn is_focus_visible(&self) -> bool {
        self.input.focus_visible()
    }

    /// Move focus to the first Tab stop under `ancestor`, as a popup opened from the keyboard
    /// does. Takes effect at the end of this frame; focus returns to the previous holder when
    /// `ancestor` leaves the tree.
    #[inline]
    pub const fn focus_first_within(&mut self, ancestor: WidgetId) {
        self.set_focus_within(ancestor, TabEnd::First);
    }

    /// Move focus at the end of this frame to the Tab stop at `end` under `ancestor`: the first, as
    /// [`Self::focus_first_within`] does, or the last, as a list End opens lands on its last row.
    pub const fn set_focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.input.set_focus_within(ancestor, end);
    }

    /// [`Self::set_focus_within`] for a key a widget read as a move of focus: the ring shows.
    pub(crate) const fn enter_focus_by_key(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.input.enter_focus_by_key(ancestor, end);
    }

    /// [`Self::set_focus`] for a key a widget read as a move of focus: the ring shows.
    pub(crate) const fn move_focus_by_key(&mut self, id: WidgetId) {
        self.input.move_focus_by_key(id);
    }

    /// Pointer position in logical pixels (surface space), or `None` off-surface. `&mut` because
    /// reading auto-asserts a [`PointerWake::MOVE`] watch so pointer-derived paint keeps
    /// repainting. For hover styling prefer [`Self::is_hover_within`].
    #[inline]
    pub const fn pointer_pos(&mut self) -> Option<Vec2> {
        self.input.pointer_pos()
    }

    /// Currently held modifier keys. Auto-watches [`KeyboardWake::MODIFIER`]; when gated on
    /// something that already woke the frame, use [`Self::peek_modifiers`].
    #[inline]
    pub const fn modifiers(&mut self) -> Modifiers {
        self.input.modifiers()
    }

    /// [`Self::pointer_pos`] without the [`PointerWake::MOVE`] watch. Right only when another
    /// event guarantees the frame; stale for continuously derived paint.
    #[inline]
    pub const fn peek_pointer_pos(&self) -> Option<Vec2> {
        self.input.peek_pointer_pos()
    }

    /// [`Self::modifiers`] without the [`KeyboardWake::MODIFIER`] watch. Use the watched read when
    /// a bare modifier press must repaint on its own.
    #[inline]
    pub const fn peek_modifiers(&self) -> Modifiers {
        self.input.peek_modifiers()
    }

    /// What a press on a non-focusable widget does to focus. See [`FocusPolicy`].
    #[inline]
    pub const fn focus_policy(&self) -> FocusPolicy {
        self.input.focus_policy()
    }

    /// Set the press-on-non-focusable behavior. See [`FocusPolicy`].
    #[inline]
    pub const fn set_focus_policy(&mut self, p: FocusPolicy) {
        self.input.set_focus_policy(p);
    }

    /// Which input signal gates a full record pass. See [`InputPolicy`].
    #[inline]
    pub const fn input_policy(&self) -> InputPolicy {
        self.input.input_policy()
    }

    /// Set the record gate's input signal. [`InputPolicy::OnDelta`] skips inert
    /// pointer moves; [`InputPolicy::Always`] sees every event.
    #[inline]
    pub const fn set_input_policy(&mut self, p: InputPolicy) {
        self.input.set_input_policy(p);
    }
}

/// The state-map id the one `S` of a `Ui` lives under: of its type, so no widget id meets it.
fn singleton_id<S: 'static>() -> WidgetId {
    WidgetId::from_hash(("palantir.singleton", std::any::TypeId::of::<S>()))
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::layout::Layout;
    use crate::scene::forest::Forest;
    use crate::text::shaper::TextShaper;
    use crate::theme::Theme;
    use crate::ui::Ui;

    impl Ui {
        pub(crate) const fn forest(&self) -> &Forest {
            &self.forest
        }

        pub(crate) fn font_epoch(&self) -> u32 {
            self.resources.text().font_epoch()
        }

        pub(crate) const fn layout(&self) -> &Layout {
            &self.input.arranged.layout
        }

        /// The shaper the recorder measures and paints text with, for cache and measure probes.
        pub(crate) fn shaper(&self) -> &TextShaper {
            self.resources.text()
        }

        /// Close the input frame as the end of a frame does and return whether input owes another;
        /// for a caller streaming input with no frame recorded between.
        pub(crate) fn end_input_frame(&mut self) -> bool {
            let hover_moved = self.input.settle();
            self.input.admit_held(self.double_click_interval()) || hover_moved
        }

        /// How many explicit-id collisions this frame outlined in magenta, for a scene's own test.
        pub const fn explicit_id_collision_count(&self) -> usize {
            self.forest.collisions.len()
        }

        /// The shown theme, for in-place edits. Gated: apps build a [`Theme`] and call
        /// [`set_scheme_theme`](Ui::set_scheme_theme). Copy-on-write, so a handle from [`Ui::theme`]
        /// keeps its values.
        pub fn theme_mut(&mut self) -> &mut Theme {
            self.window_theme.edit()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::animation::AnimationMap;
    use crate::input::Input;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::input::pointer::PointerEvent;
    use crate::scene::endpoint::Endpoint;
    use crate::scene::plane::Plane;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::shape::record_store::RecordStore;
    use crate::ui::Ui;
    use crate::ui::frame_runtime::FrameRuntime;
    use crate::window::window_frame_state::WindowFrameState;
    use crate::window::window_requests::WindowRequests;

    impl Ui {
        pub(crate) const fn record_store(&self) -> &RecordStore {
            &self.forest.record_store
        }

        pub(crate) const fn input_mut(&mut self) -> &mut Input {
            &mut self.input
        }

        pub(crate) const fn frame_runtime(&self) -> &FrameRuntime {
            &self.frame_runtime
        }

        pub(crate) fn tree(&self, plane: impl Into<Plane>) -> &Tree {
            &self.forest.trees[plane.into()]
        }

        /// One plane's arranged columns; a `Layer` names its base plane. For the whole table use
        /// [`Self::layout`].
        pub(crate) fn plane_layout(&self, plane: impl Into<Plane>) -> &PlaneLayout {
            &self.input.arranged.layout[plane.into()]
        }

        pub(crate) fn arranged_rect(&self, plane: impl Into<Plane>, node: NodeId) -> Rect {
            self.input.arranged.layout.arranged_rect(Endpoint {
                plane: plane.into(),
                node,
            })
        }

        pub(crate) fn animation_mut(&mut self) -> &mut AnimationMap {
            &mut self.memory.animation
        }

        pub(crate) fn window_requests(&self) -> &WindowRequests {
            &self.host.window_requests
        }

        pub(crate) fn window_frame_mut(&mut self) -> &mut WindowFrameState {
            &mut self.host.window_frame
        }

        pub(crate) fn captured_pointer_events(&self) -> &[PointerEvent] {
            self.input.pointer_events_at(self.forest.cur_plane())
        }
    }
}

#[cfg(test)]
mod tests;
