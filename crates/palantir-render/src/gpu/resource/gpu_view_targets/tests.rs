use crate::gpu::render_owner_id::RenderOwners;
use crate::gpu::resource::gpu_view_targets::{GpuViewTargets, ViewSubmitter};
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::test_gpu::{headless_test_gpu, isolated_headless_test_gpu};
use crate::renderer::render_buffer::render_target_draw::{FrameViews, RenderTargetDraw};
use glam::UVec2;
use palantir_core::internals::NoopPaint;
use palantir_core::parts::{GpuViews, PassStamp, TextureId, UiResources, assets};
use palantir_core::{GpuFrameCtx, GpuInitCtx, GpuPaint, GpuPainter, TextShaper, WidgetId};
use std::cell::RefCell;
use std::mem;
use std::rc::Rc;
use std::slice;
use std::time::Duration;

/// Counts what it was asked, in the order the calls come.
#[derive(Clone, Debug, Default)]
struct Calls(Rc<RefCell<Vec<Call>>>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Init,
    /// A paint of the view that holds these params, and how many paints that view had before.
    Paint {
        params: u32,
        before: u32,
    },
}

impl Calls {
    fn take(&self) -> Vec<Call> {
        mem::take(&mut *self.0.borrow_mut())
    }
}

impl GpuPaint for Calls {
    type Params = u32;
    type Shared = ();
    type View = u32;

    fn init(&mut self, _: &GpuInitCtx<'_>) {
        self.0.borrow_mut().push(Call::Init);
    }

    fn paint(&mut self, (): &mut (), view: &mut u32, params: &u32, _: &mut GpuFrameCtx<'_>) {
        self.0.borrow_mut().push(Call::Paint {
            params: *params,
            before: *view,
        });
        *view += 1;
    }
}

fn painter<P: GpuPaint>(paint: P) -> GpuPainter<P> {
    assets::new(UiResources::isolated_mono()).load_painter(paint)
}

/// A whole 8 × 8 view of `painter` in the node `name`, recorded in `frame`.
fn view<P: GpuPaint>(
    rows: &mut GpuViews,
    name: &str,
    painter: &GpuPainter<P>,
    params: P::Params,
    frame: u64,
) -> RenderTargetDraw {
    let owner = WidgetId::from_hash(name);
    let target = rows.record(owner, painter, params, PassStamp::new(frame, 1));
    RenderTargetDraw {
        id: target.id,
        used: UVec2::new(8, 8),
        full: UVec2::new(8, 8),
        offset: UVec2::ZERO,
        raster_factor: 1.0,
        owner,
        epoch: target.epoch,
    }
}

/// Two views of one painter share what its `init` built, and each keeps a value of its own; one
/// that left and came back starts that value anew, with no `init`. A new device runs `init` once
/// more and starts both values anew. Each row records views and lists the calls it makes.
#[test]
fn views_share_one_init_until_the_device_changes() {
    let gpus = [headless_test_gpu(), isolated_headless_test_gpu()];
    let shaper = TextShaper::new();
    let owner = RenderOwners::default().reserve();
    let calls = Calls::default();
    let painter = painter(calls.clone());
    let mut rows = GpuViews::default();
    let paint = |params, before| Call::Paint { params, before };
    let mut targets = gpus
        .each_ref()
        .map(|gpu| GpuViewTargets::new(TextureBinding::new(gpu)));
    for (frame, on, views, want) in [
        (
            1,
            0,
            &[("a", 1), ("b", 2)][..],
            vec![Call::Init, paint(1, 0), paint(2, 0)],
        ),
        (2, 0, &[("a", 1), ("b", 3)], vec![paint(3, 1)]),
        (3, 0, &[("a", 1)], vec![]),
        (4, 0, &[("a", 1), ("b", 3)], vec![paint(3, 0)]),
        (
            5,
            1,
            &[("a", 1), ("b", 3)],
            vec![Call::Init, paint(1, 0), paint(3, 0)],
        ),
    ] {
        let draws: Vec<_> = views
            .iter()
            .map(|&(name, params)| view(&mut rows, name, &painter, params, frame))
            .collect();
        rows.sweep(PassStamp::new(frame, 1));
        gpus[on].frame(|ctx| {
            targets[on].paint_gpu_views(
                ctx,
                FrameViews {
                    draws: &draws,
                    display_scale: 1.0,
                },
                &rows,
                ViewSubmitter {
                    owner,
                    now: Duration::ZERO,
                    text: &shaper,
                },
            );
        });
        assert_eq!(calls.take(), want, "frame {frame}");
    }
}

/// A target painted for a draw's stamp is composited again without a paint; a moved epoch, size,
/// offset or scale paints. A clip that scrolls inside one capacity bucket keeps the texture. Each
/// row is one submit, whether it ran the callback, and whether it reallocated.
#[test]
fn an_unchanged_stamp_skips_the_paint_and_a_bucket_keeps_the_texture() {
    let gpu = headless_test_gpu();
    let mut targets = GpuViewTargets::new(TextureBinding::new(&gpu));
    let calls = Calls::default();
    let mut rows = GpuViews::default();
    let first = view(&mut rows, "counted", &painter(calls.clone()), 0, 1);
    let owner = RenderOwners::default().reserve();
    let shaper = TextShaper::new();
    let draw = RenderTargetDraw {
        used: UVec2::new(32, 24),
        full: UVec2::new(32, 24),
        ..first
    };
    let submits = [
        (draw, true, true),
        (draw, false, false),
        (RenderTargetDraw { epoch: 2, ..draw }, true, false),
        (RenderTargetDraw { epoch: 2, ..draw }, false, false),
        (
            RenderTargetDraw {
                epoch: 2,
                used: UVec2::new(16, 24),
                offset: UVec2::new(16, 0),
                ..draw
            },
            true,
            true,
        ),
        // 12 of 32 buckets to 16, as 16 of 32 did.
        (
            RenderTargetDraw {
                epoch: 2,
                used: UVec2::new(12, 24),
                offset: UVec2::new(20, 0),
                ..draw
            },
            true,
            false,
        ),
        (
            RenderTargetDraw {
                epoch: 2,
                used: UVec2::new(16, 24),
                offset: UVec2::new(16, 0),
                raster_factor: 2.0,
                ..draw
            },
            true,
            false,
        ),
    ];
    let mut texture: Option<wgpu::Texture> = None;
    for (at, (draw, painted, reallocated)) in submits.into_iter().enumerate() {
        gpu.frame(|ctx| {
            targets.paint_gpu_views(
                ctx,
                FrameViews {
                    draws: slice::from_ref(&draw),
                    display_scale: 1.0,
                },
                &rows,
                ViewSubmitter {
                    owner,
                    now: Duration::from_millis(16 * at as u64),
                    text: &shaper,
                },
            );
        });
        let paints = calls.take().into_iter().filter(|call| *call != Call::Init);
        assert_eq!(paints.count(), usize::from(painted), "submit {at}");
        let now = targets.targets[&draw.id].texture.view.texture().clone();
        assert_eq!(
            texture.as_ref() != Some(&now),
            reallocated,
            "submit {at} reallocation"
        );
        let size = now.size();
        assert_eq!(
            UVec2::new(size.width, size.height),
            draw.capacity(),
            "submit {at}"
        );
        texture = Some(now);
    }
}

/// A submit drops the targets of its window's views that left, whether or not it painted them,
/// and keeps every other owner's; only `retire_owner` frees a closed owner's. Window `a` records
/// views 1 and 3, window `b` view 2: `a` sweeping 3, then 1, leaves 2, which goes with `b`'s
/// sweep.
#[test]
fn a_submit_evicts_its_owners_dead_targets_alone() {
    let gpu = headless_test_gpu();
    let mut targets = GpuViewTargets::new(TextureBinding::new(&gpu));
    let (mut views_a, mut views_b) = (GpuViews::default(), GpuViews::default());
    let mut owners = RenderOwners::default();
    let (a, b) = (owners.reserve(), owners.reserve());
    let shaper = TextShaper::new();
    let painter = painter(NoopPaint);
    let one = view(&mut views_a, "one", &painter, 0, 1);
    let three = view(&mut views_a, "three", &painter, 0, 1);
    let two = view(&mut views_b, "two", &painter, 0, 1);
    let mut submit = |owner, views: &GpuViews, draws: &[RenderTargetDraw]| {
        gpu.frame(|ctx| {
            targets.paint_gpu_views(
                ctx,
                FrameViews {
                    draws,
                    display_scale: 1.0,
                },
                views,
                ViewSubmitter {
                    owner,
                    now: Duration::ZERO,
                    text: &shaper,
                },
            );
        });
        let mut kept: Vec<TextureId> = targets.targets.keys().copied().collect();
        kept.sort_unstable();
        kept
    };
    let sorted = |mut ids: Vec<TextureId>| {
        ids.sort_unstable();
        ids
    };
    // Frame `frame` records the views in `kept` alone.
    let sweep = |views: &mut GpuViews, frame: u64, kept: &[RenderTargetDraw]| {
        let at = PassStamp::new(frame, 1);
        for draw in kept {
            views.record(draw.owner, &painter, 0, at);
        }
        views.sweep(at);
    };
    submit(a, &views_a, &[one, three]);
    assert_eq!(
        submit(b, &views_b, &[two]),
        sorted(vec![one.id, two.id, three.id])
    );
    sweep(&mut views_a, 2, &[one]);
    assert_eq!(
        submit(a, &views_a, &[]),
        sorted(vec![one.id, two.id]),
        "unpainted, still recorded"
    );
    sweep(&mut views_a, 3, &[]);
    assert_eq!(
        submit(a, &views_a, &[]),
        [two.id],
        "b's survives a's submit"
    );
    sweep(&mut views_b, 2, &[]);
    assert_eq!(submit(b, &views_b, &[]), []);
}
