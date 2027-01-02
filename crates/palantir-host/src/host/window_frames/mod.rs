//! [`WindowFrames`]: what owns one window's frames, the [`Ui`] an app records through and the parts
//! only a frame runs. A host holds it; a widget, which holds a `&mut Recorder`, cannot reach it.
//!
//! [`WindowFrames::record`] classifies the frame ([`FramePlan`]), then either paints from the
//! retained tree (`PaintOnly`) or runs one to three record passes and a sweep; damage runs last, in
//! `close_frame`. State the app's record re-asserts resets per pass in `RecorderParts::open_pass`;
//! the rest is swept once per frame.

mod engines;
pub(crate) mod frame_spec;
pub(crate) mod presenter;
pub(crate) mod schedule;
pub(crate) mod screenshot_lane;
pub(crate) mod update_rounds;
pub(crate) mod window_spec;

use crate::host::window_frames::engines::{ArrangeInput, Engines};
use crate::host::window_frames::frame_spec::FrameSpec;
use crate::host::window_frames::presenter::Presenter;
use crate::host::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame};
use crate::host::window_frames::presenter::finished_frame::PresentParts;
use crate::host::window_frames::presenter::paint_ctx::PaintCtx;
use crate::host::window_frames::schedule::{
    FrameEnd, FramePlan, FrameSchedule, PlanInput, RecordBaseline, RecordEnd,
};
use crate::host::window_frames::update_rounds::UpdateRounds;
use crate::host::window_frames::window_spec::WindowSpec;
#[cfg(feature = "winit")]
use palantir_core::parts::WindowPlace;
use palantir_core::parts::{
    Arrival, DamageInput, Dispatcher, DisplayFacts, FrameActivity, FrameAsks, FrameBaseline,
    FrameCause, FrameProcessing, FrameStamp, HostFacts, RecordPass, RecordedFrame, RecorderParts,
    RenderPlan, ScreenshotId, ShaperParts, UiParts, UiResources, WindowCommands, WindowParts,
    tracy,
};
use palantir_core::{
    App, Display, FramePaint, InputDelta, InputEvent, Rect, Screenshot, ScreenshotError,
    ShownFrame, Ui, UiCommands, Window, WindowSettings,
};
use palantir_render::RenderTarget;
use palantir_render::parts::{Frontend, PresentDamage, RowTable, WgpuBackend};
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
pub struct WindowFrames<A> {
    ui: Ui<A>,
    dispatcher: Dispatcher<A>,
    rounds: UpdateRounds<A>,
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
}

/// What a frame's record came to.
#[derive(Clone, Copy, Debug)]
struct RecordRun {
    processing: FrameProcessing,
    end: RecordEnd,
    /// Something it left takes the next frame, past what it asked.
    drives: bool,
}

/// What the window of `ui` holds, to write.
const fn window_parts<A>(ui: &mut Ui<A>) -> &mut WindowParts {
    let recorder = &mut UiParts::of_mut(ui).recorder;
    WindowParts::of_mut(&mut RecorderParts::of_mut(recorder).window)
}

impl<A> Drop for WindowFrames<A> {
    fn drop(&mut self) {
        let window: &Window = &self.ui;
        WindowParts::of(window)
            .resources
            .windows()
            .remove(window.token());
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
            ui: UiParts::open(WindowParts::open(token, resources.clone(), facts, waker)),
            dispatcher: Dispatcher::default(),
            rounds: UpdateRounds::default(),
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

    /// The frame on the screen, for a host to read between two.
    pub(crate) const fn shown(&self) -> ShownFrame<'_> {
        RecorderParts::shown(&UiParts::of(&self.ui).recorder)
    }

    /// Ask for an image of the next frame that paints, for whoever drives the window from outside
    /// its app: [`Self::screenshot_taken`] gives it in the frame it lands in.
    ///
    /// # Errors
    ///
    /// [`ScreenshotLane::ask`](crate::host::window_frames::screenshot_lane::ScreenshotLane::ask)'s.
    #[track_caller]
    pub(crate) fn ask_screenshot(
        &mut self,
        region: Option<Rect>,
    ) -> Result<ScreenshotId, ScreenshotError> {
        let window = self.window().display().logical_rect();
        let id = self.presenter.screenshots.ask(region, window)?;
        self.schedule.ask();
        Ok(id)
    }

    /// What the ask `id` of [`Self::ask_screenshot`] got, during the one frame it lands in; `None`
    /// in every other frame. Answers land in the order asked, one a frame.
    pub(crate) fn screenshot_taken(
        &self,
        id: ScreenshotId,
    ) -> Option<Result<&Screenshot, ScreenshotError>> {
        let landed = self.presenter.screenshots.landed()?;
        (landed.id() == id).then(|| landed.image())
    }

    pub(crate) const fn has_pending_screenshots(&self) -> bool {
        self.presenter.screenshots.has_pending()
    }

    /// Whether the device's copy of every screenshot owed has landed, or failed, so the next frame
    /// hands the oldest over.
    pub(crate) fn screenshots_landed(&self) -> bool {
        self.presenter.screenshots.all_landed()
    }

    /// Draw on `backend`'s device from now on; see [`Presenter::attach`].
    pub(crate) fn attach(&mut self, backend: &WgpuBackend) {
        self.presenter.attach(backend);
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
    /// same [`TargetKey`](crate::host::window_frames::frame_spec::TargetKey).
    pub(crate) const fn invalidate_target_contents(&mut self) {
        self.presenter.invalidate_target_contents();
    }

    /// The stamp of the frame `spec` describes, as [`Self::record`] runs it.
    ///
    /// The one place the user scale and the host's pixel snapping reach a frame; the scale is
    /// the last record's, which this frame's may move.
    pub(crate) const fn stamp(&self, spec: &FrameSpec) -> FrameStamp {
        let window = WindowParts::of(self.window());
        let display = DisplayFacts {
            physical: spec.target.physical,
            system_scale: spec.system_scale,
            user_scale: window.settings().user_scale,
            pixel_snap: window.facts.pixel_snap,
            refresh_millihertz: spec.refresh_millihertz,
        }
        .display();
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
        let effects = WindowParts::of(&self.ui).resources.effects();
        self.presenter
            .open(ctx.backend, spec.target.format, effects);
        let recorded = self.record(spec, app);
        #[cfg(feature = "internals")]
        let recorded = self.force(recorded);
        let dirty = self.engines.dirty_backdrops();
        let parts = PresentParts::new(&mut self.ui, dirty);
        self.presenter.build(ctx, parts.frame, recorded)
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
        let first_frame = WindowParts::of(self.window()).clock.is_first_frame();
        let mut plan = self.open_frame(&spec);
        let mut skipped = false;
        // Only `update` takes what waits.
        let mut actions_left = !self.dispatcher.actions.is_empty();
        if let FramePlan::FullRecord { may_skip, .. } = plan {
            let window = &mut RecorderParts::of_mut(&mut self.ui).window;
            let lane = &mut self.presenter.screenshots;
            let updated = self.rounds.run(app, window, &mut self.dispatcher, lane);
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
                // A skipped record's edges are spent, and what moved with no one to read it is old.
                window_parts(&mut self.ui).input.clear_edges();
                None
            }
            FramePlan::FullRecord { .. } => {
                let ran = self.record_frame(app);
                let window = WindowParts::of(self.window());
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

    /// Close a frame that paints nothing; see [`Presenter::finish_unpainted`].
    pub(crate) fn finish_unpainted(&mut self) {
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
        let parts = PresentParts::new(&mut self.ui, dirty);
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
        let parts = PresentParts::new(&mut self.ui, dirty);
        self.presenter.compose(frontend, rows, parts.frame, plan);
    }

    /// What the window keeps and its last frame showed.
    pub(crate) const fn window(&self) -> &Window {
        &RecorderParts::of(&UiParts::of(&self.ui).recorder).window
    }

    /// Have the next frame record what another window's frame, or a change made outside every
    /// frame, did to the app. It outlives a skipped frame.
    #[cfg(any(feature = "internals", feature = "winit"))]
    pub fn request_follow(&mut self, cause: FrameCause) {
        self.schedule.follow(cause);
    }

    /// Hold each skipped record to what it would have shown.
    pub(crate) const fn verify_skips(&mut self) {
        self.verify_skips = true;
    }

    /// Have the next frame run the app, for a reason from outside its records.
    pub const fn request_frame(&mut self) {
        self.schedule.ask();
    }

    /// Feed an event that arrived at `now`. The winit host stamps it on an input clock of its
    /// own, which runs on while a hidden window's frame clock skips the span, so two presses
    /// either side never read as a double click; the offscreen host stamps it from the source its
    /// frames read. The [`InputDelta`] says whether to redraw.
    #[inline]
    pub fn on_input(&mut self, event: InputEvent<'_>, now: Duration) -> InputDelta {
        let window = window_parts(&mut self.ui);
        let at = Arrival {
            listeners: self.dispatcher.listeners(),
            rules: window.press_rules(),
            now,
        };
        window.input.on_input(event, at)
    }

    /// Take the host's facts, which moved, and ask for the frame that shows them. Every window is
    /// told, so none leads the others.
    pub(crate) fn note_facts(&mut self, facts: HostFacts) {
        window_parts(&mut self.ui).facts = facts;
        self.schedule.follow(FrameCause::Driven);
    }

    /// Take where the window sits, as the host sees it now.
    #[cfg(feature = "winit")]
    pub(crate) const fn note_place(&mut self, place: WindowPlace) {
        window_parts(&mut self.ui).place = place;
    }

    /// Have the next frame ask the app whether the window closes; [`Self::drain_window_output`]
    /// settles it.
    pub(crate) const fn request_close(&mut self) {
        self.dispatcher.outbox.ask_close();
    }

    /// `Self::between` for what reads nothing.
    pub fn command(&mut self, ask: impl FnOnce(&mut UiCommands)) {
        self.between(|_, commands| ask(commands));
    }

    /// Run `act` between two frames, as an [`App::update`] runs ahead of one: it reads the window,
    /// and what it asks for is carried out as it returns. Asks for the frame that shows it.
    pub(crate) fn between<R>(&mut self, act: impl FnOnce(&Window, &mut UiCommands) -> R) -> R {
        let made = self
            .dispatcher
            .between(&mut RecorderParts::of_mut(&mut self.ui).window, act);
        self.schedule.ask();
        made
    }

    /// Edit the settings the window holds, for a host whose app says none of its own, and ask for a
    /// frame where what it shows moved.
    pub fn edit_settings(&mut self, edit: impl FnOnce(&mut WindowSettings)) {
        let window = window_parts(&mut self.ui);
        let mut settings = window.look.held_settings();
        edit(&mut settings);
        if window.apply_settings(settings) {
            self.request_frame();
        }
    }

    /// Hand `action` to the next frame's `update`: what came of something a frame asked its host
    /// for.
    pub(crate) fn answer(&mut self, action: A) {
        self.dispatcher.actions.push(action);
        self.schedule.ask();
    }

    /// Move the frame's window commands into `commands` and return whether the window outlives a
    /// close request; see `WindowOutbox::drain`.
    pub(crate) fn drain_window_output(&mut self, commands: &mut WindowCommands<A>) -> bool {
        let token = self.window().token();
        self.dispatcher.outbox.drain(token, commands)
    }

    /// Set the last frame's stamp. `Some` makes the next frame warm (skips warmup); `None` is a
    /// cold start.
    pub(crate) const fn set_prev_stamp(&mut self, stamp: FrameStamp) {
        window_parts(&mut self.ui).clock.set_prev_stamp(stamp);
    }

    /// Replace the display the next frame lays out at, as a harness shows it before the frame.
    pub(crate) const fn set_display(&mut self, display: Display) {
        window_parts(&mut self.ui).clock.set_display(display);
    }

    /// The frame's entry: move the clocks and the theme on, and classify the frame against what the
    /// retained tree was recorded under.
    fn open_frame(&mut self, spec: &FrameSpec) -> FramePlan {
        let stamp = self.stamp(spec);
        let window = window_parts(&mut self.ui);
        window.open_frame(stamp, spec.shown_again);
        let resources = &window.resources;
        self.engines.open_frame(resources);
        self.schedule.plan(PlanInput {
            clock: &window.clock,
            baseline: RecordBaseline {
                theme_epoch: window.look.theme.epoch(),
                font_epoch: ShaperParts::of(resources.text()).font_epoch(),
                effect_epoch: resources.effects().epoch(),
                icon_epoch: resources.icons().epoch(),
                content_epoch: resources.content_epoch().get(),
                device_epoch: resources.device().epoch(),
                reductions: window.look.preferences.reductions,
            },
            base: self.presenter.damage_base(),
            input_asks: window.input.asks_frame,
            close_asked: self.dispatcher.outbox.is_close_asked(),
            image_landed: self.presenter.screenshots.landed().is_some(),
        })
    }

    /// A frame that runs the app: the first frame's warmup, one or two record passes, what they ended,
    /// and the frame's sweep. A widget that vanishes in the first pass and returns in the second
    /// keeps its state, as the sweep comes after both.
    fn record_frame<T: App<Action = A>>(&mut self, app: &T) -> RecordRun {
        let UiParts { recorder, rows } = UiParts::of_mut(&mut self.ui);
        self.dispatcher
            .lend(&mut RecorderParts::of_mut(recorder).routes, rows);
        // The cascade is empty until something records. Input that came before it waits for the
        // frame after (`Input`), but for where the pointer is, which this
        // pass's cascade routes.
        if WindowParts::of(self.window()).clock.is_first_frame() {
            tracy::zone!("WindowFrames::record_pass.warmup");
            self.record_pass(app, RecordPass::Warmup);
            let recorder = RecorderParts::of_mut(&mut self.ui);
            WindowParts::of_mut(&mut recorder.window)
                .input
                .refresh_pointer_targets();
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
        let recorder = RecorderParts::of_mut(&mut self.ui);
        let relayout = recorder.asks.relayout;
        let double_layout = relayout || recorder.overlays.needs_pass();
        if double_layout {
            tracy::zone!(
                "WindowFrames::record_pass.B",
                text = if relayout {
                    "relayout"
                } else {
                    "overlay cancel"
                }
            );
            let input = &mut WindowParts::of_mut(&mut recorder.window).input;
            input.clear_edges();
            input.refresh_pointer_targets();
            self.record_pass(app, RecordPass::Second);
        }
        let UiParts { recorder, rows } = UiParts::of_mut(&mut self.ui);
        self.dispatcher
            .take(&mut RecorderParts::of_mut(recorder).routes, rows);

        let RecorderParts {
            window,
            forest,
            overlays,
            asks,
            ..
        } = RecorderParts::of_mut(&mut self.ui);
        // A modal that first recorded in pass B cancelled an overlay past the frame's last pass: the
        // next frame applies it.
        let cancelled = double_layout && overlays.needs_pass();
        let hover_moved = WindowParts::of_mut(window)
            .input
            .settle(self.dispatcher.listeners());
        let ended = self.dispatcher.end_record(window, overlays);
        let window = WindowParts::of_mut(window);
        self.engines.sweep(forest.ids.rollover());
        window.memory.sweep(&forest.ids, window.clock.pass_stamp());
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
    /// reads via [`Recorder::response_for`](palantir_core::widget::Recorder::response_for).
    fn record_pass<T: App<Action = A>>(&mut self, app: &T, pass: RecordPass) {
        let window = self.window();
        // The scale input is kept at: before any layout, the one the window opened at.
        let kept_at = window
            .arranged_scale()
            .unwrap_or_else(|| window.display().scale_factor());
        UiParts::record_pass(&mut self.ui, app, pass);
        let recorder = RecorderParts::of_mut(&mut self.ui);
        let display = recorder.window.display();
        let window = WindowParts::of_mut(&mut recorder.window);
        let input = ArrangeInput {
            forest: &recorder.forest,
            display,
            font_epoch: ShaperParts::of(window.resources.text()).font_epoch(),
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
        } = run;
        let RecorderParts { window, forest, .. } = RecorderParts::of_mut(&mut self.ui);
        let (surface, now) = (window.display().logical_rect(), window.now());
        let clear = window.theme().window_bg;
        let window = WindowParts::of_mut(window);
        // After the app ran, so a theme it set in this frame is wanted before the frame is built, and
        // a stock theme it replaced in the warmup builds nothing.
        window.want_effects();
        let baseline = FrameBaseline {
            clear,
            font_epoch: ShaperParts::of(window.resources.text()).font_epoch(),
            effect_epoch: window.resources.effects().epoch(),
            collision_overlay: !forest.ids.collisions.is_empty(),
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
        let holds_input = window.input.admit_held(self.dispatcher.listeners(), rules);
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
            content_epoch: window.resources.content_epoch().get(),
            frame_rate: window.look.preferences.frame_rate,
            policy: window.facts.loop_policy,
        });

        // A frame that only follows leads none, but where it changed an image or a GPU painter that
        // another window draws.
        let leads = match plan {
            _ if owed.content_moved => Some(FrameCause::Driven),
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
        let activity = if !same || owed.content_moved || window.input.is_held() {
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
            activity,
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::host::window_frames::presenter::finished_frame::PresentParts;
    use crate::host::window_frames::{WindowFrames, window_parts};
    use palantir_core::parts::{
        CascadeEngine, Damage, DamageEngine, FrameAsks, FrameLayout, GpuViews, LayoutEngine,
        RecordPass, RecordedFrame, RecorderParts, RenderPlan, UiParts, WindowParts,
    };
    use palantir_core::{App, ColorScheme, Rect, ThemeError, ThemeSet, Ui};
    use palantir_render::parts::{FrameScene, Frontend, RowTable};
    use std::time::Duration;

    impl<A: 'static> WindowFrames<A> {
        /// Encode and compose the last frame's scene by `plan`, under the backdrops that frame
        /// decided.
        pub(crate) fn rebuild(
            &mut self,
            frontend: &mut Frontend,
            rows: &mut RowTable,
            plan: RenderPlan,
        ) {
            let dirty = self.engines.dirty_backdrops();
            let parts = PresentParts::new(&mut self.ui, dirty);
            self.presenter.encode(frontend, rows, parts.frame, plan);
        }

        /// Load `theme` and hold it for `scheme`.
        pub fn set_scheme_theme(
            &mut self,
            scheme: ColorScheme,
            theme: impl Into<ThemeSet>,
        ) -> Result<(), ThemeError> {
            let theme = self.ui.assets().load_theme(theme)?;
            self.edit_settings(|settings| *settings.theme_mut(scheme) = theme);
            Ok(())
        }

        pub const fn ui(&self) -> &Ui<A> {
            &self.ui
        }

        pub const fn ui_mut(&mut self) -> &mut Ui<A> {
            &mut self.ui
        }

        pub const fn layout_mut(&mut self) -> &mut LayoutEngine {
            &mut self.engines.layout
        }

        pub const fn damage(&self) -> &DamageEngine {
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
                for backdrop in FrameScene::of(&self.ui).backdrops() {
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
        pub fn run_layout(&mut self, surface: Rect, out: &mut FrameLayout) {
            self.engines
                .layout
                .run(&RecorderParts::of(&self.ui).forest, surface, out);
        }

        /// Close the input frame as the end of a frame does and return whether input owes another;
        /// for a caller streaming input with no frame recorded between.
        pub fn end_input_frame(&mut self) -> bool {
            let window = window_parts(&mut self.ui);
            let listeners = self.dispatcher.listeners();
            let hover_moved = window.input.settle(listeners);
            let rules = window.press_rules();
            window.input.admit_held(listeners, rules) || hover_moved
        }

        /// One record pass of `app` alone, its hashes finalized: no layout, cascade, damage or
        /// frame sweep, so a bench times record apart from the stages after it.
        pub fn record_alone<T: App<Action = A>>(&mut self, app: &T) {
            let UiParts { recorder, rows } = UiParts::of_mut(&mut self.ui);
            self.dispatcher
                .lend(&mut RecorderParts::of_mut(recorder).routes, rows);
            UiParts::record_pass(&mut self.ui, app, RecordPass::First);
            let UiParts { recorder, rows } = UiParts::of_mut(&mut self.ui);
            self.dispatcher
                .take(&mut RecorderParts::of_mut(recorder).routes, rows);
            RecorderParts::of_mut(&mut self.ui).asks = FrameAsks::default();
        }

        /// Leave a skipped frame unrecorded, as a host does.
        pub const fn trust_skips(&mut self) {
            self.verify_skips = false;
        }

        /// Have a paint animation's step due at `at`.
        pub const fn step_at(&mut self, at: Duration) {
            self.schedule.set_step(Some(at));
        }

        /// Every `GpuView` this window records.
        pub const fn gpu_views(&self) -> &GpuViews {
            &WindowParts::of(self.window()).memory.gpu_views
        }

        pub const fn layout(&self) -> &LayoutEngine {
            &self.engines.layout
        }

        pub const fn cascade(&self) -> &CascadeEngine {
            &self.engines.cascade
        }

        pub const fn damage_mut(&mut self) -> &mut DamageEngine {
            &mut self.engines.damage
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::host::window_frames::WindowFrames;
    use palantir_render::parts::RenderOwnerId;

    impl<A: 'static> WindowFrames<A> {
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
    }
}
