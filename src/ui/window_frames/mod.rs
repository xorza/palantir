//! [`WindowFrames`]: what owns one window's frames, the [`Ui`] an app records through and the
//! engines only a frame runs, and what the window keeps to reach its target. A host holds it; a
//! widget, which holds a `&mut Recorder`, cannot reach it. It sits under `ui` to read the private fields
//! of `Ui`, which a place beside the hosts would open to the crate.
//!
//! [`WindowFrames::frame`] classifies the frame ([`FramePlan`]), then either paints from the
//! retained tree (`PaintOnly`) or runs one to three [`WindowFrames::record_pass`]es and
//! `finalize_frame`; damage runs last, in `close_frame`. State the user closure re-asserts resets
//! per pass in [`WindowFrames::pre_record`]; the rest is swept once per frame in `finalize_frame`.

pub(crate) mod frame_spec;
pub(crate) mod presenter;
pub(crate) mod screenshot_lane;
pub(crate) mod window_spec;

use crate::cascade::cascade_key::CascadeKey;
use crate::cascade::cascade_source::CascadeSource;
use crate::cascade::engine::CascadeEngine;
use crate::common::tracy;
use crate::damage::DamageBase;
use crate::damage::engine::{DamageEngine, DamageInput};
use crate::damage::frame_baseline::FrameBaseline;
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
#[cfg(feature = "winit")]
use crate::display::user_scale::UserScale;
use crate::gpu::wgpu_backend::render_stream::RenderStream;
use crate::layout::engine::LayoutEngine;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::renderer::backdrop_captures::BackdropCaptures;
use crate::renderer::render_plan::RenderPlan;
use crate::scene::id_recipe::IdRecipe;
use crate::scene::node::Node;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::frame::Frame;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::{FrameActivity, FramePaint, FrameProcessing, RecordedFrame};
use crate::ui::frame_runtime::{FrameClassifyInput, FramePlan, RecordBaseline};
use crate::ui::frame_stats_readout;
use crate::ui::record_pass::RecordPass;
use crate::ui::resources::UiResources;
use crate::ui::window_frames::frame_spec::TargetKey;
use crate::ui::window_frames::presenter::overlay_marks::OverlayMarks;
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use crate::ui::window_frames::window_spec::WindowSpec;
use crate::ui::window_settings::WindowSettings;
#[cfg(feature = "winit")]
use crate::window::vsync::Vsync;
use crate::window::waker::Waker;
use crate::window::window_commands::WindowCommands;
use crate::window::window_frame_state::WindowEdges;
#[cfg(feature = "winit")]
use crate::window::window_place::WindowPlace;
use crate::window::window_token::WindowToken;
use std::mem;
use std::time::Duration;

/// One window's frames: its [`Ui`], the engines that run over it with the retained caches each
/// needs to run incrementally, and what the window keeps to reach its target. The engines sit
/// beside the `Ui`, so a pass can hold `&ui.forest` while it writes `&mut layout`, and a widget
/// cannot reach them. This is the shape of Masonry's `RenderRoot`. Its methods here run a frame
/// through damage; those in [`presenter`] take it to a target. Refused: a frame type under a driver
/// type, always built together, which a dozen forwarding methods joined.
/// [`FrameRuntime`](crate::ui::frame_runtime::FrameRuntime) stays on `Ui`, as a record reads its
/// clock and writes its requests and wakes.
///
/// Registers its token in the window directory for as long as it lives, so no close path can leave
/// `Window::is_window_open` true.
#[derive(Debug)]
pub(crate) struct WindowFrames<A> {
    ui: Ui<A>,
    /// Measure/arrange, plus the measure cache and the `TextSystem` whose clock ages the glyph atlas.
    layout: LayoutEngine,
    cascade: CascadeEngine,
    /// Retains the previous frame's paint snapshot, making the damage diff incremental.
    damage: DamageEngine,
    token: WindowToken,
    /// What the window's frames keep on the device.
    stream: RenderStream,
    /// What the next frame's damage diffs against: the last frame, once it completed its
    /// presentation. Discarded while a paint/copy is pending or after target invalidation.
    damage_base: DamageBase,
    /// What the last frame recorded and where it stood, as the cascade reads it.
    recorded: Option<CascadeKey>,
    /// The debug marks a frame that keeps the window's pixels would keep too.
    target_marks: OverlayMarks,
    strategy: PresentStrategy,
    /// The target the last [`Self::note_target`] saw.
    target: Option<TargetKey>,
    /// The captures this window's backdrops hold, which decide what a frame captures again.
    backdrop_captures: BackdropCaptures,
    /// What the next frame paints in place of its own damage, for a bench that measures a decision.
    #[cfg(feature = "internals")]
    forced: presenter::internals::ForcedFrame,
}

impl<A> Drop for WindowFrames<A> {
    fn drop(&mut self) {
        self.ui
            .recorder
            .window
            .resources
            .windows()
            .remove(self.token);
    }
}

impl<A> WindowFrames<A> {
    /// The frames of the window `spec` says, over the shared `resources`, on a detached stream until
    /// the host [attaches](Self::attach) its device's. Keep one for the window's life: a new one
    /// discards the measure cache, cascade and damage baseline, forcing a full repaint.
    pub(crate) fn new(spec: WindowSpec, resources: &UiResources) -> Self {
        let WindowSpec {
            token,
            owner,
            strategy,
            opens_at,
        } = spec;
        resources.windows().add(token);
        let mut frames = Self {
            ui: Ui::new(token, resources.clone()),
            layout: LayoutEngine::new(resources.text().clone()),
            cascade: CascadeEngine::default(),
            damage: DamageEngine::default(),
            token,
            stream: RenderStream::detached(owner),
            damage_base: DamageBase::Discarded,
            recorded: None,
            target_marks: OverlayMarks::default(),
            strategy,
            target: None,
            backdrop_captures: BackdropCaptures::default(),
            #[cfg(feature = "internals")]
            forced: presenter::internals::ForcedFrame::default(),
        };
        if let Some(opens_at) = opens_at {
            let stamp = frames.stamp(&opens_at);
            frames.set_display(stamp.display);
        }
        frames
    }

    pub(crate) const fn ui(&self) -> &Ui<A> {
        &self.ui
    }

    pub(crate) const fn ui_mut(&mut self) -> &mut Ui<A> {
        &mut self.ui
    }

    /// No frame has been stamped yet.
    pub(crate) const fn is_first_frame(&self) -> bool {
        self.ui.recorder.window.frame_runtime.is_first_frame()
    }

    pub(crate) const fn token(&self) -> WindowToken {
        self.token
    }

    /// Have the next frame record what another window's frame, or a change made outside every
    /// frame, did to the app. It outlives a skipped frame.
    #[cfg(any(test, feature = "winit"))]
    pub(crate) fn request_follow(&mut self, cause: FrameCause) {
        self.ui.recorder.window.frame_runtime.request_follow(cause);
    }

    /// Have the next frame run the app, for a reason from outside its records.
    pub(crate) const fn request_frame(&mut self) {
        self.ui.recorder.window.frame_runtime.request_repaint();
    }

    /// Feed an event that arrived at `now`. The winit host stamps it on an input clock of its
    /// own, which runs on while a hidden window's frame clock skips the span, so two presses
    /// either side never read as a double click; the offscreen host stamps it from the source its
    /// frames read. The [`InputDelta`] says whether to redraw.
    #[inline]
    pub(crate) fn on_input(&mut self, event: InputEvent<'_>, now: Duration) -> InputDelta {
        let double_click = self.ui.double_click_interval();
        self.ui
            .recorder
            .window
            .input
            .on_input(event, double_click, now)
    }

    pub(crate) fn set_waker(&mut self, waker: Waker) {
        self.ui.recorder.window.host.waker = waker;
    }

    /// Publish the edges of the frame to come, and where the window sits. Asserts the previous
    /// close veto did not survive; [`Self::drain_window_output`] clears it.
    #[cfg(feature = "winit")]
    pub(crate) fn set_window_facts(&mut self, edges: WindowEdges, place: WindowPlace) {
        debug_assert!(
            !self.ui.recorder.window.host.window_requests.close_vetoed,
            "a veto outlived the frame that raised it",
        );
        self.ui.recorder.window.host.window_frame.edges = edges;
        self.ui.recorder.window.host.window_frame.place = place;
    }

    /// Set the close request alone, for a host with no desktop to publish the rest.
    pub(crate) const fn request_close(&mut self) {
        self.ui
            .recorder
            .window
            .host
            .window_frame
            .edges
            .close_requested = true;
    }

    /// Edit the settings the window holds, for a host whose app says none of its own, and ask for a
    /// frame where what it shows moved.
    pub(crate) fn edit_settings(&mut self, edit: impl FnOnce(&mut WindowSettings)) {
        let mut settings = self.ui.held_settings();
        edit(&mut settings);
        if self.ui.recorder.window.apply_settings(settings) {
            self.request_frame();
        }
    }

    /// The scale the last record said of its window.
    #[cfg(feature = "winit")]
    pub(crate) const fn user_scale(&self) -> UserScale {
        self.ui.recorder.window.settings.user_scale
    }

    /// The pacing the last record said of its window.
    #[cfg(feature = "winit")]
    pub(crate) const fn vsync(&self) -> Vsync {
        self.ui.recorder.window.settings.vsync
    }

    /// Drain this frame's window scratch into `commands` and return whether the window outlives a
    /// close request; see
    /// [`WindowRequests::drain`](crate::window::window_requests::WindowRequests::drain).
    pub(crate) fn drain_window_output(&mut self, commands: &mut WindowCommands) -> bool {
        let close_requested = self
            .ui
            .recorder
            .window
            .host
            .window_frame
            .edges
            .close_requested;
        let kept_open = self.ui.recorder.window.host.window_requests.drain(
            self.token,
            close_requested,
            commands,
        );
        self.ui.recorder.window.host.window_frame.edges = WindowEdges::default();
        kept_open
    }

    /// The scale the current cascade was laid out at; a host divides event positions by it. `None`
    /// before the first frame.
    #[cfg(any(test, feature = "winit"))]
    pub(crate) fn arranged_scale(&self) -> Option<f32> {
        self.ui.recorder.window.input.arranged_scale()
    }

    /// Set the last frame's stamp. `Some` makes the next frame warm (skips warmup); `None` is a
    /// cold start.
    pub(crate) const fn set_prev_stamp(&mut self, stamp: FrameStamp) {
        self.ui.recorder.window.frame_runtime.set_prev_stamp(stamp);
    }

    /// Replace the display the next frame lays out at, as a harness shows it before the frame.
    pub(crate) const fn set_display(&mut self, display: Display) {
        self.ui.recorder.window.frame_runtime.set_display(display);
    }

    /// Drives one application frame: runs [`App::record`], and replays it for cold-start warmup,
    /// action input, or `request_relayout`. Paint-only frames skip it.
    fn frame<T: App<Action = A>>(&mut self, stamp: FrameStamp, app: &mut T) -> RecordedFrame {
        tracy::zone!("WindowFrames::frame");

        let first_frame = self.is_first_frame();
        let plan = self.open_frame(stamp);
        let processing = match plan {
            FramePlan::PaintOnly => {
                tracy::zone!("WindowFrames::frame.paint_only");
                // Record payloads are not cleared: the live `tree.shapes` still index into them.
                // PaintOnly skips `post_record`'s input cleanup, so under `OnDelta` an unrouted
                // event can land here with the sticky arrival flag set.
                self.ui.recorder.window.input.clear_edges();
                FrameProcessing::PaintOnly
            }
            FramePlan::FullRecord { .. } => self.record_frame(app),
        };
        self.ui
            .recorder
            .window
            .frame_runtime
            .note_processing(processing);
        let frame = self.close_frame(plan, processing, app.is_busy());
        // With no prev snapshot every painting widget is new, so the first frame can only be
        // `Full`, and a retained-tree paint cannot be the first frame.
        debug_assert!(
            !first_frame || frame.report().paint == FramePaint::Full,
            "first frame must repaint in full; got {:?}",
            frame.report().paint,
        );
        debug_assert!(
            !first_frame || frame.processing != FrameProcessing::PaintOnly,
            "first frame has no retained tree to paint from; got {:?}",
            frame.processing,
        );
        frame
    }

    /// The frame's entry: move the clock and the theme on, tick the text clock, and classify the
    /// frame against what the retained tree was recorded under.
    fn open_frame(&mut self, stamp: FrameStamp) -> FramePlan {
        let device_epoch = self.ui.recorder.window.resources.device().epoch();
        self.ui.recorder.window.frame_runtime.begin_frame(stamp);
        self.ui.recorder.window.follow_system();
        self.ui.recorder.window.frame_runtime.take_frame_slot();
        self.ui
            .recorder
            .window
            .frame_runtime
            .tick_text_clock(self.ui.recorder.window.resources.text());
        let display_frame = self.ui.recorder.window.resources.text().frame();
        self.ui
            .recorder
            .window
            .resources
            .images()
            .open_frame(display_frame);
        let record_baseline = RecordBaseline {
            theme_epoch: self.ui.recorder.window.window_theme.epoch(),
            font_epoch: self.ui.recorder.window.resources.text().font_epoch(),
            effect_epoch: self.ui.recorder.window.resources.effects().epoch(),
            icon_epoch: self.ui.recorder.window.resources.icons().epoch(),
            image_epoch: self.ui.recorder.window.resources.images().epoch(),
            device_epoch,
            reductions: self.ui.recorder.window.frame_runtime.preferences.reductions,
        };
        let plan = self
            .ui
            .recorder
            .window
            .frame_runtime
            .take_frame_plan(FrameClassifyInput {
                display: stamp.display,
                record_baseline,
                damage_base: self.damage_base,
                input_policy: self.ui.input_policy(),
                input_signal: self.ui.recorder.window.input.signal_since_last_frame(),
                close_requested: self.ui.close_requested(),
            });
        // After the plan, which spends the requests made before it on this frame.
        if self.ui.recorder.window.window_theme.is_moving() {
            self.ui.recorder.window.frame_runtime.request_repaint();
        }
        plan
    }

    /// A frame that runs the app: the first frame's warmup, one or two record passes, and the
    /// frame's sweep.
    fn record_frame<T: App<Action = A>>(&mut self, app: &mut T) -> FrameProcessing {
        if self.is_first_frame() {
            self.warmup(app);
        }
        let action_flag = {
            tracy::zone!("WindowFrames::record_pass.A");
            self.record_pass(app, RecordPass::First)
        };
        // A modal in pass A cancelled an overlay already recorded there, which no record can take
        // back, as an app decides what to show only as it records. Pass B paints it closed; left to
        // the next frame, it would stay over the modal until some input. Rare: only an app that
        // records the modal after the overlay takes this.
        let cancel = self.ui.recorder.overlays.needs_pass();
        let double_layout =
            action_flag || self.ui.recorder.window.frame_runtime.relayout_requested() || cancel;
        if double_layout {
            tracy::zone!(
                "WindowFrames::record_pass.B",
                text = if self.ui.recorder.window.frame_runtime.relayout_requested() {
                    "relayout"
                } else if cancel {
                    "overlay cancel"
                } else {
                    "action"
                }
            );
            self.ui.recorder.window.input.clear_edges();
            self.ui.recorder.window.input.refresh_pointer_targets();
            let _ = self.record_pass(app, RecordPass::Second);
            // A modal that first recorded in pass B cancelled an overlay past the frame's last
            // pass: the next frame applies it.
            if self.ui.recorder.overlays.needs_pass() {
                self.ui.recorder.window.frame_runtime.request_repaint();
            }
        }
        // Pass B is the frame's last, so a relayout it asks for takes the next frame. Refused:
        // dropping the ask, which leaves the frame stale until input.
        let loops = self.ui.recorder.window.resources.settings().loop_policy();
        self.ui.recorder.window.frame_runtime.carry_relayout(loops);
        // The settings the record said are what it recorded under, not a change of the next frame.
        self.ui.recorder.window.frame_runtime.restate_look(
            self.ui.recorder.window.window_theme.epoch(),
            self.ui.recorder.window.frame_runtime.preferences.reductions,
        );
        self.finalize_frame();
        if double_layout {
            FrameProcessing::DoubleLayout
        } else {
            FrameProcessing::SingleLayout
        }
    }

    /// The frame's exit on every path: the effects its themes name, its damage, the next
    /// paint-animation wake, the clock's and the input's frame boundaries, and the report.
    fn close_frame(
        &mut self,
        plan: FramePlan,
        processing: FrameProcessing,
        busy: bool,
    ) -> RecordedFrame {
        // After the app ran, so a theme it set in this frame is wanted before the frame is built, and
        // a stock theme it replaced in the warmup builds nothing.
        if let Some(themes) = self.ui.recorder.window.window_theme.take_replaced() {
            let effects = self.ui.recorder.window.resources.effects();
            for theme in themes {
                theme.press_effects(|name| effects.want(name));
                theme.materials(|material| effects.want_material(material.effect));
            }
        }
        let surface = self
            .ui
            .recorder
            .window
            .frame_runtime
            .stamp()
            .display
            .logical_rect();
        let prev_time = self
            .ui
            .recorder
            .window
            .frame_runtime
            .prev_stamp
            .map(|s| s.time);
        let baseline = FrameBaseline {
            clear: self.ui.theme().window_bg,
            font_epoch: self.ui.recorder.window.resources.text().font_epoch(),
            effect_epoch: self.ui.recorder.window.resources.effects().epoch(),
            collision_overlay: !self.ui.recorder.forest.collisions.is_empty(),
        };
        // The record said a scale or debug marks the frame was not planned under.
        let restarts = self
            .target_marks
            .outlives(self.ui.recorder.window.settings.debug_overlay)
            || self
                .ui
                .recorder
                .window
                .frame_runtime
                .prev_stamp
                .is_some_and(|prev| !prev.display.raster_eq(&self.ui.display()));
        let input = DamageInput {
            forest: &self.ui.recorder.forest,
            cascade: &self.ui.recorder.window.input.arranged.cascade,
            surface,
            baseline,
            prev_time,
            now: self.ui.now(),
        };
        let damage = match plan {
            FramePlan::PaintOnly => self.damage.compute_paint_only(input),
            FramePlan::FullRecord { base, .. } => {
                let base = if restarts {
                    DamageBase::Discarded
                } else {
                    base
                };
                self.damage
                    .compute(input, &self.ui.recorder.forest.ids.removed, base)
            }
        };

        // On every path, as a paint-only frame spent the step it came for.
        let step = self
            .ui
            .recorder
            .window
            .input
            .arranged
            .cascade
            .min_paint_animation_wake(&self.ui.recorder.forest, surface, self.ui.now());
        self.ui
            .recorder
            .window
            .frame_runtime
            .set_animation_step(step);

        self.ui.recorder.window.frame_runtime.end_frame();

        // Held events apply against this frame's cascade; what input owes the frame asks for it
        // here, since no host event will.
        let double_click = self.ui.double_click_interval();
        if self.ui.recorder.window.input.admit_held(double_click) {
            self.ui.recorder.window.frame_runtime.request_repaint();
        }
        // An image that streams takes its next band from a frame, and the app shows it from one.
        if self.ui.recorder.window.resources.images().is_streaming() {
            self.ui.recorder.window.frame_runtime.request_repaint();
        }

        // A frame that only follows leads none, but where it changed an image another window draws.
        let images_moved = self
            .ui
            .recorder
            .window
            .frame_runtime
            .images_moved(self.ui.recorder.window.resources.images().epoch());
        let leads = match plan {
            _ if images_moved => Some(FrameCause::Driven),
            FramePlan::PaintOnly => None,
            FramePlan::FullRecord { leads, .. } => leads,
        };

        let key = self.ui.recorder.window.input.arranged.cascade.key;
        let same = mem::replace(&mut self.recorded, key) == key;
        let activity = if busy || !same || images_moved || self.ui.recorder.window.input.is_held() {
            FrameActivity::Changed
        } else if damage.is_none() {
            FrameActivity::Still(self.ui.recorder.window.frame_runtime.asks_itself())
        } else if self.ui.recorder.window.frame_runtime.stepped() {
            FrameActivity::Animated
        } else {
            FrameActivity::Changed
        };

        RecordedFrame {
            asked: self.ui.recorder.window.frame_runtime.asked(),
            repaint_at: self.ui.recorder.window.frame_runtime.next_wake(),
            earliest_repaint_at: self.ui.recorder.window.frame_runtime.earliest_repaint_at,
            plan: damage.map(|damage| RenderPlan {
                clear: baseline.clear,
                damage,
            }),
            processing,
            leads,
            busy,
            activity,
        }
    }

    /// Cold-start record pass, run once before frame 1 and discarded: the cascade is empty until
    /// something records, so early events hit-test against nothing.
    ///
    /// It runs against a **scratch [`Input`]** so that:
    ///
    /// - nothing consumes the real queues (pass B's `Input::clear_edges` would discard a
    ///   pre-frame click),
    /// - no watcher fires (`watch_*` bypasses hit-testing and would see pre-frame events twice),
    /// - no press resolves focus against an empty hit index
    ///   ([`FocusPolicy`](crate::primitives::input::focus_policy::FocusPolicy) would read it as a
    ///   press on nothing).
    ///
    /// The scratch starts with the real focus, and the real input keeps what the pass asked of it
    /// (`set_focus`, `clear_focus`, `withdraw_input_scope`). Afterwards the real input is restored
    /// and `pointer_pos` re-routed against the new cascade. Relayout/repaint requests are
    /// withdrawn, else frame 1 runs three record passes instead of two. Where
    /// the pass said another scale than the window opened at, the input kept from before it is
    /// said again in the new one.
    ///
    /// [`Input`]: crate::input::Input
    fn warmup<T: App<Action = A>>(&mut self, app: &mut T) {
        tracy::zone!("WindowFrames::record_pass.warmup");
        let opened_at = self.ui.display().scale_factor();
        let scratch = self.ui.recorder.window.input.warmup_scratch();
        let saved_input = mem::replace(&mut self.ui.recorder.window.input, scratch);
        let _ = self.record_pass(app, RecordPass::Warmup);
        let warmup_input = mem::replace(&mut self.ui.recorder.window.input, saved_input);
        self.ui.recorder.window.input.adopt_warmup(warmup_input);
        let scale = self.ui.display().scale_factor();
        if scale != opened_at {
            self.ui
                .recorder
                .window
                .input
                .restate_scale(opened_at, scale);
        }
        self.ui.recorder.window.input.refresh_pointer_targets();
        self.ui.recorder.window.frame_runtime.withdraw_requests();
    }

    /// One `pre_record`, user record, `post_record` cycle; returns whether it saw action input,
    /// which triggers a second pass.
    fn record_pass<T: App<Action = A>>(&mut self, app: &mut T, pass: RecordPass) -> bool {
        let action_flag = self.record_user(app, pass);
        self.post_record();
        action_flag
    }

    fn record_user<T: App<Action = A>>(&mut self, app: &mut T, pass: RecordPass) -> bool {
        self.pre_record(pass);
        // Synthetic viewport root for Layer::Main; else the first user node becomes the root and
        // layout forces its rect to the surface, overriding its `Sizing` / `Sense`.
        let viewport_id = self
            .ui
            .resolve_ident(IdRecipe::Verbatim(WidgetId::VIEWPORT));
        self.ui.open_node(viewport_id, &Node::viewport(), None);
        {
            tracy::zone!("WindowFrames::record_user");
            app.record(Frame::new(&mut self.ui));
        }
        let action_flag = self.ui.recorder.window.input.take_action_flag();
        if self.ui.recorder.window.settings.debug_overlay.frame_stats {
            frame_stats_readout::record(&mut self.ui);
        }
        self.ui.close_node();
        action_flag
    }

    /// Opens the pass: clears everything the user closure is about to refill.
    ///
    /// Each reset is per *pass* because the closure re-asserts it; a `PaintOnly` frame runs no
    /// closure and must keep the previous values. State the closure does not re-assert belongs in
    /// `finalize_frame`'s sweep.
    fn pre_record(&mut self, pass: RecordPass) {
        tracy::zone!("WindowFrames::pre_record");
        self.ui.recorder.window.frame_runtime.begin_pass(pass);
        // A second pass keeps the first's watches: an app reads its input in the first alone, and
        // what that pass watched must still wake the window. Cost: a widget gone from the second
        // keeps its watch for one more frame, which at most asks one spare frame.
        if pass == RecordPass::First {
            self.ui.recorder.window.input.clear_watches();
        }
        self.ui.recorder.forest.pre_record();
        self.ui.recorder.window.input.pre_record();
        self.ui.recorder.window.host.window_requests.begin_pass();
        self.ui.recorder.overlays.begin_pass();
        self.ui.recorder.layout_reads.clear();
    }

    /// Record half of a pass: finalize hashes, measure, arrange, cascade, and ask for a relayout
    /// where the pass read the layout before it for what this one no longer holds. Cascade runs
    /// here so pass B of a `request_relayout` frame reads pass A's rects via [`Recorder::response_for`](crate::widget::Recorder::response_for).
    /// Stale cache entries can't match live keys and are reaped in `finalize_frame`.
    fn post_record(&mut self) {
        tracy::zone!("WindowFrames::post_record");
        self.ui.recorder.forest.post_record();
        self.layout.run(
            &self.ui.recorder.forest,
            self.ui
                .recorder
                .window
                .frame_runtime
                .stamp()
                .display
                .logical_rect(),
            &mut self.ui.recorder.window.input.arranged.layout,
        );
        let display = self.ui.recorder.window.frame_runtime.stamp().display;
        let arranged_at = self.ui.recorder.window.input.arranged_scale();
        self.cascade.run(
            CascadeSource {
                forest: &self.ui.recorder.forest,
                layout: &self.ui.recorder.window.input.arranged.layout,
                display,
                font_epoch: self.ui.recorder.window.resources.text().font_epoch(),
            },
            &mut self.ui.recorder.window.input.arranged.cascade,
        );
        let scale = display.scale_factor();
        if let Some(arranged_at) = arranged_at
            && arranged_at != scale
        {
            self.ui
                .recorder
                .window
                .input
                .restate_scale(arranged_at, scale);
        }
        if self
            .ui
            .layout_reads
            .is_stale(&self.ui.recorder.window.input.arranged)
        {
            self.ui.recorder.window.frame_runtime.request_relayout();
        }
    }

    /// The frame's sweep: diffs seen ids against the last frame, fans `removed` out to per-widget
    /// caches and ends the frame for input. Once per [`Self::frame`], so a widget vanishing in
    /// pass A and returning in pass B keeps its state.
    fn finalize_frame(&mut self) {
        tracy::zone!("WindowFrames::finalize_frame");
        let removed = self.ui.recorder.forest.ids.rollover();
        self.layout.end_frame(removed);
        self.ui
            .recorder
            .window
            .memory
            .sweep(removed, self.ui.recorder.window.frame_runtime.pass_stamp());

        let hover_moved = self.ui.recorder.window.input.settle();
        let loops = self.ui.recorder.window.resources.settings().loop_policy();
        self.ui
            .recorder
            .window
            .frame_runtime
            .carry_hover(hover_moved, loops);
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::engine::DamageEngine;
    use crate::layout::Layout;
    use crate::layout::engine::LayoutEngine;
    use crate::primitives::geometry::rect::Rect;
    use crate::theme::Theme;
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::error::ThemeEffectError;
    use crate::ui::app::App;
    use crate::ui::record_pass::RecordPass;
    use crate::ui::window_frames::WindowFrames;
    use std::rc::Rc;

    impl<A> WindowFrames<A> {
        /// Load `theme` and hold it for `scheme`.
        pub(crate) fn set_scheme_theme(
            &mut self,
            scheme: ColorScheme,
            theme: impl Into<Rc<Theme>>,
        ) -> Result<(), ThemeEffectError> {
            let theme = self.ui.assets().load_theme(theme)?;
            self.edit_settings(|settings| *settings.theme_mut(scheme) = theme);
            Ok(())
        }

        pub(crate) const fn layout_mut(&mut self) -> &mut LayoutEngine {
            &mut self.layout
        }

        pub(crate) const fn damage(&self) -> &DamageEngine {
            &self.damage
        }

        /// One layout run over the recorded forest into `out`, as a bench times it alone.
        pub(crate) fn run_layout(&mut self, surface: Rect, out: &mut Layout) {
            self.layout.run(&self.ui.recorder.forest, surface, out);
        }

        /// One record pass of `app` alone, its hashes finalized: no layout, cascade, damage or
        /// frame sweep, so a bench times record apart from the stages after it.
        pub(crate) fn record_alone<T: App<Action = A>>(&mut self, app: &mut T) {
            let _ = self.record_user(app, RecordPass::First);
            self.ui.recorder.forest.post_record();
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::engine::CascadeEngine;
    use crate::damage::engine::DamageEngine;
    use crate::gpu::gpu_paint::gpu_views::GpuViews;
    use crate::layout::engine::LayoutEngine;
    use crate::ui::window_frames::WindowFrames;

    impl<A> WindowFrames<A> {
        /// Every `GpuView` this window records.
        pub(crate) const fn gpu_views(&self) -> &GpuViews {
            &self.ui.recorder.window.memory.gpu_views
        }

        pub(crate) const fn layout(&self) -> &LayoutEngine {
            &self.layout
        }

        pub(crate) const fn cascade(&self) -> &CascadeEngine {
            &self.cascade
        }

        pub(crate) const fn damage_mut(&mut self) -> &mut DamageEngine {
            &mut self.damage
        }
    }
}
