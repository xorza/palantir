//! What a host builds ahead of its frames, on a worker.

use std::convert::Infallible;
use std::sync::mpsc::{self, Sender};

use glam::{UVec2, Vec2};

use crate::host::host_core::HostCore;
use crate::host::host_core::tests::OPTIONS;
use crate::host::system_preferences::SystemPreferences;
use crate::host::window_frames::WindowFrames;
use crate::host::window_frames::frame_spec::{FrameSpec, TargetKey};
use crate::host::window_frames::presenter::built_frame::CpuFrame;
use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
use palantir_core::internals::Ui;
use palantir_core::parts::{Worker, assets};
use palantir_core::suite_internals::{ONE_COLOR, Under};
use palantir_core::{
    Chrome, ClipMode, ColorScheme, Configure, DebugOverlayConfig, EffectName, EffectPaint,
    EffectSource, Gradient, IconPaint, IconTable, Image, ImagePaint, Material, Mesh, MotionRole,
    PaintAnimation, Rect, RgbaF32, Shadow, Shape, SizeSpec, SrgbaU8, Stroke, TextShaper,
    WindowSettings, WindowToken,
};
use palantir_render::internals::{
    Clipping, HiddenFragments, ShapeForm, TestGpu, isolated_headless_test_gpu,
};
use palantir_render::parts::{AheadBuilds, OwnedTarget};
use palantir_render::{Gpu, TargetFormat};
use palantir_widgets::{Canvas, Theme};

const FORMAT: TargetFormat = TargetFormat::RGBA8_SRGB;

/// `gpu`'s handles as a device that shades what a frame hides, so every device draws through the
/// same 14 pipelines, two halves each.
fn shaded(gpu: &TestGpu) -> Gpu {
    let mut handles = gpu.handles();
    handles.hide_fragments_as(HiddenFragments::Shaded);
    handles
}

/// Whether a host on `gpu` leaves builds to a worker: not on OpenGL, whose one context a build
/// holds from the frame, so that host builds up front as one with no worker does.
fn takes_worker(gpu: &TestGpu) -> bool {
    gpu.device().adapter_info().backend != wgpu::Backend::Gl
}

/// A window of a host, its app and its target.
struct Rig {
    core: HostCore,
    window: WindowFrames<Infallible>,
    target: OwnedTarget,
}

impl Rig {
    fn new(gpu: &TestGpu, ahead: AheadBuilds) -> Self {
        let mut core = HostCore::new(
            shaded(gpu),
            &OPTIONS,
            TextShaper::test_mono(),
            SystemPreferences::NONE,
            ahead,
        );
        let mut window = core.open(WindowToken(0), PresentStrategy::BackbufferCopy);
        // The window knows the stock widgets' look, as one that showed a widget does.
        for scheme in ColorScheme::ALL {
            window
                .set_scheme_theme(scheme, Theme::stock(scheme))
                .unwrap();
        }
        Self {
            window,
            target: Self::target(gpu),
            core,
        }
    }

    fn target(gpu: &TestGpu) -> OwnedTarget {
        OwnedTarget::window(gpu, "palantir.test.ahead", UVec2::splat(96), FORMAT)
    }

    fn reopen(&mut self, gpu: &TestGpu) {
        self.core.device.reopen(shaded(gpu), &mut self.core.cpu);
        self.window.attach(&self.core.device.backend);
        self.target = Self::target(gpu);
    }

    fn frame(&mut self, settings: WindowSettings, record: impl Fn(&mut Ui)) -> Image {
        let target = self.target.as_target();
        let CpuFrame { built, .. } = self.window.paint(
            self.core.cpu.paint_ctx(&mut self.core.device),
            FrameSpec::at_rest(TargetKey::of(target)),
            &mut Under { settings, record },
        );
        let built = built.expect("each frame draws another scene");
        let _ = self
            .window
            .submit(&mut self.core.device.backend, target, built);
        self.target.read_back()
    }

    fn one_box(&mut self) -> Image {
        self.frame(WindowSettings::default(), |ui: &mut Ui| {
            ui.add_shape(
                Shape::rect().at(Rect::new(4.0, 4.0, 8.0, 8.0)),
                RgbaF32::WHITE,
            );
        })
    }

    /// Everything the pipelines of a format draw, in a rounded clip, under the outline of the
    /// damage, which takes no clip.
    fn everything(&mut self) -> Image {
        let settings = WindowSettings {
            debug_overlay: DebugOverlayConfig {
                damage_rect: true,
                ..DebugOverlayConfig::default()
            },
            ..WindowSettings::default()
        };
        let mut assets = assets::new(self.core.cpu.resources.clone());
        let icons = assets.load_icons(IconTable::from_svgs([("mark", ONE_COLOR)]).unwrap());
        let mark = icons.by_name("mark").unwrap();
        let mut texels = Image::blank(UVec2::ONE);
        texels.texels_mut().fill(SrgbaU8::hex(0x2f_6fd0));
        let image = assets.load_image(&texels).unwrap();
        let mut mesh = Mesh::with_capacity(3, 3);
        let [a, b, c] = [(4.0, 60.0), (24.0, 60.0), (4.0, 80.0)]
            .map(|(x, y)| mesh.add_vertex(Vec2::new(x, y), RgbaF32::WHITE));
        mesh.add_triangle(a, b, c);
        let triangle = |x: f32, y: f32| {
            let at = Vec2::new(x, y);
            Shape::triangle(at, at + Vec2::X * 16.0, at + Vec2::Y * 16.0)
        };
        self.frame(settings, |ui: &mut Ui| {
            let gradient = || Gradient::horizontal([RgbaF32::WHITE, RgbaF32::BLACK]);
            Canvas::new()
                .id_salt("clip")
                .size(SizeSpec::FILL)
                .chrome(Chrome::rounded(RgbaF32::hex(0x4c_d3ff), 12.0))
                .clip(ClipMode::Rounded)
                .show(ui, |canvas| {
                    // A sharp box: the general shadow with no blur, then the tables, then the wide
                    // ones from a σ of 4 px.
                    let ui = canvas.ui();
                    for (y, blur) in [(44.0, 0.0), (60.0, 2.0), (76.0, 10.0)] {
                        ui.add_shape(
                            Shape::rect().at(Rect::new(48.0, y, 40.0, 8.0)),
                            Shadow {
                                color: RgbaF32::BLACK,
                                blur,
                                ..Shadow::NONE
                            },
                        );
                    }
                    ui.add_shape(
                        Shape::rect().at(Rect::new(4.0, 4.0, 16.0, 16.0)),
                        gradient(),
                    );
                    ui.add_shape(triangle(24.0, 4.0), RgbaF32::BLACK);
                    ui.add_shape(triangle(44.0, 4.0), gradient());
                    ui.add_shape(Shape::mesh(&mesh), RgbaF32::WHITE);
                    ui.add_shape(
                        Shape::rect().at(Rect::new(4.0, 24.0, 16.0, 16.0)),
                        ImagePaint::new(image.clone()),
                    );
                    ui.add_shape(
                        Shape::circle().at(Rect::new(24.0, 24.0, 16.0, 16.0)),
                        ImagePaint::new(image.clone()),
                    );
                    ui.add_shape(triangle(44.0, 24.0), ImagePaint::new(image.clone()));
                    ui.add_shape(
                        Shape::line(Vec2::new(64.0, 4.0), Vec2::new(90.0, 30.0)),
                        Stroke::new(RgbaF32::BLACK, 3.0),
                    );
                    ui.add_shape(
                        Shape::rect().at(Rect::new(28.0, 60.0, 12.0, 12.0)),
                        IconPaint::new(mark),
                    )
                    .unwrap()
                    .animate(PaintAnimation::turn(0.1, 1.0).with_motion(MotionRole::Essential));
                });
        })
    }

    fn load(&self, name: EffectName<()>, rgb: &str) {
        let text = format!(
            "fn effect(input: EffectInput) -> EffectOutput {{
                return effect_over(vec4<f32>({rgb}, 1.0));
            }}"
        );
        assets::new(self.core.cpu.resources.clone())
            .load_effect(name, EffectSource::new(text).prebuild(true))
            .unwrap();
    }

    fn effect(&mut self, name: EffectName<()>) -> SrgbaU8 {
        let image = self.frame(WindowSettings::default(), |ui: &mut Ui| {
            ui.add_shape(Shape::rect(), EffectPaint::new(name, ()));
        });
        image.texel(UVec2::splat(48))
    }

    /// The gradient of a box under a blur.
    fn blur(&mut self) -> Image {
        self.frame(WindowSettings::default(), |ui: &mut Ui| {
            ui.add_shape(
                Shape::rect(),
                Gradient::horizontal([RgbaF32::WHITE, RgbaF32::BLACK]),
            );
            ui.add_shape(Shape::rect(), Material::blur(3.0));
        })
    }

    /// Whether each effect's box is built, the half `clipping` binds.
    fn effects(&self, clipping: Clipping) -> Vec<bool> {
        let store = self.core.device.backend.effect_store();
        store.built_effects(ShapeForm::Box, clipping)
    }

    fn build_ahead(&mut self, worker: &Worker) {
        let effects = self.core.cpu.resources.effects();
        self.core.device.backend.build_ahead(effects, worker);
    }

    fn built(&self) -> usize {
        self.core.device.backend.format_pipelines(FORMAT).built()
    }
}

/// Have `worker` wait until the sender is used or dropped.
fn hold(worker: &Worker) -> Sender<()> {
    let (release, held) = mpsc::channel::<()>();
    worker.start(move || {
        let _ = held.recv();
    });
    release
}

/// Wait until `worker` ran all it has.
fn drain(worker: &Worker) {
    let (done, ends) = mpsc::channel();
    worker.start(move || done.send(()).unwrap());
    ends.recv().unwrap();
}

/// With a worker, a first frame waits for the one pipeline it draws through, where a host with
/// none builds the common 20 first. The next draws what a host with all of it built draws, while
/// the builds all wait and while they run, and the worker then has all 28. A new device starts
/// over: its first frame, clipped under an outline that is not, builds the clipped half of all 14
/// and that box's other. OpenGL builds the 20 first, then the clipped half of the 4 rare ones as
/// they are drawn.
#[test]
fn a_worker_builds_what_no_frame_drew() {
    let gpu = isolated_headless_test_gpu();
    let mut plain = Rig::new(&gpu, AheadBuilds::UpFront);
    let one_box = plain.one_box();
    assert_eq!(plain.built(), 20);
    let everything = plain.everything();
    assert_eq!(plain.built(), 24);
    let (first, drawn, all) = if takes_worker(&gpu) {
        (1, 15, 28)
    } else {
        (20, 24, 24)
    };

    for held in [true, false] {
        let worker = Worker::new("test-worker");
        let release = held.then(|| hold(&worker));
        let mut rig = Rig::new(&gpu, AheadBuilds::OnWorker);
        assert_eq!(rig.one_box(), one_box, "held: {held}");
        assert_eq!(rig.built(), first, "held: {held}");
        rig.build_ahead(&worker);
        assert_eq!(rig.everything(), everything, "held: {held}");
        if held {
            assert_eq!(rig.built(), drawn, "the worker began none");
        }
        drop(release);
        drain(&worker);
        assert_eq!(rig.built(), all, "held: {held}");

        let next = isolated_headless_test_gpu();
        rig.reopen(&next);
        assert_eq!(rig.everything(), everything, "held: {held}");
        assert_eq!(rig.built(), drawn, "what the frame drew alone");
        rig.build_ahead(&worker);
        drain(&worker);
        assert_eq!(rig.built(), all, "held: {held}");
    }
}

/// What a load or a theme wants waits for the worker, and a frame that draws some of it first
/// builds that alone: blue (id 4) in the half it binds, then the frost (2) the stock themes wear,
/// with the blur's five passes, for the pixels of a host that built all up front. Red (5) reloads
/// as green while its old build waits: the worker builds the new text alone, which the next frame
/// draws. OpenGL has all that is wanted from the first frame on.
#[test]
fn a_frame_draws_an_effect_the_worker_has_yet_to_build() {
    const BLUE: EffectName<()> = EffectName::named("blue").expect("the name fits");
    const RED: EffectName<()> = EffectName::named("red").expect("the name fits");
    let gpu = isolated_headless_test_gpu();
    let mut plain = Rig::new(&gpu, AheadBuilds::UpFront);
    let blurred = plain.blur();
    let wanted = [false, false, true, false, true, true];
    let takes_worker = takes_worker(&gpu);
    let so_far = |drawn: [bool; 6]| if takes_worker { drawn } else { wanted };

    let worker = Worker::new("test-worker");
    let release = hold(&worker);
    let mut rig = Rig::new(&gpu, AheadBuilds::OnWorker);
    rig.load(BLUE, "0.0, 0.0, 1.0");
    rig.load(RED, "1.0, 0.0, 0.0");
    rig.one_box();
    assert_eq!(rig.effects(Clipping::Off), so_far([false; 6]));
    rig.build_ahead(&worker);

    assert_eq!(rig.effect(BLUE), SrgbaU8::rgb(0, 0, 255));
    let blue = so_far([false, false, false, false, true, false]);
    assert_eq!(rig.effects(Clipping::Off), blue);
    assert_eq!(rig.effects(Clipping::On), so_far([false; 6]));
    let passes = if takes_worker { 0 } else { 5 };
    assert_eq!(rig.core.device.backend.blur_passes_built(), passes);
    assert_eq!(rig.blur(), blurred);
    let drawn = so_far([false, false, true, false, true, false]);
    assert_eq!(rig.effects(Clipping::Off), drawn);
    assert_eq!(rig.core.device.backend.blur_passes_built(), 5);

    rig.load(RED, "0.0, 1.0, 0.0");
    rig.one_box();
    rig.build_ahead(&worker);
    assert_eq!(rig.effects(Clipping::Off), drawn);
    drop(release);
    drain(&worker);
    assert_eq!(rig.effects(Clipping::Off), wanted);
    assert_eq!(rig.effects(Clipping::On), wanted);
    assert_eq!(rig.effect(RED), SrgbaU8::rgb(0, 255, 0));
}

/// Each of 20 effects marked to prebuild is built once the worker is through, though their 40 jobs
/// queue at once behind the format's own.
#[test]
fn every_prebuilt_effect_is_built_ahead() {
    let gpu = isolated_headless_test_gpu();
    let worker = Worker::new("test-worker");
    let release = hold(&worker);
    let mut rig = Rig::new(&gpu, AheadBuilds::OnWorker);
    for number in 0..20 {
        let name = format!("e{number}").leak();
        rig.load(EffectName::named(name).unwrap(), "1.0, 0.0, 0.0");
    }
    rig.one_box();
    rig.build_ahead(&worker);
    drop(release);
    drain(&worker);
    // The stock four come first, of which the themes wear the frost (2).
    let mut wanted = vec![false, false, true, false];
    wanted.extend([true; 20]);
    assert_eq!(rig.effects(Clipping::Off), wanted);
    assert_eq!(rig.effects(Clipping::On), wanted);
}

/// The quad that dims what a partial frame left takes no clip in a frame whose draws take one: a
/// whole frame of one clipped box builds the clipped half alone, and the partial one that recolors
/// the box and dims the rest the other half too. OpenGL has the 20 throughout.
#[test]
fn a_partial_frame_builds_the_quad_it_dims_by() {
    let gpu = isolated_headless_test_gpu();
    let mut rig = Rig::new(&gpu, AheadBuilds::OnWorker);
    let settings = WindowSettings {
        debug_overlay: DebugOverlayConfig {
            dim_undamaged: true,
            ..DebugOverlayConfig::default()
        },
        ..WindowSettings::default()
    };
    let takes_worker = takes_worker(&gpu);
    for (color, built) in [(RgbaF32::WHITE, 1), (RgbaF32::BLACK, 2)] {
        rig.frame(settings.clone(), |ui: &mut Ui| {
            Canvas::new()
                .id_salt("clip")
                .size(SizeSpec::FILL)
                .chrome(Chrome::rounded(RgbaF32::hex(0x4c_d3ff), 12.0))
                .clip(ClipMode::Rounded)
                .show(ui, |canvas| {
                    canvas
                        .ui()
                        .add_shape(Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)), color);
                });
        });
        assert_eq!(rig.built(), if takes_worker { built } else { 20 });
    }
}
