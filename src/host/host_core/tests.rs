use std::convert::Infallible;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Duration;

use glam::UVec2;

use crate::animation::motion_role::MotionRole;
use crate::damage::Damage;
use crate::diagnostics::DebugOverlayConfig;
use crate::gpu::device::gpu::Gpu;
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::gpu::frame::submission::Route;
use crate::gpu::surface::owned_target::OwnedTarget;
use crate::gpu::surface::present_damage::PresentDamage;
use crate::gpu::test_gpu::headless_test_gpu;
use crate::gpu::test_gpu::isolated_headless_test_gpu;
use crate::gpu::texel::TargetFormat;
use crate::host::host_core::HostCore;
use crate::host::host_options::HostOptions;
use crate::host::system_preferences::SystemPreferences;
use crate::icons::icon_set::IconSet;
use crate::icons::icon_table::IconTable;
use crate::icons::test_internals::ONE_COLOR;
use crate::internals::recorded_app;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::urect::URect;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::primitives::paint::shadow::Shadow;
use crate::shape::Shape;
use crate::shape::icon_paint::IconPaint;
use crate::shape::image_paint::ImagePaint;
use crate::shape::paint_animation::PaintAnimation;
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use crate::ui::assets::Assets;
use crate::ui::frame_report::{FramePaint, FrameProcessing};
use crate::ui::internals::Ui;
use crate::ui::window_frames::WindowFrames;
use crate::ui::window_frames::frame_spec::FrameSpec;
use crate::ui::window_frames::frame_spec::TargetKey;
use crate::ui::window_frames::presenter::built_frame::CpuFrame;
use crate::ui::window_frames::presenter::present_strategy::PresentStrategy;
use crate::ui::window_settings::WindowSettings;
use crate::ui::window_settings::test_internals::Under;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use crate::window::waker::Waker;
use crate::window::window_token::WindowToken;

/// What every test core is built with: bundled fonts, no GPU timing.
const OPTIONS: HostOptions = HostOptions::new(FontScope::Bundled);

impl HostCore {
    /// The frames of the window `token`, painting on the core's device, with no thread to wake it.
    fn open<A: 'static>(
        &mut self,
        token: WindowToken,
        strategy: PresentStrategy,
    ) -> WindowFrames<A> {
        let mut frames = self.cpu.open(token, strategy, None, Waker::idle());
        frames.attach(&self.device.backend);
        frames
    }
}

/// Two windows on one host render as two owners and read their own GPU samples: a submit
/// publishes into its own window's handle, so a window that has not drawn reads nothing. The
/// record of a frame builds its format's pipelines, ahead of its submit.
#[test]
fn each_window_reads_its_own_gpu_sample() {
    let gpu = headless_test_gpu();
    let mut core = HostCore::new(
        gpu.handles(),
        &OPTIONS,
        TextShaper::test_mono(),
        SystemPreferences::NONE,
    );
    let mut drawn = core.open(WindowToken(0), PresentStrategy::BackbufferCopy);
    let idle = core.open::<Infallible>(WindowToken(1), PresentStrategy::BackbufferCopy);
    assert_ne!(drawn.render_owner(), idle.render_owner());
    let size = UVec2::splat(16);
    let target = OwnedTarget::window(&gpu, "palantir.test.core", size, TargetFormat::RGBA8_SRGB);
    let spec = FrameSpec::at_rest(TargetKey::of(target.as_target()));
    let CpuFrame { built, .. } = drawn.paint(
        core.cpu.paint_ctx(&mut core.device),
        spec,
        &mut recorded_app(|_: &mut Ui| {}),
    );
    assert!(
        core.device.backend.has_format_pipelines(spec.target.format),
        "the record built the target format's pipelines, so the submit compiles none"
    );
    let _ = drawn.submit(
        &mut core.device.backend,
        target.as_target(),
        built.expect("a first frame paints"),
    );
    assert!(drawn.ui().gpu_pass_stats().last_main_pass_cpu().is_some());
    assert_eq!(idle.ui().gpu_pass_stats().last_main_pass_cpu(), None);
}

/// A frame has a target to reach when it draws something on a device that lives: a first frame
/// paints and changes the whole target; a still one holds the last frame on a swapchain, building
/// nothing, and copies it where the target holds nothing, changing the whole target; and past a
/// loss, a first frame reaches nothing.
#[test]
fn a_frame_submits_what_draws_on_a_device_that_lives() {
    let gpu = isolated_headless_test_gpu();
    let mut core = HostCore::new(
        gpu.handles(),
        &OPTIONS,
        TextShaper::test_mono(),
        SystemPreferences::NONE,
    );
    let target = OwnedTarget::window(
        &gpu,
        "palantir.test.core.submits",
        UVec2::splat(8),
        TargetFormat::RGBA8_SRGB,
    );
    let spec = FrameSpec::at_rest(TargetKey::of(target.as_target()));
    let mut app = recorded_app(|_: &mut Ui| {});
    for (token, strategy, still_damage) in [
        (WindowToken(0), PresentStrategy::DirectAdaptive, None),
        (
            WindowToken(1),
            PresentStrategy::BackbufferCopy,
            Some(PresentDamage::Whole),
        ),
    ] {
        let mut window = core.open(token, strategy);
        let CpuFrame { built, .. } =
            window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
        let built = core.device.to_submit(built).expect("a first frame paints");
        assert_eq!(
            window.submit(&mut core.device.backend, target.as_target(), built),
            PresentDamage::Whole,
            "{strategy:?}: first"
        );
        let CpuFrame { built, .. } =
            window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
        let built = core.device.to_submit(built);
        assert_eq!(
            built.map(|built| window.submit(&mut core.device.backend, target.as_target(), built)),
            still_damage,
            "{strategy:?}: still"
        );
        window.close(&mut core.device.backend);
    }

    gpu.lose();
    let mut window = core.open(WindowToken(2), PresentStrategy::DirectAdaptive);
    let CpuFrame { built, .. } = window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
    assert!(built.is_some(), "a first frame builds whole");
    assert!(core.device.to_submit(built).is_none(), "the device is lost");
}

/// A painted frame answers what it changed for its present: a 4-pixel tile at (10, 20) that turns
/// white or black. The first frame and the next, through a backbuffer the first left stale, change
/// the whole target; then a toggle changes its scissor alone, the tile padded by 2 pixels, (8, 18)
/// 8 × 8; a frame that outlines its damage and the frame after, which wipes the outline whole and
/// direct, the whole target, and so the next, as the backbuffer is stale again; then the scissor
/// again.
#[test]
fn a_painted_frame_answers_the_pixels_it_changed() {
    let gpu = headless_test_gpu();
    let mut core = HostCore::new(
        gpu.handles(),
        &OPTIONS,
        TextShaper::test_mono(),
        SystemPreferences::NONE,
    );
    let target = OwnedTarget::window(
        &gpu,
        "palantir.test.core.damage",
        UVec2::new(64, 48),
        TargetFormat::RGBA8_SRGB,
    );
    let spec = FrameSpec::at_rest(TargetKey::of(target.as_target()));
    let mut window = core.open(WindowToken(0), PresentStrategy::DirectAdaptive);
    let scissor = || PresentDamage::within(&[URect::new(8, 18, 8, 8)]);
    for (frame, (lit, outline, damage)) in [
        (false, false, PresentDamage::Whole),
        (true, false, PresentDamage::Whole),
        (false, false, scissor()),
        (true, true, PresentDamage::Whole),
        (false, false, PresentDamage::Whole),
        (true, false, PresentDamage::Whole),
        (false, false, scissor()),
    ]
    .into_iter()
    .enumerate()
    {
        window.edit_settings(|settings| {
            settings.debug_overlay = DebugOverlayConfig {
                damage_rect: outline,
                ..DebugOverlayConfig::default()
            }
        });
        let mut app = recorded_app(|ui: &mut Ui| {
            Panel::canvas()
                .id_salt("canvas")
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Block::new()
                        .id_salt("tile")
                        .at((10.0, 20.0))
                        .size(4.0)
                        .chrome(Chrome::new(if lit {
                            RgbaF32::WHITE
                        } else {
                            RgbaF32::BLACK
                        }))
                        .show(ui);
                });
        });
        let CpuFrame { built, .. } =
            window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
        assert_eq!(
            window.submit(
                &mut core.device.backend,
                target.as_target(),
                built.expect("a change paints")
            ),
            damage,
            "frame {frame}"
        );
    }
}

/// A debug mark goes with its flag, though nothing in the scene changes: after two plain frames,
/// which leave the backbuffer fresh, a tile turns white in a partial frame that marks the target.
/// With the flag off the window paints whole once, onto the pixels of a window that was never
/// marked, and then stands still.
#[test]
fn a_debug_mark_goes_with_its_flag() {
    const OFF: DebugOverlayConfig = DebugOverlayConfig {
        damage_rect: false,
        dim_undamaged: false,
        frame_stats: false,
    };
    const OUTLINE: DebugOverlayConfig = DebugOverlayConfig {
        damage_rect: true,
        ..OFF
    };
    const DIM: DebugOverlayConfig = DebugOverlayConfig {
        dim_undamaged: true,
        ..OFF
    };
    let gpu = headless_test_gpu();
    let tile = |ui: &mut Ui, lit: bool| {
        Panel::canvas()
            .id_salt("canvas")
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.4, 0.8)))
            .show(ui, |ui| {
                Block::new()
                    .id_salt("tile")
                    .at((10.0, 20.0))
                    .size(4.0)
                    .chrome(Chrome::new(if lit {
                        RgbaF32::WHITE
                    } else {
                        RgbaF32::BLACK
                    }))
                    .show(ui);
            });
    };
    let run = |strategy: PresentStrategy, overlay: DebugOverlayConfig| {
        let what = format!("{strategy:?}, {overlay:?}");
        let mut core = HostCore::new(
            gpu.handles(),
            &OPTIONS,
            TextShaper::test_mono(),
            SystemPreferences::NONE,
        );
        let mut window = core.open(WindowToken(0), strategy);
        let mut unmarked = core.open(WindowToken(1), strategy);
        let [target, reference] = ["marked", "unmarked"].map(|label| {
            OwnedTarget::window(&gpu, label, UVec2::new(64, 48), TargetFormat::RGBA8_SRGB)
        });
        let spec = FrameSpec::at_rest(TargetKey::of(target.as_target()));
        let mut frame = |window: &mut WindowFrames<Infallible>,
                         target: &OwnedTarget,
                         debug_overlay: DebugOverlayConfig,
                         record: &dyn Fn(&mut Ui)| {
            let mut app = Under {
                settings: WindowSettings {
                    debug_overlay,
                    ..WindowSettings::default()
                },
                record,
            };
            let CpuFrame { recorded, built } =
                window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
            let paint = recorded.report().paint;
            if let Some(built) = built {
                let _ = window.submit(&mut core.device.backend, target.as_target(), built);
            }
            paint
        };
        let lit = |ui: &mut Ui| tile(ui, true);
        // A direct frame leaves the backbuffer stale, so the frame after it paints that whole.
        let second = match strategy {
            PresentStrategy::DirectAdaptive => FramePaint::Full,
            PresentStrategy::BackbufferCopy | PresentStrategy::Retained => FramePaint::Partial,
        };

        assert_eq!(
            frame(&mut window, &target, OFF, &lit),
            FramePaint::Full,
            "{what}"
        );
        assert_eq!(
            frame(&mut window, &target, OFF, &|ui| tile(ui, false)),
            second,
            "{what}"
        );
        assert_eq!(
            frame(&mut window, &target, overlay, &lit),
            FramePaint::Partial,
            "{what}"
        );
        let marked = target.read_back();

        assert_eq!(
            frame(&mut window, &target, OFF, &lit),
            FramePaint::Full,
            "{what}"
        );
        let wiped = target.read_back();
        assert_eq!(
            frame(&mut window, &target, OFF, &lit),
            FramePaint::Skip,
            "{what}"
        );
        assert_eq!(target.read_back(), wiped, "{what}");

        let _ = frame(&mut unmarked, &reference, OFF, &lit);
        let bare = reference.read_back();
        assert_ne!(marked, bare, "{what}: the overlay marks the target");
        assert_eq!(wiped, bare, "{what}");
    };
    for strategy in [
        PresentStrategy::DirectAdaptive,
        PresentStrategy::BackbufferCopy,
        PresentStrategy::Retained,
    ] {
        for overlay in [OUTLINE, DIM] {
            run(strategy, overlay);
        }
    }
}

/// A closing window gives back to the backend the cutout tables its plan holds, and only its own:
/// two windows each plan a 400 × 300 shadow, radius 8 and blur 16, which pays for a table, so
/// each holds a use of the one key; once the first closes, the second's use alone is left.
#[test]
fn a_closing_window_gives_back_its_cutout_tables() {
    let gpu = headless_test_gpu();
    let mut core = HostCore::new(
        gpu.handles(),
        &OPTIONS,
        TextShaper::test_mono(),
        SystemPreferences::NONE,
    );
    let size = UVec2::splat(512);
    let spec = FrameSpec::at_rest(TargetKey {
        physical: size,
        format: TargetFormat::RGBA8_SRGB,
        gives_copy: true,
    });
    let mut app = recorded_app(|ui: &mut Ui| {
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                ui.add_shape(
                    Shape::rect()
                        .at(Rect::new(50.0, 50.0, 400.0, 300.0))
                        .corners(8.0),
                    Shadow {
                        color: RgbaF32::BLACK,
                        blur: 16.0,
                        ..Shadow::NONE
                    },
                );
            });
    });
    let mut windows = [
        core.open(WindowToken(0), PresentStrategy::BackbufferCopy),
        core.open(WindowToken(1), PresentStrategy::BackbufferCopy),
    ];
    for window in &mut windows {
        let _ = window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
    }
    let uses = |core: &mut HostCore| core.device.backend.cutout_placing().uses();
    assert_eq!(uses(&mut core), 2, "a use of the one key a window");
    let [first, _second] = windows;
    first.close(&mut core.device.backend);
    assert_eq!(uses(&mut core), 1, "the second window's use alone");
}

/// A new device's backend keeps what the old one was built with: the timing the host chose,
/// each way, and the one image store its registries write through.
#[test]
fn an_attach_keeps_the_timing_and_the_image_store() {
    for timing in [FrameTiming::Off, FrameTiming::On] {
        let first = isolated_headless_test_gpu();
        let mut options = OPTIONS;
        options.timing = timing;
        let mut core = HostCore::new(
            first.handles(),
            &options,
            TextShaper::test_mono(),
            SystemPreferences::NONE,
        );
        let store = Rc::clone(core.device.backend.image_store());
        first.lose();

        let second = isolated_headless_test_gpu();
        core.device.reopen(second.handles(), &mut core.cpu);

        assert_eq!(core.device.backend.frame_timing(), timing);
        assert!(Rc::ptr_eq(&store, core.device.backend.image_store()));
    }
}

/// A recovery reaches every window of a host, as the windowed host attaches all of them: after
/// a loss, each of two windows paints its own fill on the new device in its first frame.
#[test]
fn attaching_a_new_device_reaches_every_window() {
    const FILLS: [u32; 2] = [0xd23f7a, 0x2f6fd0];
    let size = UVec2::splat(8);
    let paint =
        |core: &mut HostCore, frames: &mut WindowFrames<Infallible>, gpu: &Gpu, fill: u32| {
            let target = OwnedTarget::window(
                gpu,
                "palantir.test.core.recover",
                size,
                TargetFormat::RGBA8_SRGB,
            );
            let mut app = recorded_app(|ui: &mut Ui| {
                Block::new()
                    .id_salt("fill")
                    .size(SizeSpec::FILL)
                    .chrome(Chrome::new(RgbaF32::hex(fill)))
                    .show(ui);
            });
            let CpuFrame { built, .. } = frames.paint(
                core.cpu.paint_ctx(&mut core.device),
                FrameSpec::at_rest(TargetKey::of(target.as_target())),
                &mut app,
            );
            let _ = frames.submit(
                &mut core.device.backend,
                target.as_target(),
                built.expect("the fill paints"),
            );
            let SrgbaU8 { r, g, b, .. } = target.read_back().texel(UVec2::new(4, 4));
            u32::from_be_bytes([0, r, g, b])
        };

    let first = isolated_headless_test_gpu();
    let mut core = HostCore::new(
        first.handles(),
        &OPTIONS,
        TextShaper::test_mono(),
        SystemPreferences::NONE,
    );
    let mut windows = [
        core.open(WindowToken(0), PresentStrategy::BackbufferCopy),
        core.open(WindowToken(1), PresentStrategy::BackbufferCopy),
    ];
    for (window, fill) in windows.iter_mut().zip(FILLS) {
        assert_eq!(paint(&mut core, window, &first, fill), fill);
    }
    first.lose();

    let second = isolated_headless_test_gpu();
    core.device.reopen(second.handles(), &mut core.cpu);
    for window in &mut windows {
        window.attach(&core.device.backend);
    }
    for (window, fill) in windows.iter_mut().zip(FILLS) {
        assert_eq!(paint(&mut core, window, &second, fill), fill);
    }
}

/// Two windows of one backend take turns, each painting a partial frame between the other's:
/// the backend's one quad stream, with its pre-clear, and its pipelines serve each window's
/// frame alone, so each target shows its own fill around its own block, never the other's.
#[test]
fn two_windows_take_turns_on_one_backend() {
    const FILLS: [u32; 2] = [0xd2_3f7a, 0x2f_6fd0];
    const BLOCKS: [[u32; 2]; 2] = [[0x10_a050, 0xe0_c020], [0x60_20e0, 0x20_e0e0]];
    let size = UVec2::splat(32);
    let gpu = isolated_headless_test_gpu();
    let mut core = HostCore::new(
        gpu.handles(),
        &OPTIONS,
        TextShaper::test_mono(),
        SystemPreferences::NONE,
    );
    let mut windows = [
        core.open(WindowToken(0), PresentStrategy::BackbufferCopy),
        core.open(WindowToken(1), PresentStrategy::BackbufferCopy),
    ];
    let targets = [0, 1].map(|_| {
        OwnedTarget::window(
            &gpu,
            "palantir.test.core.turns",
            size,
            TargetFormat::RGBA8_SRGB,
        )
    });
    let rgb = |target: &OwnedTarget, x: u32, y: u32| {
        let SrgbaU8 { r, g, b, .. } = target.read_back().texel(UVec2::new(x, y));
        u32::from_be_bytes([0, r, g, b])
    };
    for round in 0..3 {
        for (i, (window, target)) in windows.iter_mut().zip(&targets).enumerate() {
            let block = (round > 0).then(|| BLOCKS[i][round - 1]);
            let mut app = recorded_app(|ui: &mut Ui| {
                Panel::canvas()
                    .id_salt("fill")
                    .size(SizeSpec::FILL)
                    .chrome(Chrome::new(RgbaF32::hex(FILLS[i])))
                    .show(ui, |ui| {
                        if let Some(block) = block {
                            Block::new()
                                .id_salt("block")
                                .at((2.0, 2.0))
                                .size(4.0)
                                .chrome(Chrome::new(RgbaF32::hex(block)))
                                .show(ui);
                        }
                    });
            });
            let spec = FrameSpec::at_rest(TargetKey::of(target.as_target()));
            let CpuFrame { built, .. } =
                window.paint(core.cpu.paint_ctx(&mut core.device), spec, &mut app);
            let built = built.expect("a copy or a paint");
            if round == 2 {
                let path = built.path().expect("a new block paints");
                assert_eq!(path.route, Route::ViaBackbuffer);
                assert!(
                    matches!(path.plan.damage, Damage::Partial(_)),
                    "window {i} repaints its block alone: {path:?}"
                );
            }
            let _ = window.submit(&mut core.device.backend, target.as_target(), built);
            assert_eq!(
                rgb(target, 20, 20),
                FILLS[i],
                "window {i} round {round}: its fill"
            );
            if let Some(block) = block {
                assert_eq!(
                    rgb(target, 3, 3),
                    block,
                    "window {i} round {round}: its block"
                );
            }
        }
    }
}

/// Two windows of one app on one backend, 16 × 16 px each.
struct Pair {
    core: HostCore,
    assets: Assets,
    windows: [WindowFrames<Infallible>; 2],
    targets: [OwnedTarget; 2],
}

impl Pair {
    fn new() -> Self {
        let gpu = headless_test_gpu();
        let mut core = HostCore::new(
            gpu.handles(),
            &OPTIONS,
            TextShaper::test_mono(),
            SystemPreferences::NONE,
        );
        let windows =
            [0, 1].map(|token| core.open(WindowToken(token), PresentStrategy::BackbufferCopy));
        let targets = [0, 1].map(|_| {
            OwnedTarget::window(
                &gpu,
                "palantir.test.core.pair",
                UVec2::splat(16),
                TargetFormat::RGBA8_SRGB,
            )
        });
        Self {
            assets: Assets::new(core.cpu.resources.clone()),
            core,
            windows,
            targets,
        }
    }

    fn frame(
        &mut self,
        window: usize,
        now: Duration,
        app: &mut impl Fn(&mut Ui),
    ) -> FrameProcessing {
        let target = self.targets[window].as_target();
        let spec = FrameSpec {
            now,
            ..FrameSpec::at_rest(TargetKey::of(target))
        };
        let frames = &mut self.windows[window];
        let CpuFrame { recorded, built } = frames.paint(
            self.core.cpu.paint_ctx(&mut self.core.device),
            spec,
            &mut recorded_app(app),
        );
        if let Some(built) = built {
            let _ = frames.submit(&mut self.core.device.backend, target, built);
        }
        recorded.processing
    }
}

/// An icon set one window replaces is gone from the backend while the other window's retained tree
/// still turns an icon of it: that window's next step runs the app, which draws the new set, and
/// the step after paints alone again.
#[test]
fn a_replaced_icon_set_stops_no_window_that_turns_it() {
    let table = || IconTable::from_svgs([("mark", ONE_COLOR)]).unwrap();
    let mut pair = Pair::new();
    let mut held = pair.assets.load_icons(table());
    let spinner = |icons: &IconSet| {
        let mark = icons.by_name("mark").unwrap();
        move |ui: &mut Ui| {
            ui.add_shape(Shape::rect(), IconPaint::new(mark))
                .unwrap()
                .animate(PaintAnimation::turn(0.0, 1.0).with_motion(MotionRole::Essential));
        }
    };
    let step = Duration::from_millis(100);
    assert_eq!(
        pair.frame(1, Duration::ZERO, &mut spinner(&held)),
        FrameProcessing::SingleLayout
    );
    assert_eq!(
        pair.frame(1, step, &mut spinner(&held)),
        FrameProcessing::PaintOnly
    );
    held = pair.assets.load_icons(table());
    pair.frame(0, step, &mut |_| {});
    assert_eq!(
        pair.frame(1, step * 2, &mut spinner(&held)),
        FrameProcessing::SingleLayout
    );
    assert_eq!(
        pair.frame(1, step * 3, &mut spinner(&held)),
        FrameProcessing::PaintOnly
    );
}

/// An image one window updates changes in the other at its caret's next step, over the whole image
/// and not under the caret alone: red under a caret at (4, 4), 2 × 8, blinking each 500 ms, turns
/// blue at (12, 12) too.
#[test]
fn an_updated_image_changes_in_a_window_that_only_blinks() {
    let solid = |hex: u32| {
        let mut image = Image::blank(UVec2::ONE);
        image.texels_mut().fill(SrgbaU8::hex(hex));
        image
    };
    let mut pair = Pair::new();
    let image = pair.assets.load_image(&solid(0xff_0000)).unwrap();
    let half = Duration::from_millis(500);
    let mut field = |ui: &mut Ui| {
        ui.add_shape(Shape::rect(), ImagePaint::new(image.clone()));
        ui.add_shape(
            Shape::rect().at(Rect::new(4.0, 4.0, 2.0, 8.0)),
            RgbaF32::WHITE,
        )
        .unwrap()
        .animate(
            PaintAnimation::alpha(0.0, 1.0)
                .with_period(half * 2)
                .with_steps(NonZeroU32::new(2).unwrap()),
        );
    };
    let far = |pair: &Pair| pair.targets[1].read_back().texel(UVec2::splat(12));
    pair.frame(1, Duration::ZERO, &mut field);
    assert_eq!(
        pair.frame(1, half, &mut field),
        FrameProcessing::PaintOnly,
        "a caret's step"
    );
    assert_eq!(far(&pair), SrgbaU8::hex(0xff_0000));
    pair.frame(0, half, &mut |_| image.update(&solid(0x00_00ff)).unwrap());
    pair.frame(1, half * 2, &mut field);
    assert_eq!(far(&pair), SrgbaU8::hex(0x00_00ff));
}
