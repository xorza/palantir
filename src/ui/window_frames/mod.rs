//! [`WindowFrames`]: what owns one window's frames, the [`Ui`] an app records through and the parts
//! only a frame runs. A host holds it; a widget, which holds a `&mut Recorder`, cannot reach it. It
//! sits under `ui` to read the private fields of `Ui`, which a place beside the hosts would open to
//! the crate.
//!
//! [`WindowFrames::record`] classifies the frame ([`FramePlan`]), then either paints from the
//! retained tree (`PaintOnly`) or runs one to three record passes and a sweep; damage runs last, in
//! `close_frame`. State the app's record re-asserts resets per pass in `Recorder::open_pass`; the rest
//! is swept once per frame.

pub(crate) mod dispatcher;
mod engines;
pub(crate) mod frame_spec;
pub(crate) mod presenter;
pub(crate) mod schedule;
pub(crate) mod screenshot_lane;
pub(crate) mod window_spec;

use crate::common::tracy;
use crate::damage::engine::DamageInput;
use crate::damage::frame_baseline::FrameBaseline;
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
use crate::gpu::surface::present_damage::PresentDamage;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::renderer::frontend::Frontend;
use crate::renderer::render_plan::RenderPlan;
use crate::renderer::row_table::RowTable;
use crate::ui::Ui;
use crate::ui::app::App;
use crate::ui::commands::UiCommands;
use crate::ui::frame_asks::FrameAsks;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::{FrameActivity, FramePaint, FrameProcessing, RecordedFrame};
use crate::ui::host_facts::HostFacts;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recorder;
use crate::ui::resources::UiResources;
use crate::ui::window::Window;
use crate::ui::window_frames::dispatcher::Dispatcher;
use crate::ui::window_frames::engines::{ArrangeInput, Engines};
use crate::ui::window_frames::frame_spec::FrameSpec;
use crate::ui::window_frames::presenter::Presenter;
use crate::ui::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame};
use crate::ui::window_frames::presenter::finished_frame::PresentParts;
use crate::ui::window_frames::presenter::paint_ctx::PaintCtx;
use crate::ui::window_frames::schedule::{
    FrameEnd, FramePlan, FrameSchedule, PlanInput, RecordBaseline, RecordEnd,
};
use crate::ui::window_frames::window_spec::WindowSpec;
use crate::ui::window_settings::WindowSettings;
use crate::window::error::ScreenshotError;
use crate::window::screenshot::{Screenshot, ScreenshotId};
use crate::window::window_commands::WindowCommands;
#[cfg(feature = "winit")]
use crate::window::window_place::WindowPlace;
use std::mem;
use std::time::Duration;

/// One window's frames: orders the phases of one and owns the part that answers for each, where
/// that phase's state is. A part never sees the root: each phase lends it what it reads. As Flutter
/// keeps its `BuildOwner` apart from the `PipelineOwner` that runs layout and paint
/// ([docs](https://api.flutter.dev/flutter/rendering/PipelineOwner-class.html)). Refused: one struct
/// over all of it, with the phases as `impl` blocks, where no type says which may touch what.
///
/// Registers its token in the window directory for as long as it lives, so no close path can leave
/// `Window::is_window_open` true.
#[derive(Debug)]
pub(crate) struct WindowFrames<A> {
    ui: Ui<A>,
    dispatcher: Dispatcher<A>,
    engines: Engines,
    schedule: FrameSchedule,
    presenter: Presenter,
    /// Record a frame the app asked to skip all the same, and hold it to showing what was there.
    verify_skips: bool,
}

/// A frame as it ran, up to its close.
#[derive(Clone, Copy, Debug)]
struct FrameRun {
    plan: FramePlan,
    /// `None` for a frame that recorded nothing.
    ran: Option<RecordRun>,
    actions_left: bool,
    /// The app asked to skip the record that ran all the same.
    skipped: bool,
    busy: bool,
}

/// What a frame's record came to.
#[derive(Clone, Copy, Debug)]
struct RecordRun {
    processing: FrameProcessing,
    end: RecordEnd,
    /// Something it left takes the next frame, past what it asked.
    drives: bool,
}

impl<A> Drop for WindowFrames<A> {
    fn drop(&mut self) {
        let window = &self.ui.recorder.window;
        window.resources.windows().remove(window.token());
    }
}

impl<A: 'static> WindowFrames<A> {
    /// The frames of the window `spec` says, over the shared `resources`, on a detached stream until
    /// the host [attaches](Self::attach) its device's. Keep one for the window's life: a new one
    /// discards the measure cache, cascade and damage baseline, forcing a full repaint.
    pub(crate) fn new(spec: WindowSpec, resources: &UiResources) -> Self {
        let WindowSpec {
            token,
            owner,
            strategy,
            opens_at,
            facts,
            waker,
        } = spec;
        resources.windows().add(token);
        let mut frames = Self {
            ui: Ui::new(Window::new(token, resources.clone(), facts, waker)),
            dispatcher: Dispatcher::default(),
            engines: Engines::new(resources.text().clone()),
            schedule: FrameSchedule::default(),
            presenter: Presenter::new(owner, strategy),
            verify_skips: false,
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

    /// Ask for an image of the next frame that paints, for whoever drives the window from outside
    /// its app: [`Self::screenshot_taken`] gives it in the frame it lands in.
    ///
    /// # Errors
    ///
    /// [`ScreenshotLane::ask`](crate::ui::window_frames::screenshot_lane::ScreenshotLane::ask)'s.
    #[track_caller]
    pub(crate) fn ask_screenshot(
        &mut self,
        region: Option<Rect>,
    ) -> Result<ScreenshotId, ScreenshotError> {
        let window = self.window().display().logical_rect();
        let id = self
            .ui
            .recorder
            .window
            .host
            .screenshots
            .ask(region, window)?;
        self.schedule.ask();
        Ok(id)
    }

    /// What the ask `id` of [`Self::ask_screenshot`] got, during the one frame it lands in; `None`
    /// in every other frame. Answers land in the order asked, one a frame.
    pub(crate) fn screenshot_taken(
        &self,
        id: ScreenshotId,
    ) -> Option<Result<&Screenshot, ScreenshotError>> {
        let landed = self.window().host.screenshots.landed()?;
        (landed.id() == id).then(|| landed.image())
    }

    pub(crate) const fn has_pending_screenshots(&self) -> bool {
        self.window().host.screenshots.has_pending()
    }

    /// Whether the device's copy of every screenshot owed has landed, or failed, so the next frame
    /// hands the oldest over.
    pub(crate) fn screenshots_landed(&self) -> bool {
        self.window().host.screenshots.all_landed()
    }

    /// Draw on `backend`'s device from now on; see [`Presenter::attach`]. Each screenshot on its way
    /// back from an earlier device goes back to the asks, ahead of those queued since.
    pub(crate) fn attach(&mut self, backend: &WgpuBackend) {
        self.presenter.attach(backend);
        self.ui.recorder.window.host.screenshots.requeue_pending();
    }

    /// Close the window: `backend` drops what it keeps for its render owner, `GpuView` targets
    /// that owner-scoped eviction would otherwise hold until shutdown and the pins on the cutout
    /// tables its plan holds; its render stream drops with it, and `Drop` retires its directory
    /// entry.
    #[cfg_attr(
        all(not(feature = "winit"), not(test)),
        expect(
            dead_code,
            reason = "only the windowed host closes a window while it runs, and the tests"
        )
    )]
    pub(crate) fn close(mut self, backend: &mut WgpuBackend) {
        self.presenter.retire(backend);
    }

    /// Give back what the window's render stream holds and no coming frame reads, as the system runs
    /// short of memory.
    #[cfg_attr(
        not(feature = "winit"),
        expect(
            dead_code,
            reason = "not `cfg`: the winit host is only the current caller, and an embedding host needs this entry point too"
        )
    )]
    pub(crate) fn purge(&mut self) {
        self.presenter.purge();
    }

    /// Declare the target's contents gone, as the winit host does when its swapchain rebuilds at the
    /// same [`TargetKey`](crate::ui::window_frames::frame_spec::TargetKey).
    pub(crate) const fn invalidate_target_contents(&mut self) {
        self.presenter.invalidate_target_contents();
    }

    /// The stamp of the frame `spec` describes, as [`Self::record`] runs it.
    ///
    /// The one place the user scale and the host's pixel snapping reach a frame; the scale is
    /// the last record's, which this frame's may move.
    pub(crate) const fn stamp(&self, spec: &FrameSpec) -> FrameStamp {
        let window = self.window();
        let display = Display {
            physical: spec.target.physical,
            system_scale: spec.system_scale,
            user_scale: window.settings().user_scale,
            pixel_snap: window.facts.pixel_snap,
            refresh_millihertz: spec.refresh_millihertz,
        };
        FrameStamp::new(display, spec.now)
    }

    /// The CPU half of a frame that paints, the one sequence every painting host runs: ready the
    /// device, record `app`, and build the draw list. [`Self::submit`] is the other half.
    pub(crate) fn paint<'f, T: App<Action = A>>(
        &mut self,
        ctx: PaintCtx<'f, '_>,
        spec: FrameSpec,
        app: &mut T,
    ) -> CpuFrame<'f> {
        let Window {
            resources, host, ..
        } = &mut self.ui.recorder.window;
        self.presenter
            .open(ctx.backend, spec.target.format, resources.effects());
        // The oldest the device has finished: an edge of exactly this frame.
        host.screenshots.land(ctx.backend.gpu());
        let recorded = self.record(spec, app);
        #[cfg(feature = "internals")]
        let recorded = self.force(recorded);
        let dirty = self.engines.dirty_backdrops();
        let parts = PresentParts::new(&mut self.ui.recorder, dirty);
        self.presenter.build(ctx, parts, recorded)
    }

    /// The stage every host runs: the app's lifecycle under the display minted from `spec`, record
    /// through damage. A host that paints runs it through [`Self::paint`]; one that does not closes it
    /// with [`Self::finish_unpainted`], as
    /// [branches gather at the top](https://matklad.github.io/2023/11/15/push-ifs-up-and-fors-down.html).
    /// Refused: a depth parameter, which rode the frontend and the cutout placements through calls
    /// that read neither; a `Frame<'a>` context over the whole stack, which hides what each stage
    /// reads.
    pub(crate) fn record<T: App<Action = A>>(
        &mut self,
        spec: FrameSpec,
        app: &mut T,
    ) -> RecordedFrame {
        tracy::zone!();
        self.presenter.note_target(spec.target);
        let first_frame = self.window().clock.is_first_frame();
        let mut plan = self.open_frame(&spec);
        let mut skipped = false;
        // Only `update` takes what waits.
        let mut actions_left = self.dispatcher.has_actions();
        if let FramePlan::FullRecord { may_skip, .. } = plan {
            let window = &mut self.ui.recorder.window;
            let updated = self.dispatcher.update(app, window);
            actions_left = updated.actions_left;
            skipped = updated.skips && may_skip;
            if skipped && !self.verify_skips {
                plan = FramePlan::PaintOnly;
            }
        }
        let ran = match plan {
            FramePlan::PaintOnly => {
                tracy::zone!("WindowFrames::record.paint_only");
                // Record payloads are not cleared: the live `tree.shapes` still index into them.
                // No record cleans up the input, so under `OnDelta` an unrouted event can land here
                // with the sticky arrival flag set, and a skipped record's edges are spent.
                self.ui.recorder.window.input.clear_edges();
                None
            }
            FramePlan::FullRecord { .. } => {
                let ran = self.record_frame(app);
                let window = self.window();
                // The record said a scale or debug marks the frame was not planned under.
                if window.clock.raster_moved()
                    || self
                        .presenter
                        .marks_outlive(window.settings().debug_overlay)
                {
                    plan = plan.restarted();
                }
                Some(ran)
            }
        };
        let frame = self.close_frame(FrameRun {
            plan,
            ran,
            actions_left,
            skipped: skipped && self.verify_skips,
            busy: app.is_busy(),
        });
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

    /// Close a frame that paints nothing; see [`Presenter::finish_unpainted`]. It drops the
    /// screenshots asked in it, as no image lands for them.
    pub(crate) fn finish_unpainted(&mut self) {
        self.ui.recorder.window.host.screenshots.drop_asks();
        self.presenter.finish_unpainted();
    }

    /// The GPU half: draw `built` into `target`, and answer what it changed there.
    pub(crate) fn submit(
        &mut self,
        backend: &mut WgpuBackend,
        target: RenderTarget<'_>,
        built: BuiltFrame<'_>,
    ) -> PresentDamage {
        let dirty = self.engines.dirty_backdrops();
        let parts = PresentParts::new(&mut self.ui.recorder, dirty);
        self.presenter.submit(backend, target, built, parts)
    }

    /// Build the draw list of `plan` for no target; see [`Presenter::compose`].
    pub(crate) fn compose(
        &mut self,
        frontend: &mut Frontend,
        rows: &mut RowTable,
        plan: RenderPlan,
    ) {
        let dirty = self.engines.dirty_backdrops();
        let parts = PresentParts::new(&mut self.ui.recorder, dirty);
        self.presenter.compose(frontend, rows, parts.frame, plan);
    }

    /// What the window keeps and its last frame showed.
    pub(crate) const fn window(&self) -> &Window {
        &self.ui.recorder.window
    }

    /// Have the next frame record what another window's frame, or a change made outside every
    /// frame, did to the app. It outlives a skipped frame.
    #[cfg(any(test, feature = "winit"))]
    pub(crate) fn request_follow(&mut self, cause: FrameCause) {
        self.schedule.follow(cause);
    }

    /// Hold each skipped record to what it would have shown.
    pub(crate) const fn verify_skips(&mut self) {
        self.verify_skips = true;
    }

    /// Have the next frame run the app, for a reason from outside its records.
    pub(crate) const fn request_frame(&mut self) {
        self.schedule.ask();
    }

    /// Feed an event that arrived at `now`. The winit host stamps it on an input clock of its
    /// own, which runs on while a hidden window's frame clock skips the span, so two presses
    /// either side never read as a double click; the offscreen host stamps it from the source its
    /// frames read. The [`InputDelta`] says whether to redraw.
    #[inline]
    pub(crate) fn on_input(&mut self, event: InputEvent<'_>, now: Duration) -> InputDelta {
        let window = &mut self.ui.recorder.window;
        let rules = window.press_rules();
        window.input.on_input(event, rules, now)
    }

    /// Take the host's facts, which moved, and ask for the frame that shows them. Every window is
    /// told, so none leads the others.
    pub(crate) fn note_facts(&mut self, facts: HostFacts) {
        self.ui.recorder.window.facts = facts;
        self.schedule.follow(FrameCause::Driven);
    }

    /// Take where the window sits, as the host sees it now.
    #[cfg(feature = "winit")]
    pub(crate) const fn note_place(&mut self, place: WindowPlace) {
        self.ui.recorder.window.place = place;
    }

    /// Ask the app, in the frame to come, whether the window may close; it closes after that frame
    /// unless the app [keeps it open](crate::widget::Recorder::keep_open).
    pub(crate) const fn request_close(&mut self) {
        let host = &mut self.ui.recorder.window.host;
        debug_assert!(
            !host.window_requests.close_vetoed,
            "a veto outlived the frame that raised it",
        );
        host.close_requested = true;
    }

    /// Run `act` between two frames, as an [`App::update`] runs ahead of one: it reads the window,
    /// and what it asks for is carried out as it returns. Asks for the frame that shows it.
    pub(crate) fn between<R>(&mut self, act: impl FnOnce(&Window, &mut UiCommands) -> R) -> R {
        let made = self.dispatcher.between(&mut self.ui.recorder.window, act);
        self.schedule.ask();
        made
    }

    /// [`Self::between`] for what reads nothing.
    pub(crate) fn command(&mut self, ask: impl FnOnce(&mut UiCommands)) {
        self.between(|_, commands| ask(commands));
    }

    /// Edit the settings the window holds, for a host whose app says none of its own, and ask for a
    /// frame where what it shows moved.
    pub(crate) fn edit_settings(&mut self, edit: impl FnOnce(&mut WindowSettings)) {
        let window = &mut self.ui.recorder.window;
        let mut settings = window.look.held_settings();
        edit(&mut settings);
        if window.apply_settings(settings) {
            self.request_frame();
        }
    }

    /// Drain this frame's window scratch into `commands` and return whether the window outlives a
    /// close request; see
    /// [`WindowRequests::drain`](crate::window::window_requests::WindowRequests::drain).
    pub(crate) fn drain_window_output(&mut self, commands: &mut WindowCommands) -> bool {
        let window = &mut self.ui.recorder.window;
        let token = window.token();
        let host = &mut window.host;
        let close_requested = mem::take(&mut host.close_requested);
        host.window_requests.drain(token, close_requested, commands)
    }

    /// Set the last frame's stamp. `Some` makes the next frame warm (skips warmup); `None` is a
    /// cold start.
    pub(crate) const fn set_prev_stamp(&mut self, stamp: FrameStamp) {
        self.ui.recorder.window.clock.set_prev_stamp(stamp);
    }

    /// Replace the display the next frame lays out at, as a harness shows it before the frame.
    pub(crate) const fn set_display(&mut self, display: Display) {
        self.ui.recorder.window.clock.set_display(display);
    }

    /// The frame's entry: move the clocks and the theme on, and classify the frame against what the
    /// retained tree was recorded under.
    fn open_frame(&mut self, spec: &FrameSpec) -> FramePlan {
        let stamp = self.stamp(spec);
        let Recorder { window, asks, .. } = &mut self.ui.recorder;
        self.schedule.adopt(mem::take(asks));
        window.open_frame(stamp, spec.shown_again);
        let resources = &window.resources;
        self.engines.open_frame(resources);
        self.schedule.plan(PlanInput {
            clock: &window.clock,
            baseline: RecordBaseline {
                theme_epoch: window.look.theme.epoch(),
                font_epoch: resources.text().font_epoch(),
                effect_epoch: resources.effects().epoch(),
                icon_epoch: resources.icons().epoch(),
                image_epoch: resources.images().epoch(),
                device_epoch: resources.device().epoch(),
                reductions: window.look.preferences.reductions,
            },
            base: self.presenter.damage_base(),
            // The policy names a cut on `InputSignal`'s ordered scale; the gate is the comparison.
            input_asks: window.input.signal_since_last_frame()
                >= window.input_policy().record_threshold(),
            close_asked: window.close_requested(),
            image_landed: window.host.screenshots.landed().is_some(),
        })
    }

    /// A frame that runs the app: the first frame's warmup, one or two record passes, what they ended,
    /// and the frame's sweep. A widget that vanishes in the first pass and returns in the second
    /// keeps its state, as the sweep comes after both.
    fn record_frame<T: App<Action = A>>(&mut self, app: &mut T) -> RecordRun {
        self.dispatcher.lend_rows(&mut self.ui);
        // The cascade is empty until something records. Input that came before it waits for the
        // frame after ([`Input`](crate::input::Input)), but for where the pointer is, which this
        // pass's cascade routes.
        if self.window().clock.is_first_frame() {
            tracy::zone!("WindowFrames::record_pass.warmup");
            self.record_pass(app, RecordPass::Warmup);
            let recorder = &mut self.ui.recorder;
            recorder.window.input.refresh_pointer_targets();
            // Else frame 1 runs three passes instead of two.
            recorder.asks = FrameAsks::default();
        }
        {
            tracy::zone!("WindowFrames::record_pass.A");
            self.record_pass(app, RecordPass::First);
        }
        // A modal in pass A cancelled an overlay already recorded there, which no record can take
        // back, as an app decides what to show only as it records. Pass B paints it closed; left to
        // the next frame, it would stay over the modal until some input. Rare: only an app that
        // records the modal after the overlay takes this.
        let recorder = &mut self.ui.recorder;
        let relayout = recorder.asks.relayout;
        let cancel = recorder.overlays.needs_pass();
        let double_layout = recorder.window.input.settles() || relayout || cancel;
        if double_layout {
            tracy::zone!(
                "WindowFrames::record_pass.B",
                text = if relayout {
                    "relayout"
                } else if cancel {
                    "overlay cancel"
                } else {
                    "action"
                }
            );
            let input = &mut recorder.window.input;
            input.clear_edges();
            input.refresh_pointer_targets();
            self.record_pass(app, RecordPass::Second);
        }
        self.dispatcher.take_rows(&mut self.ui);

        let Recorder {
            window,
            forest,
            overlays,
            asks,
            ..
        } = &mut self.ui.recorder;
        // A modal that first recorded in pass B cancelled an overlay past the frame's last pass: the
        // next frame applies it.
        let cancelled = double_layout && overlays.needs_pass();
        let hover_moved = window.input.settle();
        let ended = self.dispatcher.end_record(window, overlays);
        let removed = forest.ids.rollover();
        self.engines.sweep(removed);
        window.memory.sweep(removed, window.clock.pass_stamp());
        RecordRun {
            processing: if double_layout {
                FrameProcessing::DoubleLayout
            } else {
                FrameProcessing::SingleLayout
            },
            end: RecordEnd {
                asks: mem::take(asks),
                hover_moved,
                theme_epoch: window.look.theme.epoch(),
                reductions: window.look.preferences.reductions,
            },
            drives: cancelled || ended,
        }
    }

    /// One pass of `app`'s record and the layout and cascade of what it recorded, which the next pass
    /// reads via [`Recorder::response_for`](crate::widget::Recorder::response_for).
    fn record_pass<T: App<Action = A>>(&mut self, app: &mut T, pass: RecordPass) {
        let window = self.window();
        // The scale input is kept at: before any layout, the one the window opened at.
        let kept_at = window
            .arranged_scale()
            .unwrap_or_else(|| window.display().scale_factor());
        self.ui.run_pass(app, pass);
        let recorder = &mut self.ui.recorder;
        let window = &mut recorder.window;
        let input = ArrangeInput {
            forest: &recorder.forest,
            display: window.display(),
            font_epoch: window.resources.text().font_epoch(),
        };
        self.engines.arrange(input, &mut window.input.arranged);
        recorder.note_arranged(kept_at);
    }

    /// The frame's exit on every path: the effects its themes name, its damage, the next
    /// paint-animation wake, the clock's and the input's frame boundaries, and the report.
    fn close_frame(&mut self, run: FrameRun) -> RecordedFrame {
        let FrameRun {
            plan,
            ran,
            actions_left,
            skipped,
            busy,
        } = run;
        let Recorder { window, forest, .. } = &mut self.ui.recorder;
        // After the app ran, so a theme it set in this frame is wanted before the frame is built, and
        // a stock theme it replaced in the warmup builds nothing.
        window.want_effects();
        let (surface, now) = (window.display().logical_rect(), window.now());
        let baseline = FrameBaseline {
            clear: window.theme().window_bg,
            font_epoch: window.resources.text().font_epoch(),
            effect_epoch: window.resources.effects().epoch(),
            collision_overlay: !forest.collisions.is_empty(),
        };
        let cascade = &window.input.arranged.cascade;
        let input = DamageInput {
            forest,
            cascade,
            surface,
            baseline,
            prev_time: window.clock.prev_time(),
            now,
        };
        let damage = self.engines.damage(input, plan, &forest.ids.removed);
        let same = self.engines.note_recorded(cascade.key);
        let step = cascade.min_paint_animation_wake(forest, surface, now);

        let processing = ran.map_or(FrameProcessing::PaintOnly, |ran| ran.processing);
        window.close_frame(processing);
        // Held events apply against this frame's cascade; what input owes the frame asks for it
        // here, since no host event will.
        let rules = window.press_rules();
        let holds_input = window.input.admit_held(rules);
        let images = window.resources.images();
        let owed = self.schedule.close(FrameEnd {
            clock: &window.clock,
            record: ran.map(|ran| ran.end),
            actions_left,
            // An image that streams takes its next band from a frame, and the app shows it from one.
            drives: holds_input
                || images.is_streaming()
                || window.look.theme.is_moving()
                || ran.is_some_and(|ran| ran.drives),
            step,
            image_epoch: images.epoch(),
            frame_rate: window.look.preferences.frame_rate,
            policy: window.facts.loop_policy,
        });

        // A frame that only follows leads none, but where it changed an image another window draws.
        let leads = match plan {
            _ if owed.images_moved => Some(FrameCause::Driven),
            FramePlan::PaintOnly => None,
            FramePlan::FullRecord { leads, .. } => leads,
        };
        if skipped {
            assert!(
                same,
                "`Commands::skip_record` in a frame whose record laid the window out otherwise",
            );
            assert!(
                damage.is_none() || owed.stepped,
                "`Commands::skip_record` in a frame whose record shows something else",
            );
        }
        let activity = if busy || !same || owed.images_moved || window.input.is_held() {
            FrameActivity::Changed
        } else if damage.is_none() {
            FrameActivity::Still(owed.asks_itself)
        } else if owed.stepped {
            FrameActivity::Animated
        } else {
            FrameActivity::Changed
        };

        RecordedFrame {
            asked: owed.asked,
            repaint_at: owed.repaint_at,
            earliest_repaint_at: owed.earliest_repaint_at,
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
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::Damage;
    use crate::damage::engine::DamageEngine;
    use crate::layout::Layout;
    use crate::layout::engine::LayoutEngine;
    use crate::primitives::geometry::rect::Rect;
    use crate::renderer::render_plan::RenderPlan;
    use crate::theme::Theme;
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::error::ThemeEffectError;
    use crate::ui::app::App;
    use crate::ui::frame_asks::FrameAsks;
    use crate::ui::frame_report::RecordedFrame;
    use crate::ui::record_pass::RecordPass;
    use crate::ui::window_frames::WindowFrames;
    use std::rc::Rc;

    impl<A: 'static> WindowFrames<A> {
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
            &mut self.engines.layout
        }

        pub(crate) const fn damage(&self) -> &DamageEngine {
            &self.engines.damage
        }

        /// Have the next frame that paints paint `damage` over a change of `changed`, past the
        /// damage engine's answer and the present path's promotion, so a bench can time a decision
        /// production would not make.
        pub(crate) fn force_next_frame(&mut self, damage: Damage, changed: &[Rect]) {
            self.presenter.forced.set(damage, changed);
        }

        /// `recorded` with the forced decision in its plan, the backdrops its change left stale
        /// marked.
        pub(super) fn force(&mut self, mut recorded: RecordedFrame) -> RecordedFrame {
            let forced = &mut self.presenter.forced;
            let Some(damage) = forced.take() else {
                return recorded;
            };
            recorded.plan = Some(RenderPlan {
                clear: self.ui.theme().window_bg,
                damage,
            });
            // A whole frame captures every backdrop and reports none stale.
            if matches!(damage, Damage::Partial(_)) {
                for backdrop in self.ui.frame_scene().backdrops() {
                    if forced.touches(backdrop.footprint) {
                        self.engines.damage.force_stale_backdrop(backdrop.key);
                    }
                }
            }
            recorded
        }

        /// Shade every shadow corner instead of baking tables: the visual suite's reference.
        pub(crate) fn disable_cutout_tables(&mut self) {
            self.presenter.disable_cutout_tables();
        }

        /// One layout run over the recorded forest into `out`, as a bench times it alone.
        pub(crate) fn run_layout(&mut self, surface: Rect, out: &mut Layout) {
            self.engines
                .layout
                .run(&self.ui.recorder.forest, surface, out);
        }

        /// One record pass of `app` alone, its hashes finalized: no layout, cascade, damage or
        /// frame sweep, so a bench times record apart from the stages after it.
        pub(crate) fn record_alone<T: App<Action = A>>(&mut self, app: &mut T) {
            self.dispatcher.lend_rows(&mut self.ui);
            self.ui.run_pass(app, RecordPass::First);
            self.dispatcher.take_rows(&mut self.ui);
            self.ui.recorder.asks = FrameAsks::default();
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::engine::CascadeEngine;
    use crate::damage::engine::DamageEngine;
    use crate::gpu::gpu_paint::gpu_views::GpuViews;
    use crate::gpu::render_owner_id::RenderOwnerId;
    use crate::layout::engine::LayoutEngine;
    use crate::ui::window_frames::WindowFrames;
    use std::time::Duration;

    impl<A: 'static> WindowFrames<A> {
        /// Leave a skipped frame unrecorded, as a host does.
        pub(crate) const fn trust_skips(&mut self) {
            self.verify_skips = false;
        }

        pub(crate) const fn render_owner(&self) -> RenderOwnerId {
            self.presenter.render_owner()
        }

        /// Whether the target holds this window's last output.
        pub(crate) const fn output_valid(&self) -> bool {
            self.presenter.output_valid()
        }

        /// Whether a partial frame of this window painted a damage canvas.
        pub(crate) const fn holds_canvas(&self) -> bool {
            self.presenter.holds_canvas()
        }

        /// Have a paint animation's step due at `at`.
        pub(crate) const fn step_at(&mut self, at: Duration) {
            self.schedule.set_step(Some(at));
        }

        /// Every `GpuView` this window records.
        pub(crate) const fn gpu_views(&self) -> &GpuViews {
            &self.window().memory.gpu_views
        }

        pub(crate) const fn layout(&self) -> &LayoutEngine {
            &self.engines.layout
        }

        pub(crate) const fn cascade(&self) -> &CascadeEngine {
            &self.engines.cascade
        }

        pub(crate) const fn damage_mut(&mut self) -> &mut DamageEngine {
            &mut self.engines.damage
        }
    }
}
