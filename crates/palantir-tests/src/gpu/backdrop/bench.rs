//! The backdrop's device benches, each in device time between passes. Every frame moves the
//! clear, so each paints whole and captures once.
//!
//! - `atomic/backdrop_capture/gpu/<size>`: the capture of a backdrop over the left half of the
//!   scene, scrolled a pixel a frame: the copy of its footprint out of the target. A backdrop
//!   over the whole surface would paint through the backbuffer and copy nothing.
//! - `atomic/backdrop_composite/gpu/<look>/<side>`: the main pass of a `side`² surface holding
//!   one rect and a backdrop over all of it, less the backdrop's capture and blur between its
//!   two passes: the composite, with the clear, the rect and the pass break beside it.
//! - `integration/backdrop_frame/<backend>/<look>/<arm>`: whole frames under three backdrops; see
//!   [`integration`].
//! - `integration/backdrop_frame/gpu/<scene>/<arm>`: whole frames of the backdrops' other
//!   arrangements; see [`scenes`].

use std::time::Instant;

use criterion::{Bencher, Criterion, Throughput};
use glam::{UVec2, Vec2};

use crate::bench::fixture;
use crate::bench::fixture::AlternatingClear;
use crate::bench::scene::{Scene, SceneFrame};
use palantir_core::internals;
use palantir_core::parts::{BlurPlan, GpuSample};
use palantir_core::{
    App, Assets, Configure, FramePaint, Lens, Material, MaterialPaint, Paint, Rect, RgbaF32, Shape,
    SizeSpec, Sizing, SystemScale, Ui,
};
use palantir_host::internals::recorded_app;
use palantir_host::{Harness, HarnessDepth, OffscreenHost};
use palantir_render::bench::backends::{Backend, Backends};
use palantir_render::bench::case_group::CaseGroup;
use palantir_render::bench::kind::{Kind, Scale};
use palantir_render::internals::{BenchGpu, Timing};
use palantir_render::parts::OwnedTarget;
use palantir_widgets::{Canvas, Panel};

const SIZES: [UVec2; 2] = [UVec2::new(1920, 1080), UVec2::new(3840, 2160)];
const SIGMA: f32 = 10.0;

/// What a frame records: the scene, shifted by `scroll`, under a backdrop over the left half.
#[derive(Debug)]
struct State<S> {
    frame: SceneFrame<S>,
    scroll: f32,
}

impl<S: Scene> State<S> {
    fn open(assets: Assets) -> Self {
        Self {
            frame: SceneFrame::open(assets),
            scroll: 0.0,
        }
    }

    fn app(&mut self) -> impl App<Action = S::Action> {
        self.frame.scroll = Vec2::new(self.scroll, 0.0);
        self.frame.drawn(Self::record)
    }

    fn record(frame: &SceneFrame<S>, ui: &mut Ui<S::Action>) {
        Panel::zstack()
            .id_salt("backdrop-capture-bench")
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                frame.record(ui);
                Panel::hstack()
                    .id_salt("backdrop-capture-bench-row")
                    .size(SizeSpec::FILL)
                    .show(ui, |ui| {
                        Canvas::new()
                            .id_salt("backdrop-capture-bench-backdrop")
                            .size(SizeSpec::FILL)
                            .show(ui, |canvas| {
                                canvas.ui().add_shape(Shape::rect(), Material::blur(SIGMA));
                            });
                        Canvas::new()
                            .id_salt("backdrop-capture-bench-rest")
                            .size(SizeSpec::FILL)
                            .show(ui, |_| {});
                    });
            });
    }
}

pub(crate) fn atomic<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let Some(backend) = backends.encoder_timed_gpu() else {
        return;
    };
    capture::<S>(c, backends, backend);
    composite(c, backends, backend);
}

#[derive(Debug)]
struct WholeFrames<A> {
    host: OffscreenHost<A>,
    clear: AlternatingClear,
}

impl<A: 'static> WholeFrames<A> {
    fn new(gpu: &BenchGpu) -> Self {
        Self {
            host: OffscreenHost::builder(gpu.handles())
                .collect_gpu_stats(true)
                .swapchain_present()
                .actions()
                .build(),
            clear: AlternatingClear::default(),
        }
    }

    fn frame(&mut self, gpu: &BenchGpu, target: &OwnedTarget, app: &mut impl App<Action = A>) {
        self.clear.turn(self.host.frames_mut().ui_mut());
        let paint = self.host.frame(target.as_target(), app).paint;
        assert_eq!(
            paint,
            FramePaint::Full,
            "a frame with a new clear paints whole"
        );
        gpu.wait();
        gpu.poll();
    }
}

fn capture<S: Scene>(c: &mut Criterion, backends: &Backends, backend: Backend) {
    let mut group = Kind::Atomic.group(c, "backdrop_capture", Scale::Frame);
    for size in SIZES {
        group.throughput(Throughput::Elements(u64::from(size.x * size.y)));
        let case = format!("{}x{}", size.x, size.y);
        group.bench_function(backend.case(&case), |bencher| {
            let gpu = backends.device(Timing::PassOnly);
            let target = gpu.target("palantir.bench.backdrop_capture", size);
            let mut frames = WholeFrames::new(gpu);
            let mut state = State::<S>::open(frames.host.assets());
            let mut frame = || {
                state.scroll = (state.scroll + 1.0) % 64.0;
                frames.frame(gpu, &target, &mut state.app());
                let backdrops = frames.host.last_render_buffer().backdrops.len();
                assert_eq!(backdrops, 1, "one backdrop");
                let times = GpuSample::of(frames.host.window().gpu_pass_stats()).backdrops;
                times.captures
            };
            fixture::settle_timestamps(&mut frame);
            bencher.iter_custom(|iters| fixture::device_time(iters, &mut frame));
        });
    }
    group.finish();
}

#[derive(Clone, Copy, Debug)]
enum Look {
    Blur,
    Frosted,
    Glass,
    GlassPlain,
}

impl Look {
    const ALL: [Self; 4] = [Self::Blur, Self::Frosted, Self::Glass, Self::GlassPlain];
    const FRAME: [Self; 3] = [Self::Blur, Self::Frosted, Self::Glass];

    const fn label(self) -> &'static str {
        match self {
            Self::Blur => "blur",
            Self::Frosted => "frosted",
            Self::Glass => "glass",
            Self::GlassPlain => "glass_plain",
        }
    }

    fn material(self, sigma: f32) -> Material {
        let lens = |dispersion| Lens {
            bezel: 24.0,
            thickness: 16.0,
            refractive_index: 1.5,
            dispersion,
            highlight: 0.6,
        };
        match self {
            Self::Blur => Material::blur(sigma),
            Self::Frosted => Material::frosted(sigma),
            Self::Glass => Material::glass(lens(0.06)).with_backdrop_blur(2.0),
            Self::GlassPlain => Material::glass(lens(0.0)).with_backdrop_blur(2.0),
        }
    }

    fn paint(self, sigma: f32) -> MaterialPaint {
        let fill = match self {
            Self::Frosted => RgbaF32::new(1.0, 1.0, 1.0, 0.2),
            Self::Blur | Self::Glass | Self::GlassPlain => RgbaF32::TRANSPARENT,
        };
        Paint::from(fill).with_material(self.material(sigma))
    }
}

fn composite(c: &mut Criterion, backends: &Backends, backend: Backend) {
    let mut group = Kind::Atomic.group(c, "backdrop_composite", Scale::Frame);
    for look in Look::ALL {
        for side in [512, 2048] {
            group.throughput(Throughput::Elements(u64::from(side * side)));
            let case = format!("{}/{side}", look.label());
            group.bench_function(backend.case(&case), |bencher| {
                let gpu = backends.device(Timing::PassOnly);
                let target = gpu.target("palantir.bench.backdrop_composite", UVec2::splat(side));
                let mut frames = WholeFrames::new(gpu);
                let mut frame = || {
                    frames.frame(
                        gpu,
                        &target,
                        &mut recorded_app(|ui: &mut internals::Ui| {
                            Canvas::new()
                                .id_salt("backdrop-composite-bench")
                                .size(SizeSpec::FILL)
                                .show(ui, |canvas| {
                                    let ui = canvas.ui();
                                    ui.add_shape(
                                        Shape::rect().at(Rect::new(10.0, 10.0, 100.0, 100.0)),
                                        RgbaF32::WHITE,
                                    );
                                    ui.add_shape(Shape::rect(), look.paint(SIGMA));
                                });
                        }),
                    );
                    let host = &frames.host;
                    assert_eq!(host.last_render_buffer().backdrops.len(), 1, "one backdrop");
                    // The main pass spans the backdrop's capture and blur, timed by
                    // `backdrop_capture` and `backdrop_blur`.
                    let stats = host.window().gpu_pass_stats();
                    let backdrop = GpuSample::of(stats).backdrops;
                    let between = backdrop.captures? + backdrop.blurs?;
                    Some(stats.last_pass()? - between)
                };
                fixture::settle_timestamps(&mut frame);
                bencher.iter_custom(|iters| fixture::device_time(iters, &mut frame));
            });
        }
    }
    group.finish();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arm {
    Cached,
    Hover,
    /// A square under the toolbar's backdrop flips color: that backdrop captures again, and the
    /// sidebar's, whose footprint the toolbar's rect reaches.
    Under,
    Sliding,
    /// The popup's backdrop moves 4 logical px a frame, out of the region it captured.
    Moving,
    Scrolling,
}

impl Arm {
    const ALL: [Self; 6] = [
        Self::Cached,
        Self::Hover,
        Self::Under,
        Self::Sliding,
        Self::Moving,
        Self::Scrolling,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Cached => "cached",
            Self::Hover => "hover",
            Self::Under => "under",
            Self::Sliding => "sliding",
            Self::Moving => "moving",
            Self::Scrolling => "scrolling",
        }
    }

    /// The paint a settled frame of `look` plans, and the blurs it runs on the device. A slide
    /// keeps its capture only on a lattice coarser than a pixel, which glass's light blur is not.
    fn expected(self, look: Look) -> (FramePaint, usize) {
        let sigma = look.material(FRAME_SIGMA).backdrop_blur * FRAME_DPR.get();
        let slides_inside = BlurPlan::new(sigma).lattice() > 1;
        match self {
            Self::Cached => (FramePaint::Skip, 0),
            Self::Hover => (FramePaint::Partial, 0),
            Self::Sliding => (FramePaint::Partial, usize::from(!slides_inside)),
            Self::Moving => (FramePaint::Partial, 1),
            Self::Under => (FramePaint::Partial, 2),
            Self::Scrolling => (FramePaint::Full, 3),
        }
    }
}

const FRAME_SURFACE: UVec2 = UVec2::new(2560, 1440);
const FRAME_DPR: SystemScale = SystemScale::new(2.0).unwrap();
const FRAME_SIGMA: f32 = 16.0;
const TOOLBAR: Rect = Rect::new(0.0, 0.0, 1280.0, 48.0);
const SIDEBAR: Rect = Rect::new(0.0, 48.0, 240.0, 672.0);
const POPUP: Rect = Rect::new(500.0, 200.0, 320.0, 220.0);

/// The scene with a toolbar, a sidebar and a popup as backdrops over it, in `look`, at frame `n`
/// of `arm`.
#[derive(Debug)]
struct MaterialFrame<S> {
    frame: SceneFrame<S>,
    n: u32,
}

impl<S: Scene> MaterialFrame<S> {
    fn open(assets: Assets) -> Self {
        Self {
            frame: SceneFrame::open(assets),
            n: 0,
        }
    }

    fn app(&mut self, look: Look, arm: Arm) -> impl App<Action = S::Action> {
        let n = self.n;
        let odd = n % 2 == 1;
        let flip = move |on: bool| {
            if on && odd {
                RgbaF32::srgb(1.0, 0.3, 0.1)
            } else {
                RgbaF32::srgb(0.1, 0.3, 1.0)
            }
        };
        if arm == Arm::Scrolling {
            self.frame.scroll = Vec2::new(0.0, (n % 64) as f32);
        }
        let popup = match arm {
            Arm::Sliding if odd => Rect {
                min: POPUP.min + Vec2::X,
                ..POPUP
            },
            Arm::Moving => Rect {
                min: POPUP.min + Vec2::new(4.0 * (n % 32) as f32, 0.0),
                ..POPUP
            },
            _ => POPUP,
        };
        self.frame.drawn(move |frame, ui| {
            Panel::zstack()
                .id_salt("backdrop-frame")
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    frame.record(ui);
                    Canvas::new()
                        .id_salt("backdrop-frame-backdrops")
                        .size(SizeSpec::FILL)
                        .show(ui, |canvas| {
                            let ui = canvas.ui();
                            ui.add_shape(
                                Shape::rect().at(Rect::new(300.0, 20.0, 12.0, 12.0)),
                                flip(arm == Arm::Under),
                            );
                            for rect in [TOOLBAR, SIDEBAR, popup] {
                                ui.add_shape(Shape::rect().at(rect), look.paint(FRAME_SIGMA));
                            }
                            ui.add_shape(
                                Shape::rect().at(Rect::new(400.0, 20.0, 12.0, 12.0)),
                                flip(arm == Arm::Hover),
                            );
                        });
                });
        })
    }
}

/// `integration/backdrop_frame/<backend>/<look>/<arm>`: one whole frame of the scene under three
/// backdrops, wall time. `cpu` records through compose with no device; `gpu` runs the host's
/// frame on the desktop's present strategy and waits for it. Each case checks its arm's paint,
/// and on the device the blurs its frames run.
pub(crate) fn integration<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let mut group = Kind::Integration.group(c, "backdrop_frame", Scale::Frame);
    for backend in backends.all() {
        for look in Look::FRAME {
            for arm in Arm::ALL {
                let case = backend.case(&format!("{}/{}", look.label(), arm.label()));
                group.bench_function(case, |bencher| match backend {
                    Backend::Cpu => {
                        let mut h = Harness::builder(FRAME_SURFACE)
                            .system_scale(FRAME_DPR)
                            .depth(HarnessDepth::Compose)
                            .actions()
                            .build();
                        let start = Instant::now();
                        let mut state = MaterialFrame::<S>::open(h.assets());
                        let mut frame = || {
                            state.n += 1;
                            h.set_time(start.elapsed());
                            h.frame_app(&mut state.app(look, arm)).paint
                        };
                        for _ in 0..4 {
                            frame();
                        }
                        assert_eq!(frame(), arm.expected(look).0, "{}", arm.label());
                        bencher.iter(&mut frame);
                    }
                    Backend::Gpu => backdrop_frames::<S>(bencher, backends, look, arm),
                });
            }
        }
    }
    if let Some(backend) = backends.gpu() {
        scenes::<S>(&mut group, backends, backend);
    }
    group.finish();
}

#[derive(Debug)]
struct BackdropHost<A> {
    host: OffscreenHost<A>,
    target: OwnedTarget,
}

impl<A: 'static> BackdropHost<A> {
    fn new(gpu: &BenchGpu, label: &str, surface: UVec2) -> Self {
        Self {
            host: OffscreenHost::builder(gpu.handles())
                .collect_gpu_stats(false)
                .swapchain_present()
                .actions()
                .build(),
            target: gpu.target(label, surface),
        }
    }

    fn frame(&mut self, gpu: &BenchGpu, app: &mut impl App<Action = A>) -> (FramePaint, usize) {
        let paint = self
            .host
            .set_system_scale(FRAME_DPR)
            .frame(self.target.as_target(), app)
            .paint;
        gpu.wait();
        (paint, self.host.backdrop_blurs())
    }
}

fn backdrop_frames<S: Scene>(bencher: &mut Bencher<'_>, backends: &Backends, look: Look, arm: Arm) {
    let gpu = backends.device(Timing::PassOnly);
    let mut host = BackdropHost::new(gpu, "palantir.bench.backdrop_frame", FRAME_SURFACE);
    let mut state = MaterialFrame::<S>::open(host.host.assets());
    let mut frame = || {
        state.n += 1;
        host.frame(gpu, &mut state.app(look, arm))
    };
    for _ in 0..4 {
        frame();
    }
    assert_settled::<S>(frame(), arm.expected(look), arm.label());
    bencher.iter(&mut frame);
}

/// Hold a settled frame to the paint and the blurs a case wants, the blurs of the case's own
/// backdrops: the scene's come on top of them in a whole frame.
fn assert_settled<S: Scene>(got: (FramePaint, usize), want: (FramePaint, usize), label: &str) {
    let (paint, blurs) = got;
    assert_eq!(paint, want.0, "{label}");
    let of_scene = match paint {
        FramePaint::Skip => return,
        FramePaint::Partial => 0,
        FramePaint::Full => S::BACKDROPS,
    };
    assert_eq!(blurs, want.1 + of_scene, "{label}: blurs");
}

const MODAL_SURFACE: UVec2 = UVec2::new(3840, 2160);

/// One case of `integration/backdrop_frame/gpu` past the three backdrops.
#[derive(Debug)]
struct SceneCase<S: Scene> {
    name: &'static str,
    surface: UVec2,
    /// The paint, and the blurs of the case's own backdrops.
    want: (FramePaint, usize),
    /// The page under it scrolls each frame.
    scrolls: bool,
    record: fn(&SceneFrame<S>, u32, &mut Ui<S::Action>),
}

impl<S: Scene> SceneCase<S> {
    const ALL: [Self; 9] = [
        Self {
            name: "modal/cached",
            surface: MODAL_SURFACE,
            want: (FramePaint::Skip, 0),
            scrolls: false,
            record: |fixture, _, ui| modal(fixture, ui),
        },
        Self {
            name: "modal/scrolling",
            surface: MODAL_SURFACE,
            want: (FramePaint::Full, 1),
            scrolls: true,
            record: |fixture, _, ui| {
                modal(fixture, ui);
            },
        },
        Self {
            name: "cards/scrolling",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 8),
            scrolls: true,
            record: |fixture, _, ui| {
                over(fixture, ui, |ui| {
                    for i in 0..8 {
                        let at =
                            Vec2::new(60.0 + (i % 4) as f32 * 300.0, 80.0 + (i / 4) as f32 * 260.0);
                        ui.add_shape(
                            Shape::rect().at(Rect::new(at.x, at.y, 240.0, 200.0)),
                            Look::Frosted.paint(FRAME_SIGMA),
                        );
                    }
                });
            },
        },
        Self {
            name: "cards_apart/scrolling",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 6),
            scrolls: true,
            record: |fixture, _, ui| {
                over(fixture, ui, |ui| {
                    for i in 0..6 {
                        let at =
                            Vec2::new(40.0 + (i % 3) as f32 * 400.0, 60.0 + (i / 3) as f32 * 320.0);
                        ui.add_shape(
                            Shape::rect().at(Rect::new(at.x, at.y, 300.0, 220.0)),
                            Look::Frosted.paint(FRAME_SIGMA),
                        );
                    }
                });
            },
        },
        Self {
            name: "first/scrolling",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 0),
            scrolls: true,
            record: |fixture, _, ui| {
                first(fixture, ui);
            },
        },
        Self {
            name: "stacked/scrolling",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 2),
            scrolls: true,
            record: |fixture, _, ui| {
                over(fixture, ui, |ui| {
                    ui.add_shape(Shape::rect().at(SIDEBAR), Look::Frosted.paint(FRAME_SIGMA));
                    ui.add_shape(
                        Shape::rect().at(Rect::new(160.0, 200.0, 320.0, 220.0)),
                        Look::Glass.paint(FRAME_SIGMA),
                    );
                });
            },
        },
        Self {
            name: "pair_near/scrolling",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 2),
            scrolls: true,
            record: |fixture, _, ui| {
                pair(fixture, ui, 8.0);
            },
        },
        Self {
            name: "pair_apart/scrolling",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 2),
            scrolls: true,
            record: |fixture, _, ui| {
                pair(fixture, ui, 160.0);
            },
        },
        Self {
            name: "many/under",
            surface: FRAME_SURFACE,
            want: (FramePaint::Full, 12),
            scrolls: false,
            record: |fixture, n, ui| {
                over(fixture, ui, |ui| {
                    let color = if n % 2 == 1 {
                        RgbaF32::srgb(1.0, 0.3, 0.1)
                    } else {
                        RgbaF32::srgb(0.1, 0.3, 1.0)
                    };
                    for y in [150.0, 400.0] {
                        ui.add_shape(Shape::rect().at(Rect::new(40.0, y, 1200.0, 12.0)), color);
                    }
                    for i in 0..12 {
                        let at = Vec2::new(
                            40.0 + (i % 6) as f32 * 205.0,
                            100.0 + (i / 6) as f32 * 250.0,
                        );
                        ui.add_shape(
                            Shape::rect().at(Rect::new(at.x, at.y, 160.0, 120.0)),
                            Look::Frosted.paint(FRAME_SIGMA),
                        );
                    }
                });
            },
        },
    ];

    /// Frame `n` of the case over `fixture`.
    fn app<'a>(
        &'a self,
        fixture: &'a mut SceneFrame<S>,
        n: u32,
    ) -> impl App<Action = S::Action> + 'a {
        if self.scrolls {
            fixture.scroll = Vec2::new(0.0, (n % 64) as f32);
        }
        fixture.drawn(move |fixture, ui| (self.record)(fixture, n, ui))
    }
}

fn over<S: Scene>(
    fixture: &SceneFrame<S>,
    ui: &mut Ui<S::Action>,
    backdrops: impl FnOnce(&mut Ui<S::Action>),
) {
    Panel::zstack()
        .id_salt("backdrop-scene")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            fixture.record(ui);
            Canvas::new()
                .id_salt("backdrop-scene-backdrops")
                .size(SizeSpec::FILL)
                .show(ui, |canvas| backdrops(canvas.ui()));
        });
}

fn modal<S: Scene>(fixture: &SceneFrame<S>, ui: &mut Ui<S::Action>) {
    over(fixture, ui, |ui| {
        ui.add_shape(Shape::rect(), Look::Frosted.paint(SIGMA));
    });
}

/// Two frosted cards side by side, `gap` logical px apart: at 8 px the second's reach covers the
/// first, at 160 px it covers nothing painted after the page.
fn pair<S: Scene>(fixture: &SceneFrame<S>, ui: &mut Ui<S::Action>, gap: f32) {
    over(fixture, ui, |ui| {
        for i in 0..2 {
            let x = 200.0 + i as f32 * (320.0 + gap);
            ui.add_shape(
                Shape::rect().at(Rect::new(x, 160.0, 320.0, 240.0)),
                Look::Frosted.paint(FRAME_SIGMA),
            );
        }
    });
}

/// A window background, which folds into the clear, then a frosted sidebar with nothing painted
/// before it, then the page beside it.
fn first<S: Scene>(fixture: &SceneFrame<S>, ui: &mut Ui<S::Action>) {
    Panel::zstack()
        .id_salt("backdrop-first")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            Canvas::new()
                .id_salt("backdrop-first-background")
                .size(SizeSpec::FILL)
                .show(ui, |canvas| {
                    canvas
                        .ui()
                        .add_shape(Shape::rect(), RgbaF32::srgb(0.12, 0.13, 0.16));
                });
            Panel::hstack()
                .id_salt("backdrop-first-row")
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Canvas::new()
                        .id_salt("backdrop-first-sidebar")
                        .size((240.0, Sizing::FILL))
                        .show(ui, |canvas| {
                            canvas
                                .ui()
                                .add_shape(Shape::rect(), Look::Frosted.paint(SIGMA));
                        });
                    fixture.record(ui);
                });
        });
}

/// `integration/backdrop_frame/gpu/<scene>/<arm>`: one whole frame of each [`SceneCase`], wall
/// time, at 2×, waited for. Each case checks its settled frame's paint and blurs.
///
/// - `modal`: the scene at 4K under a frosted backdrop over the window; `cached` keeps every
///   frame still, `scrolling` scrolls the page under the backdrop, which captures every frame.
/// - `cards`: eight frosted cards in a 4 × 2 grid, 60 logical px apart: inside the 77.5 logical
///   px a σ of 16 reaches, so each card's footprint takes in its neighbors'.
/// - `cards_apart`: six frosted cards in a 3 × 2 grid, 100 logical px apart, past that reach.
/// - `first`: a frosted sidebar with nothing painted before it, which shows the clear, beside the
///   scrolling page.
/// - `stacked`: a glass popup over a frosted sidebar, which captures what the sidebar painted.
/// - `pair_near` and `pair_apart`: two frosted cards whose gap the second's reach covers or not.
/// - `many/under`: a strip under each row of twelve frosted cards flips color, staling more
///   backdrops than a partial frame holds, so the frame paints whole.
fn scenes<S: Scene>(group: &mut CaseGroup<'_>, backends: &Backends, backend: Backend) {
    for scene in SceneCase::<S>::ALL {
        group.bench_function(backend.case(scene.name), |bencher| {
            let gpu = backends.device(Timing::PassOnly);
            let mut host = BackdropHost::new(gpu, "palantir.bench.backdrop_scene", scene.surface);
            let mut fixture = SceneFrame::<S>::open(host.host.assets());
            let mut n = 0u32;
            let mut frame = || {
                n += 1;
                host.frame(gpu, &mut scene.app(&mut fixture, n))
            };
            for _ in 0..4 {
                frame();
            }
            assert_settled::<S>(frame(), scene.want, scene.name);
            bencher.iter(&mut frame);
        });
    }
}

/// Run the backdrops' frames on the device for `frames` frames each, a host of its own each, and
/// hand `visit` the run's name and its host after every frame: each look under the three
/// backdrops as its popup moves and as the page scrolls, then every [`SceneCase`].
pub(crate) fn drive<S: Scene>(
    gpu: &BenchGpu,
    frames: u32,
    mut visit: impl FnMut(&str, &OffscreenHost<S::Action>),
) {
    for look in Look::FRAME {
        for arm in [Arm::Moving, Arm::Scrolling] {
            let name = format!("{}/{}", look.label(), arm.label());
            let mut host = BackdropHost::new(gpu, "palantir.bench.backdrop_frame", FRAME_SURFACE);
            let mut state = MaterialFrame::<S>::open(host.host.assets());
            for _ in 0..frames {
                state.n += 1;
                host.frame(gpu, &mut state.app(look, arm));
                visit(&name, &host.host);
            }
        }
    }
    for scene in SceneCase::<S>::ALL {
        let mut host = BackdropHost::new(gpu, "palantir.bench.backdrop_scene", scene.surface);
        let mut fixture = SceneFrame::<S>::open(host.host.assets());
        for n in 1..=frames {
            host.frame(gpu, &mut scene.app(&mut fixture, n));
            visit(scene.name, &host.host);
        }
    }
}
