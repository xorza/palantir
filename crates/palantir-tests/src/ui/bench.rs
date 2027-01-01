//! The frame: palantir's whole pipeline over the scene, on each backend.
//!
//! - **`cpu`**: the CPU pipeline on a bare `Ui` and standalone `Frontend` with no wgpu device,
//!   from record through encode and compose. The offscreen driver plus a poll would charge every
//!   iteration driver time (~20% on `cached`, ~50% on `resizing`) that swamps the cost measured,
//!   and a `'/cpu/'` run opens no device, so a `perf` capture is clean.
//! - **`gpu`**: `OffscreenHost::frame` against an offscreen texture, waited for, on the desktop's
//!   present strategy (see `bench_host`).
//!
//! Scenarios, on both backends:
//!
//! - **`cached`**: fixed viewport, measure-cache hits, damage `Skip`.
//! - **`partial`**: the counter over the scene changes per frame, so damage is one small `Partial`
//!   rect.
//! - **`resizing`**: rotates surface sizes so the offer busts the measure cache each frame.
//! - **`scrolling`**: shifts a `Panel::transform` so only the cascade walk sees change.
//! - **`alternating`**: a scroll step (full repaint) then a counter tick (small partial);
//!   measures what a full frame costs the partial after it.
//! - **`hovering`**: the pointer moves between the scene's two hover targets, one move a frame:
//!   input routing, hover state and its small partial repaint.
//! - **`typing`**: the scene's field holds the focus and takes a character, then a backspace, one
//!   a frame: an edit's reshaping, caret and small partial repaint.
//! - **`theming`**: a theme transition between the dark stock look and a roomier light one, every
//!   frame at a new phase: a theme blend, a record under it and a whole repaint, with each font
//!   size at a new value, so text reshapes and rasterizes anew. The worst frame a transition
//!   costs; [`THEMING`] runs so long that a measured frame never lands.
//!
//! The surface is 2560 × 1440 at 2×, a 1280 × 720 window. The scene comes from the caller
//! ([`Scene`]). Motion, transparency and power are pinned full, so no default that moves can
//! change a number. The bench theme still snaps its state transitions, as [`bench_theme`] says.

use std::slice;
use std::time::{Duration, Instant};

use criterion::Criterion;
use glam::UVec2;

use crate::bench::fixture;
use crate::bench::scene::{Scene, SceneFrame};
use palantir_core::internals::{BENCH_DPR, BENCH_SURFACE};
use palantir_core::parts::{Plane, WindowParts};
use palantir_core::{
    AnimationSpec, BatchKind, ColorScheme, Easing, FramePaint, InputEvent, Key, Metrics, Palette,
    Preference, Reduction, RgbaF32, SpaceSteps, TextSteps, UiPreferences,
};
use palantir_host::internals::WindowFrames;
use palantir_host::{Harness, HarnessDepth, OffscreenHost, OffscreenTime};
use palantir_render::bench::backends::{Backend, Backends};
use palantir_render::bench::kind::{Kind, Scale};
use palantir_render::internals::{BenchGpu, Timing};
use palantir_render::parts::OwnedTarget;
use palantir_widgets::Theme;

const WINDOW_CLEAR: RgbaF32 = RgbaF32::BLACK;

/// The stock look over [`WINDOW_CLEAR`], its own arrival and its state transitions snapped: an arm
/// that changes a look each frame measures the repaint the change plans, where a transition would
/// start each change from rest and paint nothing in its first frame, and the hovering arm, which
/// moves every frame, would plan none.
fn bench_theme() -> Theme {
    let mut theme = Theme::from_parts(
        &Palette::DARK,
        &Metrics {
            transition: AnimationSpec::SNAP,
            ..Metrics::DEFAULT
        },
    );
    theme.base.window_bg = WINDOW_CLEAR;
    theme.base.transition = AnimationSpec::SNAP;
    theme
}

/// Put `frames` under the bench's look: motion, transparency and power whole, whatever the host's
/// settings say, and [`bench_theme`].
pub(crate) fn settle_look<A: 'static>(frames: &mut WindowFrames<A>) {
    frames.edit_settings(|settings| {
        settings.preferences = UiPreferences {
            motion: Preference::Fixed(Reduction::Unreduced),
            transparency: Preference::Fixed(Reduction::Unreduced),
            power: Preference::Fixed(Reduction::Unreduced),
            ..settings.preferences
        };
    });
    frames
        .set_scheme_theme(ColorScheme::Dark, bench_theme())
        .unwrap();
}

/// The theming arm's transition: linear over a minute, so its phase moves on every frame and a
/// landing, which would show a still frame, comes once in 3,600.
const THEMING: AnimationSpec = AnimationSpec::duration(Duration::from_secs(60), Easing::Linear);

/// The theming arm's frame: a 60 Hz step of a clock the arm moves itself, so each measured frame
/// moves the transition by the same phase however long it took.
const THEMING_FRAME: Duration = Duration::from_nanos(16_666_667);

/// The theming arm's other end: the light palette, text 4 px larger and spacing a third wider.
fn roomy_theme() -> Theme {
    let d = Metrics::DEFAULT;
    let mut theme = Theme::from_parts(
        &Palette::LIGHT,
        &Metrics {
            text: TextSteps {
                caption: d.text.caption + 4.0,
                body: d.text.body + 4.0,
                title: d.text.title + 4.0,
            },
            space: SpaceSteps {
                xxs: d.space.xxs * 4.0 / 3.0,
                xs: d.space.xs * 4.0 / 3.0,
                sm: d.space.sm * 4.0 / 3.0,
                md: d.space.md * 4.0 / 3.0,
                lg: d.space.lg * 4.0 / 3.0,
                xl: d.space.xl * 4.0 / 3.0,
            },
            transition: AnimationSpec::SNAP,
            ..d
        },
    );
    theme.base.window_bg = WINDOW_CLEAR;
    theme
}

/// The surfaces the `resizing` scenario rotates through, proportioned against `BENCH_SURFACE`;
/// multiples of 16 keep each tile-aligned.
const RESIZE_POOL: [UVec2; 4] = [
    UVec2::new(2144, 1344),
    UVec2::new(2560, 1440),
    UVec2::new(2352, 1392),
    UVec2::new(2768, 1488),
];

pub(crate) const TIMING: Timing = Timing::PassOnly;

/// A host on the desktop's present strategy (`DirectAdaptive`, as the winit host runs). The
/// default would measure the screenshot path, which copies the backbuffer out on skip and full
/// frames, and a retained target paints a partial frame where the desktop cannot.
pub(crate) fn bench_host<A: 'static>(g: &BenchGpu, time: OffscreenTime) -> OffscreenHost<A> {
    let mut host = OffscreenHost::builder(g.handles())
        .collect_gpu_stats(false)
        .swapchain_present()
        .time(time)
        .actions()
        .build();
    settle_look(host.frames_mut());
    host
}

/// Deviceless CPU-pipeline harness: a bare `Ui` plus a standalone `Frontend`, stopping before any
/// GPU submit. Time comes from [`CpuClock`]: a real `Instant` unless the arm steps its own, since
/// a frozen clock could classify frames `PaintOnly` and skip the record closure.
#[derive(Debug)]
struct CpuArm<A> {
    arm: Arm,
    h: Harness<A>,
    clock: CpuClock,
}

#[derive(Debug)]
enum CpuClock {
    Realtime(Instant),
    /// [`THEMING_FRAME`] a frame, this many frames run.
    Stepped(u32),
}

impl<A: 'static> CpuArm<A> {
    fn new(arm: Arm) -> Self {
        let mut h = Harness::builder(BENCH_SURFACE)
            .system_scale(BENCH_DPR)
            .depth(HarnessDepth::Compose)
            .actions()
            .build();
        settle_look(h.frames_mut());
        Self {
            arm,
            h,
            clock: match arm.clock() {
                OffscreenTime::Realtime => CpuClock::Realtime(Instant::now()),
                OffscreenTime::Manual => CpuClock::Stepped(0),
            },
        }
    }

    fn frame<S: Scene<Action = A>>(&mut self, state: &mut SceneFrame<S>, n: u32) -> ArmFrame {
        let Self { arm, h, clock } = self;
        if *arm == Arm::Resizing {
            let sizes = arm.sizes();
            h.resize(sizes[n as usize % sizes.len()]);
        }
        arm.prepare(h.frames_mut(), n);
        if let Some(event) = arm.input(state, h.frames_mut(), n) {
            h.on_input(event);
            if let Some(up) = release(event) {
                h.on_input(up);
            }
        }
        let time = match clock {
            CpuClock::Realtime(start) => start.elapsed(),
            CpuClock::Stepped(frames) => {
                *frames += 1;
                THEMING_FRAME * *frames
            }
        };
        h.set_time(time);
        let paint = h.frame_app(state).paint;
        ArmFrame {
            paint,
            field_len: state.field_len(h.frames().ui()),
        }
    }
}

/// What changes between two frames of one arm, for both halves so a CPU arm and its GPU twin
/// measure the same frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Arm {
    Alternating,
    Cached,
    Hovering,
    Partial,
    Resizing,
    Scrolling,
    Theming,
    Typing,
}

impl Arm {
    pub(super) const ALL: [Self; 8] = [
        Self::Alternating,
        Self::Cached,
        Self::Hovering,
        Self::Partial,
        Self::Resizing,
        Self::Scrolling,
        Self::Theming,
        Self::Typing,
    ];

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Alternating => "alternating",
            Self::Cached => "cached",
            Self::Hovering => "hovering",
            Self::Partial => "partial",
            Self::Resizing => "resizing",
            Self::Scrolling => "scrolling",
            Self::Theming => "theming",
            Self::Typing => "typing",
        }
    }

    /// The paint a settled frame `n` plans on `backend`, cycling by `n`: pinned before the arm is
    /// measured, since a regression to another plan still prints a number. The device presents
    /// through `PresentStrategy::DirectAdaptive`, which paints a partial frame whole after one
    /// drawn direct, as its backbuffer is stale, and where the damage passes the promote share, as
    /// a theme's does.
    const fn paints(self, backend: Backend) -> &'static [FramePaint] {
        match self {
            Self::Alternating | Self::Theming if matches!(backend, Backend::Gpu) => {
                &[FramePaint::Full, FramePaint::Full]
            }
            Self::Alternating => &[FramePaint::Full, FramePaint::Partial],
            Self::Cached => &[FramePaint::Skip],
            Self::Hovering | Self::Partial | Self::Typing => &[FramePaint::Partial],
            Self::Resizing | Self::Scrolling => &[FramePaint::Full],
            // Both themes clear the window alike, so damage covers what the blend moves, not
            // the whole window.
            Self::Theming => &[FramePaint::Partial],
        }
    }

    const fn sizes(self) -> &'static [UVec2] {
        match self {
            Self::Resizing => &RESIZE_POOL,
            Self::Alternating
            | Self::Cached
            | Self::Hovering
            | Self::Partial
            | Self::Scrolling
            | Self::Theming
            | Self::Typing => slice::from_ref(&BENCH_SURFACE),
        }
    }

    fn advance<S>(self, state: &mut SceneFrame<S>, n: u32) {
        match self {
            Self::Cached | Self::Hovering | Self::Resizing | Self::Theming | Self::Typing => {}
            Self::Partial => state.tick = state.tick.wrapping_add(1),
            Self::Scrolling => scroll(state),
            Self::Alternating if n.is_multiple_of(2) => scroll(state),
            Self::Alternating => state.tick = state.tick.wrapping_add(1),
        }
    }

    /// The input frame `n` sends the window of `frames` before it records, after the arm puts the
    /// focus where it types: none until the last frame resolved the widgets the arm aims at.
    fn input<S: Scene>(
        self,
        state: &SceneFrame<S>,
        frames: &mut WindowFrames<S::Action>,
        n: u32,
    ) -> Option<InputEvent<'static>> {
        match self {
            Self::Hovering => {
                let id = state.scene.hover_targets()[n as usize % 2];
                let rect = frames.ui().rect(id)?;
                Some(InputEvent::PointerMoved(rect.center()))
            }
            Self::Typing => {
                let edit = state.scene.field();
                if frames.ui().focused() != Some(edit) {
                    frames.command(|commands| commands.focus(edit));
                }
                let key = if n.is_multiple_of(2) {
                    Key::Char('x')
                } else {
                    Key::Backspace
                };
                Some(InputEvent::key_down(key))
            }
            Self::Alternating
            | Self::Cached
            | Self::Partial
            | Self::Resizing
            | Self::Scrolling
            | Self::Theming => None,
        }
    }

    /// Ready `frames` for frame `n`: the theming arm starts a transition to the theme it does not
    /// show whenever none runs, from the third frame on and after a rare landing.
    fn prepare<A: 'static>(self, frames: &mut WindowFrames<A>, n: u32) {
        let ui = frames.ui();
        if self != Self::Theming || n < 2 || WindowParts::of(ui).look.theme.is_moving() {
            return;
        }
        let roomy = ui.theme().text.font_size == Metrics::DEFAULT.text.body;
        let mut theme = if roomy { roomy_theme() } else { bench_theme() };
        theme.base.transition = THEMING;
        frames.set_scheme_theme(ColorScheme::Dark, theme).unwrap();
    }

    const fn clock(self) -> OffscreenTime {
        match self {
            Self::Theming => OffscreenTime::Manual,
            Self::Alternating
            | Self::Cached
            | Self::Hovering
            | Self::Partial
            | Self::Resizing
            | Self::Scrolling
            | Self::Typing => OffscreenTime::Realtime,
        }
    }

    fn targets(self, gpu: &BenchGpu) -> Vec<OwnedTarget> {
        self.sizes()
            .iter()
            .enumerate()
            .map(|(i, size)| {
                gpu.target(&format!("palantir.frame_bench.{}.{i}", self.label()), *size)
            })
            .collect()
    }
}

/// One arm on one backend, frame after frame.
#[derive(Debug)]
pub(super) struct ArmRun<'g, S: Scene> {
    arm: Arm,
    host: ArmHost<'g, S::Action>,
    state: SceneFrame<S>,
    /// The number of the next frame.
    n: u32,
}

#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "both hold a window of 19 KiB, and a run holds one of them"
)]
enum ArmHost<'g, A> {
    Cpu(CpuArm<A>),
    Gpu(GpuArm<'g, A>),
}

impl<'g, S: Scene> ArmRun<'g, S> {
    /// Open the scene, run it through [`SETTLE_FRAMES`] and check one cycle of [`Arm::paints`].
    pub(super) fn open(arm: Arm, backend: Backend, backends: &'g Backends) -> Self {
        let (host, assets) = match backend {
            Backend::Cpu => {
                let cpu = CpuArm::new(arm);
                let assets = cpu.h.assets();
                (ArmHost::Cpu(cpu), assets)
            }
            Backend::Gpu => {
                let gpu = GpuArm::new(arm, backends.device(TIMING));
                let assets = gpu.host.assets();
                (ArmHost::Gpu(gpu), assets)
            }
        };
        let mut run = Self {
            arm,
            host,
            state: SceneFrame::open(assets),
            n: 0,
        };
        for _ in 0..SETTLE_FRAMES {
            run.step();
        }
        // The typing arm's key reaches the field: a character after an even frame, none after
        // an odd.
        for (i, &want) in arm.paints(backend).iter().enumerate() {
            let ArmFrame { paint, field_len } = run.step();
            let typed = arm != Arm::Typing || field_len == usize::from(i.is_multiple_of(2));
            assert_eq!(
                paint,
                want,
                "the {}/{} frames plan another paint",
                backend.id(),
                arm.label()
            );
            assert!(typed, "{}/typing: the key misses the field", backend.id());
        }
        run
    }

    pub(super) fn step(&mut self) -> ArmFrame {
        let Self {
            arm,
            host,
            state,
            n,
        } = self;
        arm.advance(state, *n);
        let ran = match host {
            ArmHost::Cpu(cpu) => cpu.frame(state, *n),
            ArmHost::Gpu(gpu) => gpu.frame(state, *n),
        };
        *n = n.wrapping_add(1);
        ran
    }

    /// What the host took to record the main pass of the last frame.
    fn main_pass_host_time(&self) -> Duration {
        let stats = match &self.host {
            ArmHost::Cpu(cpu) => cpu.h.ui().gpu_pass_stats(),
            ArmHost::Gpu(gpu) => gpu.host.window().gpu_pass_stats(),
        };
        stats
            .last_main_pass_cpu()
            .expect("a frame painted on the device records a main pass")
    }
}

/// `atomic/main_pass_batch/gpu/<kind>`: the device time of one batch kind of a whole repaint of
/// the scene (the `scrolling` arm), from its in-pass timestamps: the quads and the text. No shadow
/// case: the page paints no shadow. Only where the adapter writes in-pass timestamps; a tiler
/// splits its pass at each, so these cases do not sum to `main_pass`.
fn main_pass_batch<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let Some(backend) = backends.batch_timed_gpu() else {
        return;
    };
    let mut group = Kind::Atomic.group(c, "main_pass_batch", Scale::Frame);
    for kind in [BatchKind::Quads, BatchKind::Text] {
        group.bench_function(backend.case(kind.label()), |b| {
            let g = backends.device(Timing::Instrumented);
            let target = g.target("palantir.main_pass_batch_bench", BENCH_SURFACE);
            let mut host = OffscreenHost::builder(g.handles())
                .collect_gpu_stats(true)
                .swapchain_present()
                .actions()
                .build();
            settle_look(host.frames_mut());
            let mut state = SceneFrame::<S>::open(host.assets());
            let mut n = 0u32;
            let mut frame = || {
                Arm::Scrolling.advance(&mut state, n);
                n = n.wrapping_add(1);
                let paint = gpu_frame(&mut host, &target, &mut state);
                g.wait();
                g.poll();
                (paint, host.window().gpu_pass_stats().last_kind(kind))
            };
            for _ in 0..SETTLE_FRAMES {
                frame();
            }
            assert_eq!(
                frame().0,
                FramePaint::Full,
                "main_pass_batch/{}",
                kind.label()
            );
            let mut time = || frame().1;
            fixture::settle_timestamps(&mut time);
            b.iter_custom(|iters| fixture::device_time(iters, &mut time));
        });
    }
    group.finish();
}

/// The release of the key `event` presses, which keeps the next press from being a repeat.
const fn release(event: InputEvent<'static>) -> Option<InputEvent<'static>> {
    match event {
        InputEvent::KeyDown { key, .. } => Some(InputEvent::KeyUp { key }),
        _ => None,
    }
}

/// Shift the scene's transform, so only the cascade walk sees change.
fn scroll<S>(state: &mut SceneFrame<S>) {
    state.scroll.x = (state.scroll.x + 1.5) % 256.0;
    state.scroll.y = (state.scroll.y + 0.7) % 256.0;
}

/// Frames each arm runs before its paint is pinned: even, so the alternating arm starts its check
/// on a scroll step.
const SETTLE_FRAMES: u32 = 4;

fn gpu_frame<S: Scene>(
    host: &mut OffscreenHost<S::Action>,
    target: &OwnedTarget,
    state: &mut SceneFrame<S>,
) -> FramePaint {
    host.set_system_scale(BENCH_DPR)
        .frame(target.as_target(), state)
        .paint
}

/// What one frame of an arm did.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArmFrame {
    paint: FramePaint,
    /// [`SceneFrame::field_len`] after it.
    field_len: usize,
}

#[derive(Debug)]
struct GpuArm<'g, A> {
    arm: Arm,
    g: &'g BenchGpu,
    host: OffscreenHost<A>,
    targets: Vec<OwnedTarget>,
}

impl<'g, A: 'static> GpuArm<'g, A> {
    fn new(arm: Arm, g: &'g BenchGpu) -> Self {
        Self {
            arm,
            g,
            host: bench_host(g, arm.clock()),
            targets: arm.targets(g),
        }
    }

    fn frame<S: Scene<Action = A>>(&mut self, state: &mut SceneFrame<S>, n: u32) -> ArmFrame {
        let Self {
            arm,
            g,
            host,
            targets,
        } = self;
        let target = &targets[n as usize % targets.len()];
        if arm.clock() == OffscreenTime::Manual {
            host.advance(THEMING_FRAME);
        }
        arm.prepare(host.frames_mut(), n);
        if let Some(event) = arm.input(state, host.frames_mut(), n) {
            host.on_input(event);
            if let Some(up) = release(event) {
                host.on_input(up);
            }
        }
        let paint = gpu_frame(host, target, state);
        g.wait();
        ArmFrame {
            paint,
            field_len: state.field_len(host.frames_mut().ui()),
        }
    }
}

/// Run each arm of `integration/frame` on the device for `frames` frames, a host of its own
/// each, and hand `visit` the arm's label and its host after every frame.
pub(crate) fn drive_arms<S: Scene>(
    g: &BenchGpu,
    frames: u32,
    mut visit: impl FnMut(&str, &OffscreenHost<S::Action>),
) {
    for arm in Arm::ALL {
        let mut run = GpuArm::new(arm, g);
        let mut state = SceneFrame::<S>::open(run.host.assets());
        for n in 0..frames {
            arm.advance(&mut state, n);
            run.frame(&mut state, n);
            visit(arm.label(), &run.host);
        }
    }
}

pub(crate) fn integration<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let mut group = Kind::Integration.group(c, "frame", Scale::Frame);
    for backend in backends.all() {
        for arm in Arm::ALL {
            group.bench_function(backend.case(arm.label()), |b| {
                let mut run = ArmRun::<S>::open(arm, backend, backends);
                b.iter(|| run.step());
            });
        }
    }
    group.finish();
}

/// The frame's stages alone over the scene: record, and the main pass on the host, on the device
/// and by batch kind.
pub(crate) fn atomic<S: Scene>(c: &mut Criterion, backends: &Backends) {
    record::<S>(c);
    main_pass_host::<S>(c, backends);
    main_pass::<S>(c, backends);
    main_pass_batch::<S>(c, backends);
}

/// `atomic/record/cpu/<case>`: one record pass of the scene alone, its hashes finalized, without
/// layout or what follows: `frame` records it unchanged, `partial` with a counter's new text, which
/// layout reads, and `scrolling` with a panel moved, which it does not.
fn record<S: Scene>(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "record", Scale::Sample);
    for (label, arm) in [
        ("frame", Arm::Cached),
        ("partial", Arm::Partial),
        ("scrolling", Arm::Scrolling),
    ] {
        group.bench_function(Backend::Cpu.case(label), |b| {
            let mut h = Harness::builder(BENCH_SURFACE)
                .system_scale(BENCH_DPR)
                .actions()
                .build();
            let mut state = SceneFrame::<S>::open(h.assets());
            h.frame_app(&mut state);
            let mut pass = || {
                arm.advance(&mut state, 0);
                h.frames_mut().record_alone(&state);
                let rollups = &h.ui().forest().trees[Plane::MAIN].rollups;
                (rollups.subtree[0], rollups.layout_subtree[0])
            };
            let (paint, layout) = pass();
            let (next_paint, next_layout) = pass();
            assert_eq!(paint != next_paint, arm != Arm::Cached);
            assert_eq!(layout != next_layout, arm == Arm::Partial);
            b.iter(&mut pass);
        });
    }
    group.finish();
}

/// `atomic/main_pass_host/gpu/<arm>`: what the host takes to record the main pass over the scene, the
/// walk of the draw schedule and the wgpu commands of each step, by the pass's own clock:
/// `scrolling`, a whole repaint each frame, and `partial`, the counter's small rect. What a change to
/// that path is worth on a real screen, where `atomic/record_pass` scales one part of it.
fn main_pass_host<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let Some(backend) = backends.gpu() else {
        return;
    };
    let mut group = Kind::Atomic.group(c, "main_pass_host", Scale::Sample);
    for arm in [Arm::Partial, Arm::Scrolling] {
        group.bench_function(backend.case(arm.label()), |b| {
            let mut run = ArmRun::<S>::open(arm, backend, backends);
            b.iter_custom(|iters| {
                (0..iters)
                    .map(|_| {
                        run.step();
                        run.main_pass_host_time()
                    })
                    .sum()
            });
        });
    }
    group.finish();
}

/// `atomic/main_pass/gpu/<arm>`: the device time of the main pass alone over the scene, read back
/// from its timestamps: `scrolling`, a whole repaint each frame, and `partial`, the counter's
/// small rect.
fn main_pass<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let Some(backend) = backends.pass_timed_gpu() else {
        return;
    };
    let mut group = Kind::Atomic.group(c, "main_pass", Scale::Frame);
    for arm in [Arm::Partial, Arm::Scrolling] {
        group.bench_function(backend.case(arm.label()), |b| {
            let g = backends.device(TIMING);
            let target = g.target("palantir.main_pass_bench", BENCH_SURFACE);
            let mut host = OffscreenHost::builder(g.handles())
                .collect_gpu_stats(true)
                .swapchain_present()
                .actions()
                .build();
            settle_look(host.frames_mut());
            let mut state = SceneFrame::<S>::open(host.assets());
            let mut n = 0u32;
            let mut frame = || {
                arm.advance(&mut state, n);
                n = n.wrapping_add(1);
                let paint = gpu_frame(&mut host, &target, &mut state);
                g.wait();
                g.poll();
                (paint, host.window().gpu_pass_stats().last_pass())
            };
            for _ in 0..SETTLE_FRAMES {
                frame();
            }
            assert_eq!(
                frame().0,
                arm.paints(backend)[0],
                "main_pass/{}",
                arm.label()
            );
            let mut time = || frame().1;
            fixture::settle_timestamps(&mut time);
            b.iter_custom(|iters| fixture::device_time(iters, &mut time));
        });
    }
    group.finish();
}
