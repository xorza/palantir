//! [`Presenter`]: how a window's finished frame reaches its target. [`Frontend`] holds the CPU
//! scratch and [`WgpuBackend`] the GPU resources every window shares, so N windows share one
//! renderer without sharing frame-local geometry.

mod build_ctx;
pub(crate) mod built_frame;
pub(crate) mod finished_frame;
mod overlay_marks;
pub(crate) mod paint_ctx;
pub(crate) mod present_facts;
pub(crate) mod present_strategy;

use std::mem;

use crate::common::tracy;
use crate::damage::{Damage, DamageBase};
use crate::diagnostics::DebugOverlayConfig;
use crate::effect::effect_registry::EffectRegistry;
use crate::gpu::frame::submission::{FrameOverlay, Route, Submission};
use crate::gpu::pipeline::quad_pipeline::cutout_plan::Census;
use crate::gpu::render_owner_id::RenderOwnerId;
use crate::gpu::surface::present_damage::PresentDamage;
use crate::gpu::surface::render_target::RenderTarget;
use crate::gpu::texel::TargetFormat;
use crate::gpu::wgpu_backend::WgpuBackend;
use crate::gpu::wgpu_backend::render_stream::RenderStream;
use crate::renderer::backdrop_captures::{BackdropCaptures, BackdropDamage, Settled};
use crate::renderer::frontend::{BuildPlan, Frontend};
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::render_plan::RenderPlan;
use crate::renderer::repaint_scissors::RepaintScissors;
use crate::renderer::row_table::RowTable;
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::RecordedFrame;
use crate::ui::window_frames::frame_spec::TargetKey;
use crate::ui::window_frames::presenter::build_ctx::BuildCtx;
use crate::ui::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame, Fitted, PaintJob};
use crate::ui::window_frames::presenter::finished_frame::{FinishedFrame, PresentParts};
use crate::ui::window_frames::presenter::overlay_marks::OverlayMarks;
use crate::ui::window_frames::presenter::paint_ctx::PaintCtx;
use crate::ui::window_frames::presenter::present_facts::{
    Escalation, PaintPath, PresentFacts, promote_share,
};
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use crate::ui::window_frames::screenshot_lane::ScreenshotLane;

/// Takes a finished frame to its target, and keeps what the next one builds on there. It reads a
/// frame through [`FinishedFrame`] alone, so it changes nothing of the window.
#[derive(Debug)]
pub(super) struct Presenter {
    /// What the window's frames keep on the device.
    stream: RenderStream,
    /// What the next frame's damage diffs against: the last frame, once it completed its
    /// presentation. Discarded while a paint/copy is pending or after target invalidation.
    damage_base: DamageBase,
    /// The target the last [`Self::note_target`] saw.
    target: Option<TargetKey>,
    strategy: PresentStrategy,
    /// The debug marks a frame that keeps the window's pixels would keep too.
    target_marks: OverlayMarks,
    /// The captures this window's backdrops hold, which decide what a frame captures again.
    backdrop_captures: BackdropCaptures,
    pub(super) screenshots: ScreenshotLane,
    /// What the next frame paints in place of its own damage, for a bench that measures a decision.
    #[cfg(feature = "internals")]
    pub(super) forced: internals::ForcedFrame,
}

impl Presenter {
    /// On a detached stream, until a host [attaches](Self::attach) its device's.
    pub(super) fn new(owner: RenderOwnerId, strategy: PresentStrategy) -> Self {
        Self {
            stream: RenderStream::detached(owner),
            damage_base: DamageBase::Discarded,
            target: None,
            strategy,
            target_marks: OverlayMarks::default(),
            backdrop_captures: BackdropCaptures::default(),
            screenshots: ScreenshotLane::default(),
            #[cfg(feature = "internals")]
            forced: internals::ForcedFrame::default(),
        }
    }

    /// Draw on `backend`'s device from now on, at startup and after a loss alike. What the window
    /// kept on an earlier device is gone with it: the backdrop ledger starts over, the target's
    /// contents read invalid, and each screenshot on its way back goes back to the asks, ahead of
    /// those queued since.
    pub(super) fn attach(&mut self, backend: &WgpuBackend) {
        self.stream = backend.open_stream(self.stream.owner());
        self.backdrop_captures = BackdropCaptures::default();
        self.invalidate_target_contents();
        self.screenshots.requeue_pending();
    }

    /// Give back what `backend` keeps for this window, as it closes on that device.
    #[cfg_attr(
        all(not(feature = "winit"), not(test)),
        expect(
            dead_code,
            reason = "only the windowed host closes a window while it runs, and the tests"
        )
    )]
    pub(super) fn retire(&mut self, backend: &mut WgpuBackend) {
        backend.retire_stream(&mut self.stream);
    }

    /// Give back what the window's render stream holds and no coming frame reads.
    #[cfg_attr(
        not(feature = "winit"),
        expect(
            dead_code,
            reason = "not `cfg`: the winit host is only the current caller, and an embedding host needs this entry point too"
        )
    )]
    pub(super) fn purge(&mut self) {
        self.stream.purge();
    }

    /// Declare the target of the frame to come. A change invalidates retained pixels and the damage
    /// baseline.
    pub(super) fn note_target(&mut self, key: TargetKey) {
        if self.target != Some(key) {
            self.target = Some(key);
            self.invalidate_target_contents();
        }
    }

    /// What the next damage diffs against.
    pub(super) const fn damage_base(&self) -> DamageBase {
        self.damage_base
    }

    /// Whether the target holds debug marks that `debug` no longer shows, which only a whole
    /// repaint wipes.
    pub(super) const fn marks_outlive(&self, debug: DebugOverlayConfig) -> bool {
        self.target_marks.outlives(debug)
    }

    /// Declare the target's contents gone. Every swapchain rebuild owes this:
    /// [`Self::note_target`] makes it when the key moves, the winit host when its swapchain
    /// rebuilds at the same key.
    pub(super) const fn invalidate_target_contents(&mut self) {
        self.damage_base = DamageBase::Discarded;
        self.stream.invalidate();
    }

    /// Close a frame that paints nothing, as a host with no device runs. It keeps the damage
    /// baseline, as no target exists to lose it, and drops the screenshots asked in it; no image
    /// lands for them.
    pub(super) fn finish_unpainted(&mut self) {
        self.screenshots.drop_asks();
        self.damage_base = DamageBase::Prev;
    }

    /// Build the draw list of `plan` under the backdrops it captures, its gradients in `rows`, as a
    /// painted frame builds it, for no target. A partial frame whose captures overflow its
    /// scissors builds whole.
    pub(super) fn compose(
        &mut self,
        frontend: &mut Frontend,
        rows: &mut RowTable,
        frame: FinishedFrame<'_>,
        plan: RenderPlan,
    ) {
        let mut plan = plan;
        if self.decide_backdrops(frame, plan) == Settled::Overflow {
            plan = plan.to_full();
            self.decide_backdrops(frame, plan);
        }
        self.encode(frontend, rows, frame, plan);
        self.backdrop_captures.settle(frontend.buffer());
    }

    /// Ready the device ahead of a frame that paints: build the pipelines of its target's `format`,
    /// land the oldest screenshot the device finished, which is an edge of exactly this frame, and
    /// drop from the backdrop ledger what the shared atlas evicted, so the frame captures it again.
    pub(super) fn open(
        &mut self,
        backend: &mut WgpuBackend,
        format: TargetFormat,
        effects: &EffectRegistry,
    ) {
        backend.prepare_format(format, effects);
        self.screenshots.land(backend.gpu());
        let ledger = &mut self.backdrop_captures;
        backend.drain_evicted_backdrops(self.stream.owner(), |key| ledger.forget(key));
    }

    /// Decide how the frame `recorded` reaches its target, and build its draw list. Seals the
    /// [`BuiltFrame`], `None` where the target holds the last frame and nothing changed; a promoted
    /// or resynced Partial builds a Full list, and the report says so.
    pub(super) fn build<'f>(
        &mut self,
        ctx: PaintCtx<'f, '_>,
        frame: FinishedFrame<'_>,
        recorded: RecordedFrame,
    ) -> CpuFrame<'f> {
        let PaintCtx { frontend, backend } = ctx;
        let display_frame = backend.next_frame(self.stream.owner());
        let ctx = BuildCtx {
            frontend,
            placing: backend.cutout_placing(),
            display_frame,
        };
        self.build_in(ctx, frame, recorded)
    }

    fn build_in<'f>(
        &mut self,
        ctx: BuildCtx<'f, '_>,
        frame: FinishedFrame<'_>,
        mut recorded: RecordedFrame,
    ) -> CpuFrame<'f> {
        tracy::zone!();
        let capturing = self.screenshots.is_capturing();
        if capturing {
            recorded.plan = Some(RenderPlan {
                clear: frame.clear,
                damage: Damage::Full,
            });
        }
        let built = if let Some(plan) = recorded.plan {
            let facts = PresentFacts {
                strategy: self.strategy,
                capturing,
                backbuffer_fresh: self.stream.is_backbuffer_fresh(),
            };
            let path = facts.path(plan, || {
                let scene = frame.scene;
                promote_share(
                    scene.visible_row_count(),
                    scene.backdrop_share(),
                    scene.stamp.display.physical,
                )
            });
            let job = self.build_painted(ctx, frame, path, facts);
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
        if self.screenshots.owes_frame() {
            recorded.asked = Some(FrameCause::Driven);
        }
        CpuFrame { recorded, built }
    }

    /// Build the frame `first` paints: as it says when it can, else whole.
    fn build_painted<'f>(
        &mut self,
        mut ctx: BuildCtx<'f, '_>,
        frame: FinishedFrame<'_>,
        first: PaintPath,
        facts: PresentFacts,
    ) -> PaintJob<'f> {
        ctx.placing.pool.advance_to(ctx.display_frame);
        let mut fitted = if matches!(first.plan.damage, Damage::Full) {
            self.build_whole(&mut ctx, frame, first.plan);
            Fitted::whole(first)
        } else {
            match self.try_partial(&mut ctx, frame, first, facts) {
                Ok(fitted) => fitted,
                Err(escalation) => {
                    let whole = first.plan.to_full();
                    self.build_whole(&mut ctx, frame, whole);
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
        frame: FinishedFrame<'_>,
        path: PaintPath,
        facts: PresentFacts,
    ) -> Result<Fitted, Escalation> {
        let plan = path.plan;
        // More backdrops capture than the repaint holds scissors for.
        if self.decide_backdrops(frame, plan) == Settled::Overflow {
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
        let display = frame.scene.stamp.display;
        let Some(scissors) = RepaintScissors::new(
            plan.damage,
            &display,
            self.backdrop_captures.capture_footprints(),
        ) else {
            return Err(Escalation::ByStrategy);
        };
        self.encode(ctx.frontend, ctx.placing.pool.rows_mut(), frame, plan);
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
    fn build_whole(
        &mut self,
        ctx: &mut BuildCtx<'_, '_>,
        frame: FinishedFrame<'_>,
        plan: RenderPlan,
    ) {
        debug_assert!(matches!(plan.damage, Damage::Full));
        let settled = self.decide_backdrops(frame, plan);
        debug_assert_eq!(
            settled,
            Settled::Fits,
            "a whole frame has no scissors to fit"
        );
        self.encode(ctx.frontend, ctx.placing.pool.rows_mut(), frame, plan);
        let census = self.stream.plan_cutouts(
            ctx.frontend.buffer(),
            &RepaintScissors::Full,
            &mut ctx.placing,
        );
        debug_assert_eq!(census, Census::Cur, "a full repaint keeps no pixel");
    }

    /// The ledger's tickets for a frame painted by `plan`.
    fn decide_backdrops(&mut self, frame: FinishedFrame<'_>, plan: RenderPlan) -> Settled {
        self.backdrop_captures.decide(
            frame.scene.backdrops(),
            frame.scene.stamp.display,
            BackdropDamage::of(plan, frame.dirty),
        )
    }

    /// Encode and compose the frame `plan` paints, under the ledger's tickets, its gradients in
    /// `rows`.
    fn encode(
        &self,
        frontend: &mut Frontend,
        rows: &mut RowTable,
        frame: FinishedFrame<'_>,
        plan: RenderPlan,
    ) {
        frontend.build(
            frame.scene,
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

    /// The GPU half: draw `built` into `target`, and answer what it changed there. The target then
    /// holds this frame, so the next frame's damage diffs against it.
    pub(super) fn submit(
        &mut self,
        backend: &mut WgpuBackend,
        target: RenderTarget<'_>,
        built: BuiltFrame<'_>,
        parts: PresentParts<'_>,
    ) -> PresentDamage {
        tracy::zone!();
        let size = target.size();
        let display_physical = parts.frame.scene.stamp.display.physical;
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
            BuiltFrame::Paint(job) => self.submit_paint(backend, target, job, parts),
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
        parts: PresentParts<'_>,
    ) -> PresentDamage {
        let PresentParts { frame, stats } = parts;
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
        let debug = frame.debug;
        let was_outlined = mem::replace(&mut self.target_marks.outlined, debug.damage_rect);
        self.target_marks.dimmed = matches!(plan.damage, Damage::Partial(_))
            && (self.target_marks.dimmed || debug.dim_undamaged);
        let overlay = FrameOverlay {
            dim_undamaged: debug.dim_undamaged,
            damage: debug.damage_rect.then_some(plan.damage),
        };
        backend.submit(
            &mut self.stream,
            target,
            Submission {
                stats,
                store: &frame.scene.forest.record_store,
                effects: frame.effects,
                buffer,
                gpu_views: frame.gpu_views,
                clear: buffer.frame_clear(plan.clear),
                scissors: &scissors,
                route,
                overlay,
            },
        );
        debug_assert!(
            route == Route::ViaBackbuffer || !self.screenshots.is_capturing(),
            "a frame with a screenshot request paints through the backbuffer"
        );
        self.screenshots
            .capture_all(backend, &self.stream, frame.scene.stamp.display);
        PresentDamage::of(&scissors, overlay, was_outlined)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::damage::Damage;
    use crate::primitives::geometry::rect::Rect;
    use crate::ui::window_frames::presenter::Presenter;

    /// What the next frame paints in place of its own damage.
    #[derive(Debug, Default)]
    pub(crate) struct ForcedFrame {
        damage: Option<Damage>,
        /// What the frame's content changed, which leaves each backdrop whose footprint it touches
        /// stale. Apart from `damage`, whose rects may have merged past an untouched backdrop.
        changed: Vec<Rect>,
    }

    impl ForcedFrame {
        /// Paint `damage` over a change of `changed` next.
        pub(crate) fn set(&mut self, damage: Damage, changed: &[Rect]) {
            self.damage = Some(damage);
            self.changed.clear();
            self.changed.extend_from_slice(changed);
        }

        /// The damage forced, once.
        pub(crate) const fn take(&mut self) -> Option<Damage> {
            self.damage.take()
        }

        /// Whether what the frame's content changed touches `footprint`.
        pub(crate) fn touches(&self, footprint: Rect) -> bool {
            self.changed.iter().any(|rect| rect.intersects(footprint))
        }
    }

    impl Presenter {
        /// Shade every shadow corner instead of baking tables: the visual suite's reference.
        pub(crate) fn disable_cutout_tables(&mut self) {
            self.stream.disable_cutout_tables();
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::damage::DamageBase;
    use crate::gpu::render_owner_id::RenderOwnerId;
    use crate::ui::window_frames::presenter::Presenter;

    impl Presenter {
        pub(crate) const fn render_owner(&self) -> RenderOwnerId {
            self.stream.owner()
        }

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
