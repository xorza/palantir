//! One render owner's side of the device: what its frames keep there between them.

use crate::common::expiry_window::EXPIRY_FRAMES;
use crate::gpu::backdrop::backdrop_blur::TargetSource;
use crate::gpu::backdrop::backdrops::FrameBackbuffer;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::frame::gpu_timings::GpuTimings;
use crate::gpu::frame::submission::Route;
use crate::gpu::pipeline::quad_pipeline::cutout_placements::CutoutPlacing;
use crate::gpu::pipeline::quad_pipeline::cutout_plan::{Census, CutoutFrame, CutoutPlan};
use crate::gpu::render_owner_id::RenderOwnerId;
use crate::gpu::resource::texture_binding::TextureBinding;
use crate::gpu::surface::backbuffer::Backbuffer;
use crate::gpu::surface::damage_canvas::DamageCanvas;
use crate::gpu::surface::render_target::RenderTarget;
use crate::renderer::render_buffer::RenderBuffer;
use crate::renderer::repaint_scissors::RepaintScissors;
use glam::UVec2;

/// What one render owner's frames keep on the device: the backbuffer holding the last frame
/// painted through it, the shadow cutouts its frames plan, and the queries its frames are timed
/// with. The backend opens it ([`WgpuBackend::open_stream`](crate::gpu::wgpu_backend::WgpuBackend::open_stream)),
/// so its cutouts take the device's mode; it drops with its window, as the backend retires the
/// owner.
#[derive(Debug)]
pub(crate) struct RenderStream {
    owner: RenderOwnerId,
    /// Off-screen target holding the last frame painted through it, for `LoadOp::Load` partial
    /// damage; made on the first such frame, and again for a new size or format.
    backbuffer: Option<Backbuffer>,
    /// The group a backdrop's blur reads [`Self::backbuffer`] through as its level 0, made on the
    /// first frame that blurs from it and dropped with it.
    blur_source: Option<TargetSource>,
    /// Whether [`Self::backbuffer`] holds what the target shows. A direct frame leaves it stale,
    /// as does a new target; the next partial resyncs it with one full repaint.
    backbuffer_fresh: bool,
    /// The damage canvases of the last two size classes the owner's partial frames painted,
    /// the latest first: hovering from one widget to another alternates between two. One no frame
    /// used for an expiry window goes ([`Self::expire_canvases`]).
    canvases: [Option<HeldCanvas>; 2],
    cutouts: CutoutPlan,
    /// The owner's timestamp queries, where the backend times frames: a frame publishes late, so
    /// one set shared by every owner would publish a frame of another.
    timings: GpuTimings,
}

/// A damage canvas and the display frame it was last painted in.
#[derive(Debug)]
struct HeldCanvas {
    canvas: DamageCanvas,
    last_use: u64,
}

/// What a frame's passes paint through, read, beside the timings they write, borrowed at once
/// ([`RenderStream::passes`]).
#[derive(Debug)]
pub(super) struct StreamPasses<'a> {
    pub(super) backbuffer: Option<&'a Backbuffer>,
    pub(super) blur_source: Option<&'a TargetSource>,
    pub(super) canvas: Option<&'a DamageCanvas>,
    pub(super) timings: &'a mut GpuTimings,
}

impl RenderStream {
    pub(super) const fn new(owner: RenderOwnerId, timings: GpuTimings) -> Self {
        Self {
            owner,
            backbuffer: None,
            blur_source: None,
            backbuffer_fresh: false,
            canvases: [None, None],
            cutouts: CutoutPlan::new(),
            timings,
        }
    }

    /// A stream for `owner` with no device behind it, untimed: a window's until a device
    /// attaches, and a CPU-only test's.
    pub(crate) const fn detached(owner: RenderOwnerId) -> Self {
        Self::new(owner, GpuTimings::Off)
    }

    pub(crate) const fn owner(&self) -> RenderOwnerId {
        self.owner
    }

    pub(crate) const fn is_backbuffer_fresh(&self) -> bool {
        self.backbuffer_fresh
    }

    pub(crate) const fn invalidate(&mut self) {
        self.backbuffer_fresh = false;
    }

    /// Note a frame painted by `route`: through the backbuffer it holds what the target shows; a
    /// direct frame leaves it stale. The one writer of [`Self::is_backbuffer_fresh`] beside
    /// [`Self::invalidate`].
    pub(super) fn mark_painted(&mut self, route: Route) {
        self.backbuffer_fresh = route == Route::ViaBackbuffer;
    }

    /// Drop what no coming frame reads, as the system runs short of memory: a stale backbuffer,
    /// which the next frame through it resyncs whole, and the canvases, which it repaints. A fresh
    /// one is what a skip shows and a partial keeps.
    pub(crate) fn purge(&mut self) {
        if !self.backbuffer_fresh {
            self.backbuffer = None;
            self.blur_source = None;
        }
        self.canvases = [None, None];
    }

    pub(super) const fn backbuffer(&self) -> Option<&Backbuffer> {
        self.backbuffer.as_ref()
    }

    /// The backbuffer as a frame through it lends it to its backdrops, with the group they read it
    /// through; `None` where none is made.
    pub(super) fn frame_backbuffer(&mut self) -> Option<FrameBackbuffer<'_>> {
        let backbuffer = self.backbuffer.as_ref()?;
        Some(FrameBackbuffer {
            view: backbuffer.view(),
            size: backbuffer.size(),
            source: &mut self.blur_source,
        })
    }

    pub(super) fn passes(&mut self) -> StreamPasses<'_> {
        StreamPasses {
            backbuffer: self.backbuffer.as_ref(),
            blur_source: self.blur_source.as_ref(),
            canvas: self.canvases[0].as_ref().map(|held| &held.canvas),
            timings: &mut self.timings,
        }
    }

    /// Plan the shadow cutouts of the frame `buffer` holds, repainted inside `scissors`, placed
    /// through `placing`.
    pub(crate) fn plan_cutouts(
        &mut self,
        buffer: &RenderBuffer,
        scissors: &RepaintScissors,
        placing: &mut CutoutPlacing<'_>,
    ) -> Census {
        let frame = CutoutFrame {
            quads: &buffer.quads,
            repaint: scissors,
            viewport: buffer.display.physical,
        };
        self.cutouts.build(frame, placing)
    }

    /// Give back through `placing` every cutout table this stream's plan holds, as its window
    /// closes.
    pub(super) fn release_cutouts(&mut self, placing: &mut CutoutPlacing<'_>) {
        self.cutouts.release_all(placing);
    }

    pub(super) const fn cutouts(&self) -> &CutoutPlan {
        &self.cutouts
    }

    /// Make the backbuffer for `target` when there is none or it no longer
    /// [`fits`](Backbuffer::fits) the target; `true` when it is new, which holds no
    /// pixel yet.
    pub(super) fn ensure_backbuffer(
        &mut self,
        gpu: &Gpu,
        binding: &TextureBinding,
        target: RenderTarget<'_>,
    ) -> bool {
        if self
            .backbuffer
            .as_ref()
            .is_some_and(|held| !held.fits(target))
        {
            self.backbuffer = None;
        }
        let made = self.backbuffer.is_none();
        if made {
            self.backbuffer = Some(Backbuffer::new(gpu, binding, target));
            self.blur_source = None;
        }
        made
    }

    /// Make the canvas of display frame `frame` ([`StreamPasses::canvas`]) `size` in `format`: one
    /// held that is, else a new one, which the oldest gives way to.
    pub(super) fn ensure_canvas(
        &mut self,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        size: UVec2,
        frame: u64,
    ) {
        let fits = |held: &HeldCanvas| held.canvas.fits(size, format);
        if !self.canvases[0].as_ref().is_some_and(fits) {
            self.canvases.swap(0, 1);
        }
        match &mut self.canvases[0] {
            Some(held) if fits(held) => held.last_use = frame,
            latest => {
                *latest = Some(HeldCanvas {
                    canvas: DamageCanvas::new(gpu, format, size),
                    last_use: frame,
                });
            }
        }
    }

    /// Drop the canvases no frame used for an expiry window at display frame `frame`, on every
    /// frame painted, as one that paints whole or through another class ages them too.
    pub(super) fn expire_canvases(&mut self, frame: u64) {
        for held in &mut self.canvases {
            held.take_if(|held| frame - held.last_use >= EXPIRY_FRAMES);
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::pipeline::quad_pipeline::cutout_plan::CutoutPlan;
    use crate::gpu::wgpu_backend::render_stream::RenderStream;

    impl RenderStream {
        pub(crate) fn disable_cutout_tables(&mut self) {
            self.cutouts = CutoutPlan::shading();
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::gpu::wgpu_backend::render_stream::RenderStream;

    impl RenderStream {
        pub(crate) const fn holds_canvas(&self) -> bool {
            self.canvases[0].is_some()
        }

        pub(crate) const fn assume_backbuffer_fresh(&mut self) {
            self.backbuffer_fresh = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::frame::submission::Route;
    use crate::gpu::render_owner_id::RenderOwners;
    use crate::gpu::resource::texture_binding::TextureBinding;
    use crate::gpu::test_gpu::headless_test_gpu;
    use crate::gpu::wgpu_backend::render_stream::RenderStream;
    use glam::UVec2;

    /// A purge drops both canvases, and the backbuffer where a direct frame left it stale; one the
    /// last frame painted through stays, as a skip shows it.
    #[test]
    fn a_purge_keeps_only_a_fresh_backbuffer() {
        let gpu = headless_test_gpu();
        let binding = TextureBinding::new(&gpu);
        let size = UVec2::new(64, 64);
        let target = gpu.target("palantir.test.render_stream", size);
        for (route, kept) in [(Route::Direct, false), (Route::ViaBackbuffer, true)] {
            let mut stream = RenderStream::detached(RenderOwners::default().reserve());
            assert!(stream.ensure_backbuffer(&gpu, &binding, target.as_target()));
            for size in [size, 2 * size] {
                stream.ensure_canvas(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, size, 1);
            }
            stream.mark_painted(route);
            stream.purge();
            assert_eq!(stream.backbuffer().is_some(), kept, "{route:?}");
            assert!(stream.canvases.iter().all(Option::is_none), "{route:?}");
        }
    }

    /// A stream keeps the canvases of its last two size classes: a class it holds comes back as
    /// the same texture, and a third class takes the place of the one used longest ago. After
    /// `a`, `b`, `a`, `b` both are held; `c` drops `a`, so `b` comes back and `a` is new. A held
    /// size in another format is a new canvas.
    ///
    /// Each goes an expiry window after its own last use: `b` in its second format, last used at
    /// frame 10, is held at 129 and gone at 130, while `a`, used again at 20, stays to 139.
    #[test]
    fn a_stream_keeps_the_canvases_of_its_last_two_classes() {
        let gpu = headless_test_gpu();
        let mut stream = RenderStream::detached(RenderOwners::default().reserve());
        let (a, b, c) = (UVec2::new(64, 64), UVec2::new(128, 64), UVec2::new(64, 128));
        let mut ready = |size, format| {
            stream.ensure_canvas(&gpu, format, size, 10);
            let held = stream.canvases[0].as_ref().unwrap();
            held.canvas.texture().clone()
        };
        let srgb = wgpu::TextureFormat::Rgba8UnormSrgb;
        let first_a = ready(a, srgb);
        assert_eq!(ready(a, srgb), first_a);
        let first_b = ready(b, srgb);
        assert_ne!(first_b, first_a);
        assert_eq!(ready(a, srgb), first_a);
        assert_eq!(ready(b, srgb), first_b);
        assert_ne!(ready(c, srgb), first_a);
        assert_eq!(ready(b, srgb), first_b);
        assert_ne!(ready(a, srgb), first_a, "c dropped a");
        assert_ne!(ready(b, wgpu::TextureFormat::Bgra8UnormSrgb), first_b);

        stream.ensure_canvas(&gpu, srgb, a, 20);
        for (frame, held) in [
            (129, [true, true]),
            (130, [true, false]),
            (139, [true, false]),
            (140, [false, false]),
        ] {
            stream.expire_canvases(frame);
            assert_eq!(
                stream.canvases.each_ref().map(Option::is_some),
                held,
                "{frame}"
            );
        }
    }
}
