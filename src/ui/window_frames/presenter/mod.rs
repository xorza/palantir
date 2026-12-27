//! How a window's built frame reaches its target: the host's facts about the target, the present
//! decision, and the GPU half. [`Frontend`] holds the CPU scratch and `WgpuBackend` the GPU
//! resources every window shares, so N windows share one renderer without sharing frame-local
//! geometry.

pub(crate) mod build_ctx;
pub(crate) mod built_frame;
pub(crate) mod overlay_marks;
pub(crate) mod present_facts;
pub(crate) mod present_strategy;

use crate::common::tracy;
use crate::damage::{Damage, DamageBase};
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::frame::submission::{FrameOverlay, Route, Submission};
use crate::gpu::pipeline::quad_pipeline::cutout_plan::Census;
use crate::gpu::render_owner_id::RenderOwnerId;
use crate::gpu::surface::present_damage::PresentDamage;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::gpu::wgpu_backend::render_stream::RenderStream;
use crate::renderer::backdrop_captures::{BackdropCaptures, BackdropDamage, Settled};
use crate::renderer::frontend::{BuildPlan, Frontend};
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_plan::RenderPlan;
use crate::renderer::repaint_scissors::RepaintScissors;
use crate::renderer::row_table::RowTable;
use crate::ui::app::App;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::RecordedFrame;
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_frames::frame_spec::FrameSpec;
use crate::ui::window_frames::presenter::build_ctx::BuildCtx;
use crate::ui::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame, Fitted, PaintJob};
use crate::ui::window_frames::presenter::present_facts::{
    Escalation, PaintPath, PresentFacts, promote_share,
};
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use std::mem;

impl<A> WindowFrames<A> {
    /// The owner the window's frames render as.
    pub(crate) const fn render_owner(&self) -> RenderOwnerId {
        self.stream.owner()
    }

    /// Draw through `stream`, the window's on a device the host attached, at startup and after a
    /// loss alike. What the window kept on an earlier device is gone with it: the backdrop ledger
    /// starts over, the target's contents read invalid, and each screenshot on its way back goes
    /// back to the asks, ahead of those queued since.
    pub(crate) fn attach(&mut self, stream: RenderStream) {
        debug_assert_eq!(
            stream.owner(),
            self.stream.owner(),
            "a window keeps its owner"
        );
        self.stream = stream;
        self.backdrop_captures = BackdropCaptures::default();
        self.invalidate_target_contents();
        self.ui.recorder.window.host.screenshots.requeue_pending();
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
        self.stream.purge();
    }

    /// The stamp of the frame `spec` describes, as [`Self::record`] runs it.
    ///
    /// The one place the user scale and the host's pixel snapping reach a frame; the scale is
    /// the last record's, which this frame's may move.
    pub(crate) fn stamp(&self, spec: &FrameSpec) -> FrameStamp {
        let display = Display {
            physical: spec.target.physical,
            system_scale: spec.system_scale,
            user_scale: self.ui.recorder.window.settings.user_scale,
            pixel_snap: self.ui.recorder.window.resources.settings().pixel_snap(),
            refresh_millihertz: spec.refresh_millihertz,
        };
        FrameStamp::new(display, spec.now)
    }

    pub(crate) const fn has_pending_screenshots(&self) -> bool {
        self.ui.recorder.window.host.screenshots.has_pending()
    }

    /// Whether the device's copy of every screenshot owed has landed, or failed, so the next frame
    /// hands the oldest over.
    pub(crate) fn screenshots_landed(&self) -> bool {
        self.ui.recorder.window.host.screenshots.all_landed()
    }

    /// Declare the target of the frame `spec` describes. A change invalidates retained pixels and
    /// the damage baseline.
    fn note_target(&mut self, spec: &FrameSpec) {
        let key = spec.target;
        if self.target != Some(key) {
            self.target = Some(key);
            self.invalidate_target_contents();
        }
    }

    /// Declare the target's contents gone. Every swapchain rebuild owes this:
    /// [`Self::note_target`] makes it when the key moves, the winit host when its swapchain
    /// rebuilds at the same key.
    pub(crate) const fn invalidate_target_contents(&mut self) {
        self.damage_base = DamageBase::Discarded;
        self.stream.invalidate();
    }

    /// The stage every host runs: the app's lifecycle under the display minted from `spec`, record
    /// through damage. The host picks what follows: [`Self::build_paint`] for a frame that paints,
    /// else [`Self::finish_unpainted`], as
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
        self.note_target(&spec);
        let stamp = self.stamp(&spec);
        self.frame(stamp, app)
    }

    /// Close a frame that paints nothing, as a host with no device runs. It keeps the damage
    /// baseline, as no target exists to lose it, and drops the screenshots asked in it; no image
    /// lands for them.
    pub(crate) fn finish_unpainted(&mut self) {
        self.ui.recorder.window.host.screenshots.drop_asks();
        self.damage_base = DamageBase::Prev;
    }

    /// Build the draw list of `plan` under the backdrops it captures, its gradients in `rows`, as a
    /// painted frame builds it, for no target. A partial frame whose captures overflow its
    /// scissors builds whole.
    pub(crate) fn compose(
        &mut self,
        frontend: &mut Frontend,
        rows: &mut RowTable,
        plan: RenderPlan,
    ) {
        let mut plan = plan;
        if self.decide_backdrops(plan) == Settled::Overflow {
            plan = plan.to_full();
            self.decide_backdrops(plan);
        }
        self.build(frontend, rows, plan);
        self.backdrop_captures.settle(frontend.buffer());
    }

    /// Drop from the backdrop ledger the results the shared backdrop atlas evicted from this
    /// window's backdrops, so its next frame captures them again.
    pub(crate) fn forget_evicted_backdrops(&mut self, backend: &mut WgpuBackend) {
        let ledger = &mut self.backdrop_captures;
        backend.drain_evicted_backdrops(self.stream.owner(), |key| ledger.forget(key));
    }

    /// Hand the next frame the oldest screenshot the device has finished, or none; the image is
    /// an edge of exactly that frame.
    pub(crate) fn deliver_screenshot(&mut self, gpu: &Gpu) {
        let landed = self.ui.recorder.window.host.screenshots.take_landed(gpu);
        if landed.is_some() {
            self.ui.recorder.window.frame_runtime.request_repaint();
        }
        self.ui.recorder.window.host.window_frame.screenshot = landed.map(Box::new);
    }

    /// Decide how the frame `recorded` reaches its target, and build its draw list. Seals the
    /// [`BuiltFrame`], `None` where the target holds the last frame and nothing changed; a promoted
    /// or resynced Partial builds a Full list, and the report says so.
    pub(crate) fn build_paint<'f>(
        &mut self,
        ctx: BuildCtx<'f, '_>,
        mut recorded: RecordedFrame,
    ) -> CpuFrame<'f> {
        tracy::zone!();
        #[cfg(feature = "internals")]
        self.apply_forced(&mut recorded);
        let capturing = self.ui.recorder.window.host.screenshots.is_capturing();
        if capturing {
            recorded.plan = Some(recorded.plan.map_or_else(
                || RenderPlan {
                    clear: self.ui.theme().window_bg,
                    damage: Damage::Full,
                },
                RenderPlan::to_full,
            ));
        }
        let built = if let Some(plan) = recorded.plan {
            let facts = PresentFacts {
                strategy: self.strategy,
                capturing,
                backbuffer_fresh: self.stream.is_backbuffer_fresh(),
            };
            let path = facts.path(plan, || {
                let scene = self.ui.frame_scene();
                promote_share(
                    scene.visible_row_count(),
                    scene.backdrop_share(),
                    scene.stamp.display.physical,
                )
            });
            let job = self.build_painted(ctx, path, facts);
            recorded.plan = Some(job.fitted.path.plan);
            Some(BuiltFrame::Paint(job))
        } else if self.strategy == PresentStrategy::BackbufferCopy {
            Some(BuiltFrame::CopyBackbuffer)
        } else {
            debug_assert_eq!(
                self.damage_base,
                DamageBase::Prev,
                "a discarded base paints whole, so a frame with nothing to draw holds the last"
            );
            None
        };
        if built.is_some() {
            self.damage_base = DamageBase::Discarded;
        }
        // In the report, as an offscreen caller has no other sign that the window owes a frame.
        if self.ui.recorder.window.host.screenshots.owes_frame() {
            recorded.asked = Some(FrameCause::Driven);
        }
        CpuFrame { recorded, built }
    }

    /// Build the frame `first` paints: as it says when it can, else whole.
    fn build_painted<'f>(
        &mut self,
        mut ctx: BuildCtx<'f, '_>,
        first: PaintPath,
        facts: PresentFacts,
    ) -> PaintJob<'f> {
        ctx.placing.pool.advance_to(ctx.frame);
        let mut fitted = if matches!(first.plan.damage, Damage::Full) {
            self.build_whole(&mut ctx, first.plan);
            Fitted::whole(first)
        } else {
            match self.try_partial(&mut ctx, first, facts) {
                Ok(fitted) => fitted,
                Err(escalation) => {
                    let whole = first.plan.to_full();
                    self.build_whole(&mut ctx, whole);
                    Fitted::whole(facts.whole_path(whole, escalation))
                }
            }
        };
        self.backdrop_captures.settle(ctx.frontend.buffer());
        fitted.path = self.capture_path(fitted.path, ctx.frontend.buffer());
        debug_assert!(
            matches!(
                (fitted.path.plan.damage, &fitted.scissors),
                (Damage::Full, RepaintScissors::Full)
                    | (Damage::Partial(_), RepaintScissors::Partial(_))
            ),
            "the scissors are fitted to the frame's plan"
        );
        PaintJob {
            fitted,
            frontend: ctx.frontend,
        }
    }

    /// Build the partial frame `path` paints, through the backbuffer if the target cannot keep its
    /// pixels. Each refusal is one way, so a frame runs this once and then [`Self::build_whole`],
    /// which cannot refuse.
    fn try_partial(
        &mut self,
        ctx: &mut BuildCtx<'_, '_>,
        path: PaintPath,
        facts: PresentFacts,
    ) -> Result<Fitted, Escalation> {
        let plan = path.plan;
        // More backdrops capture than the repaint holds scissors for.
        if self.decide_backdrops(plan) == Settled::Overflow {
            return Err(Escalation::ByStrategy);
        }
        let path = if self.loses_kept_pixels(path.route) {
            if !facts.backbuffer_fresh {
                return Err(Escalation::ThroughBackbuffer);
            }
            PaintPath::through_backbuffer(plan)
        } else {
            path
        };
        // The disjoint scissors outgrow their cap.
        let display = self.ui.frame_scene().stamp.display;
        let Some(scissors) = RepaintScissors::new(
            plan.damage,
            &display,
            self.backdrop_captures.capture_footprints(),
        ) else {
            return Err(Escalation::ByStrategy);
        };
        self.build(ctx.frontend, ctx.placing.pool.rows_mut(), plan);
        // The pixels this partial frame keeps show a cutout form the frame no longer picks. The
        // one refusal after a build, as the census reads what the frame draws.
        let census = self
            .stream
            .plan_cutouts(ctx.frontend.buffer(), &scissors, &mut ctx.placing);
        if census != Census::Cur {
            return Err(Escalation::ByStrategy);
        }
        Ok(Fitted { path, scissors })
    }

    /// Build the whole frame `plan` paints. A whole frame captures every backdrop and keeps no
    /// pixel, so nothing can refuse it.
    fn build_whole(&mut self, ctx: &mut BuildCtx<'_, '_>, plan: RenderPlan) {
        debug_assert!(matches!(plan.damage, Damage::Full));
        let settled = self.decide_backdrops(plan);
        debug_assert_eq!(
            settled,
            Settled::Fits,
            "a whole frame has no scissors to fit"
        );
        self.build(ctx.frontend, ctx.placing.pool.rows_mut(), plan);
        let census = self.stream.plan_cutouts(
            ctx.frontend.buffer(),
            &RepaintScissors::Full,
            &mut ctx.placing,
        );
        debug_assert_eq!(census, Census::Cur, "a full repaint keeps no pixel");
    }

    /// The ledger's tickets for a frame painted by `plan`.
    fn decide_backdrops(&mut self, plan: RenderPlan) -> Settled {
        let scene = self.ui.frame_scene();
        self.backdrop_captures.decide(
            scene.backdrops(),
            scene.stamp.display,
            BackdropDamage::of(plan, self.damage.dirty_backdrops()),
        )
    }

    /// Encode and compose the frame `plan` paints, under the ledger's tickets, its gradients in
    /// `rows`.
    fn build(&self, frontend: &mut Frontend, rows: &mut RowTable, plan: RenderPlan) {
        frontend.build(
            self.ui.frame_scene(),
            BuildPlan {
                render: plan,
                backdrops: self.backdrop_captures.tickets(),
                rows,
            },
        );
    }

    /// Whether a partial frame on `route` cannot paint in the target it keeps its pixels in: only a
    /// retained target paints a partial frame direct, and it cannot when it holds the last frame's
    /// damage outline, or a backdrop may capture from a target that gives no copy. Decided from
    /// the tickets before the frame builds, as the partial draw list culls what a whole frame
    /// would paint.
    fn loses_kept_pixels(&self, route: Route) -> bool {
        let gives_copy = self.target.is_some_and(|target| target.gives_copy);
        route == Route::Direct
            && (self.target_marks.outlined || (!gives_copy && self.backdrop_captures.may_capture()))
    }

    /// `path` for a frame whose backdrops capture as `buffer` says: a direct whole frame paints
    /// through the backbuffer when its captures cannot copy out of the target, or would copy more
    /// than the surface holds, where its blurs read the backbuffer and the copy onto the target
    /// moves the surface once. A direct partial frame keeps its pixels in the target alone, so its
    /// captures copy out of it ([`Self::loses_kept_pixels`]).
    fn capture_path(&self, path: PaintPath, buffer: &RenderBuffer) -> PaintPath {
        let captured = buffer.captured_area();
        if path.route != Route::Direct || captured == 0 {
            return path;
        }
        let target = self
            .target
            .expect("a frame that captures has noted its target");
        if matches!(path.plan.damage, Damage::Partial(_)) {
            debug_assert!(
                target.gives_copy,
                "a partial frame's captures copy out of it"
            );
            return path;
        }
        let surface = u64::from(target.physical.x) * u64::from(target.physical.y);
        if !target.gives_copy || captured >= surface {
            PaintPath::through_backbuffer(path.plan)
        } else {
            path
        }
    }

    /// Give back what `backend` keeps for this window, as it closes on that device.
    pub(crate) fn retire(&mut self, backend: &mut WgpuBackend) {
        backend.retire_stream(&mut self.stream);
    }

    /// The GPU half: draw `built` into `target`, and answer what it changed there. The target then
    /// holds this frame, so the next frame's damage diffs against it.
    pub(crate) fn submit(
        &mut self,
        backend: &mut WgpuBackend,
        target: RenderTarget<'_>,
        built: BuiltFrame<'_>,
    ) -> PresentDamage {
        tracy::zone!();
        let size = target.size();
        let display_physical = self.ui.display().physical;
        debug_assert!(
            size == display_physical,
            "submit: target size {}x{} doesn't match the display physical \
             size ({}x{}) that `record` ran against — scissor / viewport math \
             would be off. Update `Display.physical` on resize before the next \
             `record`.",
            size.x,
            size.y,
            display_physical.x,
            display_physical.y,
        );
        debug_assert!(
            self.target
                .is_some_and(|key| key.physical == size && key.format == target.format()),
            "submit: target ({}x{}, {:?}) differs from the one \
             `note_target` declared ({:?}), so the retained backbuffer / damage \
             baseline were never invalidated for it",
            size.x,
            size.y,
            target.format(),
            self.target,
        );
        let damage = match built {
            BuiltFrame::CopyBackbuffer => {
                // Nothing to draw implies the previous frame painted at this size and format, so
                // the backbuffer exists and matches.
                backend.copy_backbuffer_to_surface(&self.stream, target);
                self.target_marks.outlined = false;
                PresentDamage::Whole
            }
            BuiltFrame::Paint(job) => self.submit_paint(backend, target, job),
        };
        self.damage_base = DamageBase::Prev;
        damage
    }

    /// Paint `job` into `target`, take each screenshot the frame owes from it, and answer what it
    /// changed.
    fn submit_paint(
        &mut self,
        backend: &mut WgpuBackend,
        target: RenderTarget<'_>,
        job: PaintJob<'_>,
    ) -> PresentDamage {
        let PaintJob {
            fitted:
                Fitted {
                    path: PaintPath { route, plan },
                    scissors,
                },
            frontend,
        } = job;
        debug_assert!(
            route != Route::Direct || frontend.buffer().captured_area() == 0 || target.gives_copy(),
            "a direct frame's captures copy out of the target"
        );
        debug_assert!(
            self.strategy == PresentStrategy::Retained
                || route != Route::Direct
                || matches!(plan.damage, Damage::Full),
            "a direct partial frame loads the target, which only a retained one keeps: a \
             swapchain image holds nothing at acquire"
        );
        let buffer = frontend.buffer();
        let debug_overlay = self.ui.recorder.window.settings.debug_overlay;
        let was_outlined = mem::replace(&mut self.target_marks.outlined, debug_overlay.damage_rect);
        self.target_marks.dimmed = matches!(plan.damage, Damage::Partial(_))
            && (self.target_marks.dimmed || debug_overlay.dim_undamaged);
        let overlay = FrameOverlay {
            dim_undamaged: debug_overlay.dim_undamaged,
            damage: debug_overlay.damage_rect.then_some(plan.damage),
        };
        backend.submit(
            &mut self.stream,
            target,
            Submission {
                stats: &mut self.ui.recorder.window.host.gpu_pass_stats,
                store: &self.ui.recorder.forest.record_store,
                effects: self.ui.recorder.window.resources.effects(),
                buffer,
                gpu_views: &self.ui.recorder.window.memory.gpu_views,
                clear: buffer.frame_clear(plan.clear),
                scissors: &scissors,
                route,
                overlay,
            },
        );
        debug_assert!(
            route == Route::ViaBackbuffer
                || !self.ui.recorder.window.host.screenshots.is_capturing(),
            "a frame with a screenshot request paints through the backbuffer"
        );
        let display = self.ui.display();
        self.ui
            .recorder
            .window
            .host
            .screenshots
            .capture_all(backend, &self.stream, display);
        PresentDamage::of(&scissors, overlay, was_outlined)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::Damage;
    use crate::primitives::geometry::rect::Rect;
    use crate::renderer::render_plan::RenderPlan;
    use crate::ui::frame_report::RecordedFrame;
    use crate::ui::window_frames::WindowFrames;

    /// What the next frame paints in place of its own damage.
    #[derive(Debug, Default)]
    pub(crate) struct ForcedFrame {
        damage: Option<Damage>,
        /// What the frame's content changed, which leaves each backdrop whose footprint it touches
        /// stale. Apart from `damage`, whose rects may have merged past an untouched backdrop.
        changed: Vec<Rect>,
    }

    impl<A> WindowFrames<A> {
        /// Have the next frame that paints paint `damage` over a change of `changed`, past the
        /// damage engine's answer and the present path's promotion, so a bench can time a decision
        /// production would not make.
        pub(crate) fn force_next_frame(&mut self, damage: Damage, changed: &[Rect]) {
            self.forced.damage = Some(damage);
            self.forced.changed.clear();
            self.forced.changed.extend_from_slice(changed);
        }

        /// Put the forced decision in `recorded`'s plan, and mark the backdrops its change left
        /// stale.
        pub(crate) fn apply_forced(&mut self, recorded: &mut RecordedFrame) {
            let Some(damage) = self.forced.damage.take() else {
                return;
            };
            recorded.plan = Some(RenderPlan {
                clear: self.ui.theme().window_bg,
                damage,
            });
            // A whole frame captures every backdrop and reports none stale.
            if matches!(damage, Damage::Full) {
                return;
            }
            for backdrop in self.ui.frame_scene().backdrops() {
                if self
                    .forced
                    .changed
                    .iter()
                    .any(|rect| rect.intersects(backdrop.footprint))
                {
                    self.damage.force_stale_backdrop(backdrop.key);
                }
            }
        }

        /// Shade every shadow corner instead of baking tables: the visual suite's reference.
        pub(crate) fn disable_cutout_tables(&mut self) {
            self.stream.disable_cutout_tables();
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::damage::DamageBase;
    use crate::ui::window_frames::WindowFrames;

    impl<A> WindowFrames<A> {
        /// Whether the target holds this window's last output; read by offscreen tests.
        pub(crate) const fn output_valid(&self) -> bool {
            matches!(self.damage_base, DamageBase::Prev)
        }

        /// Whether a partial frame of this window painted a damage canvas.
        pub(crate) const fn holds_canvas(&self) -> bool {
            self.stream.holds_canvas()
        }
    }
}

#[cfg(test)]
mod tests;
