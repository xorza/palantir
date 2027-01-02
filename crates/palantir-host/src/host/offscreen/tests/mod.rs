//! The offscreen host's frames, targets and screenshots.

use std::cell::Cell;

use super::*;
use glam::UVec2;

use crate::host::headless_window::record_window_commands;
use crate::host::window_frames::WindowFrames;
use crate::host::window_frames::frame_spec::{FrameSpec, TargetKey};
use crate::host::window_frames::presenter::built_frame::{BuiltFrame, CpuFrame};
use crate::host::window_frames::presenter::present_facts::PaintPath;
use crate::host::window_frames::window_spec::WindowSpec;
use crate::internals::recorded_app;
use palantir_core::internals::{Ui, panic_probe};
use palantir_core::parts::{Damage, HostFacts, UiResources, WindowCommands};
use palantir_core::{
    Chrome, Configure, CursorIcon, DebugOverlayConfig, Material, PaintAnimation, PaintRepeat, Rect,
    RgbaF32, Screenshot, ScreenshotError, Shape, Sizing, SrgbaU8, TextShaper, Waker, WindowConfig,
};
use palantir_render::internals::{GroupCloses, headless_test_gpu};
use palantir_render::parts::{RenderOwners, Route};
use palantir_widgets::{Block, Canvas};

impl OffscreenHost {
    /// The frame `target` describes at the host's time, as [`Self::frame`] runs it.
    fn spec(&self, target: RenderTarget<'_>) -> FrameSpec {
        self.window.spec(TargetKey::of(target), self.time.now())
    }

    /// The CPU half of a frame that paints, for a test of a frame that is never presented.
    fn record(&mut self, spec: FrameSpec, app: &mut impl App<Action = Infallible>) -> CpuFrame<'_> {
        self.window
            .frames
            .paint(self.window.cpu.paint_ctx(&mut self.device), spec, app)
    }

    /// Both halves of a frame onto `target`, with `between` run after the first.
    fn halves<R>(
        &mut self,
        target: RenderTarget<'_>,
        app: &mut impl App<Action = Infallible>,
        between: impl FnOnce(Option<&BuiltFrame<'_>>, &WindowFrames<Infallible>) -> R,
    ) -> R {
        let spec = self.spec(target);
        let CpuFrame { built, .. } =
            self.window
                .frames
                .paint(self.window.cpu.paint_ctx(&mut self.device), spec, app);
        let read = between(built.as_ref(), &self.window.frames);
        if let Some(built) = built {
            let _ = self
                .window
                .frames
                .submit(&mut self.device.backend, target, built);
        }
        read
    }

    /// A frame's path onto `target`, `None` where it draws nothing.
    fn frame_path(
        &mut self,
        target: RenderTarget<'_>,
        app: &mut impl App<Action = Infallible>,
    ) -> Option<PaintPath> {
        self.halves(target, app, |built, _| built.and_then(BuiltFrame::path))
    }

    /// Why the groups of the most recent [`OffscreenHost::frame`]'s draw list closed.
    fn group_closes(&self) -> GroupCloses {
        self.window.cpu.frontend.group_closes()
    }
}

/// The frames of this host's one window as it opens them, over `shared`, on a stream with no
/// device.
fn frames(token: WindowToken, shared: &UiResources) -> WindowFrames<Infallible> {
    let spec = WindowSpec {
        token,
        owner: RenderOwners::default().reserve(),
        strategy: PresentStrategy::BackbufferCopy,
        opens_at: None,
        facts: HostFacts::default(),
        waker: Waker::idle(),
    };
    WindowFrames::new(spec, shared)
}

/// A host with no window lifecycle keeps the *levels* the recorder reads back over a quiet frame,
/// and records no command.
#[test]
fn a_quiet_frame_records_no_command_and_keeps_the_cursor() {
    let shared = UiResources::isolated_mono();
    let mut quiet = frames(WindowToken(1), &shared);
    quiet.ui_mut().set_cursor(CursorIcon::Text);
    let mut commands = WindowCommands::default();

    record_window_commands(&mut quiet, &mut commands);

    assert!(commands.as_slice().is_empty());
    assert_eq!(
        quiet.ui().cursor(),
        CursorIcon::Text,
        "a level the host cannot apply is still the one the app set",
    );
}

/// A frame's opens and closes are recorded in the order called, and the next frame's replace
/// them: a quiet frame after leaves none.
#[test]
fn a_frame_records_its_window_commands_and_the_next_replaces_them() {
    let shared = UiResources::isolated_mono();
    let mut host = frames(WindowToken(1), &shared);
    let mut commands = WindowCommands::default();
    host.command(|commands| {
        commands.open_window(WindowToken(9), WindowConfig::new("other"));
        commands.close_window(WindowToken(4));
    });

    record_window_commands(&mut host, &mut commands);
    assert_eq!(
        commands.as_slice(),
        [
            WindowCommand::Open {
                token: WindowToken(9),
                config: WindowConfig::new("other"),
            },
            WindowCommand::Close(WindowToken(4))
        ]
    );

    record_window_commands(&mut host, &mut commands);
    assert!(commands.as_slice().is_empty(), "{commands:?}");
}

/// A frame asked for runs the app where the next would only step an animation, and the host reads what the app copied: one
/// thing at a time, as a clipboard holds.
#[test]
fn a_frame_is_asked_for_and_the_clipboard_read() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .time(OffscreenTime::Manual)
        .build();
    let texture = gpu.target("palantir.offscreen.asked", UVec2::new(8, 8));
    let half = Duration::from_millis(500);
    let records = Cell::new(0);
    let mut app = recorded_app(|ui: &mut Ui| {
        records.set(records.get() + 1);
        ui.add_shape(Shape::rect(), RgbaF32::WHITE).animate(
            PaintAnimation::alpha(0.0, 1.0)
                .with_period(half * 2)
                .with_steps(NonZeroU32::new(2).unwrap())
                .with_repeat(PaintRepeat::Settle {
                    started_at: Duration::ZERO,
                    after: Duration::MAX,
                }),
        );
    });
    for (step, asked) in [(0, false), (1, false), (2, true), (3, false)] {
        records.set(0);
        host.set_time(half * step);
        if asked {
            host.request_repaint();
        }
        host.frame(texture.as_target(), &mut app);
        assert_eq!(records.get() > 0, asked || step == 0, "step {step}");
    }

    assert_eq!(host.clipboard_text(), Ok(None));
    assert_eq!(host.clipboard_image(), Ok(None));
    host.command(|commands| commands.copy_text("words"));
    assert_eq!(host.clipboard_text(), Ok(Some("words".to_owned())));
    assert_eq!(host.clipboard_image(), Ok(None));
    let image = Image::from_srgba8(UVec2::ONE, vec![1, 2, 3, 4]).unwrap();
    host.command(|commands| commands.copy_image(image.clone()));
    assert_eq!(host.clipboard_text(), Ok(None));
    assert_eq!(host.clipboard_image(), Ok(Some(image)));
}

/// The host has no window lifecycle: what a painted frame opens and closes is there for the app to
/// read after it.
#[test]
fn a_painted_frame_leaves_its_window_commands_to_read() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .build();
    let texture = gpu.target("palantir.offscreen.commands", UVec2::new(8, 8));
    host.frames_mut().command(|commands| {
        commands.open_window(WindowToken(1), WindowConfig::new("other"));
        commands.close_window(WindowToken(2));
    });
    host.frame(texture.as_target(), &mut recorded_app(|_: &mut Ui| {}));
    assert_eq!(
        host.window_commands(),
        [
            WindowCommand::Open {
                token: WindowToken(1),
                config: WindowConfig::new("other"),
            },
            WindowCommand::Close(WindowToken(2))
        ]
    );
}

/// A manual host stamps each frame with the time it was moved to: a wake asked for 1 s on
/// is due at 2 s + 1 s = 3 s after `set_time(2 s)`, and at 3.5 s + 1 s = 4.5 s after a further
/// `advance(1.5 s)`, which passes the 3 s one.
#[test]
fn a_manual_host_stamps_frames_with_the_time_it_was_moved_to() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .time(OffscreenTime::Manual)
        .build();
    let texture = gpu.target("palantir.offscreen.time", UVec2::new(8, 8));
    let mut app = recorded_app(|ui: &mut Ui| ui.request_repaint_after(Duration::from_secs(1)));
    let mut wake = |host: &mut OffscreenHost| host.frame(texture.as_target(), &mut app).repaint_at;
    assert_eq!(
        wake(&mut host),
        Some(Duration::from_secs(1)),
        "it starts at zero"
    );
    host.set_time(Duration::from_secs(2));
    assert_eq!(wake(&mut host), Some(Duration::from_secs(3)));
    host.advance(Duration::from_millis(1500));
    assert_eq!(wake(&mut host), Some(Duration::from_millis(4500)));

    let mut realtime = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .build();
    panic_probe::assert_panics_with("OffscreenTime::Manual", || {
        realtime.advance(Duration::from_secs(1));
    });
}

/// A retained target's partial frame paints into the target, loading what it holds: a pixel
/// the frame does not damage keeps what was written into the texture after the last frame,
/// so nothing cleared or copied over it, and the damaged 4 × 4 block takes its new color. A
/// still frame then presents nothing.
#[test]
fn a_retained_partial_frame_repaints_the_target_in_place() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .retained_target(true)
        .build();
    host.set_window_bg(RgbaF32::BLACK);
    let texture = gpu.target("palantir.offscreen.retained", UVec2::new(32, 8));
    let color = Cell::new(RgbaF32::WHITE);
    let mut app = recorded_app(|ui: &mut Ui| {
        Block::new()
            .id_salt("tile")
            .size(4.0)
            .chrome(Chrome::new(color.get()))
            .show(ui);
    });
    let mut frame = |host: &mut OffscreenHost| host.frame_path(texture.as_target(), &mut app);
    let path = frame(&mut host).expect("the first frame paints");
    assert_eq!(path.route, Route::Direct);
    assert_eq!(path.plan.damage, Damage::Full);
    gpu.queue().write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: texture.texture(),
            mip_level: 0,
            origin: wgpu::Origin3d { x: 30, y: 6, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        &[0, 255, 0, 255],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    color.set(RgbaF32::new(1.0, 0.0, 0.0, 1.0));
    let path = frame(&mut host).expect("a change paints");
    assert_eq!(path.route, Route::Direct);
    assert!(matches!(path.plan.damage, Damage::Partial(_)));
    let image = texture.read_back();
    assert_eq!(
        image.texel(UVec2::new(1, 1)),
        SrgbaU8::rgb(255, 0, 0),
        "the damaged block"
    );
    assert_eq!(
        image.texel(UVec2::new(30, 6)),
        SrgbaU8::rgb(0, 255, 0),
        "the kept marker"
    );
    assert_eq!(
        image.texel(UVec2::new(20, 2)),
        SrgbaU8::rgb(0, 0, 0),
        "the kept clear"
    );
    assert_eq!(frame(&mut host), None, "a still frame");
}

/// A retained target never keeps a damage outline: with the outline on, a partial frame
/// paints through the backbuffer, whole after a direct frame and partial after one through
/// it, and the first frame after the outline goes off paints whole, over the last outline. The
/// frame after that paints in place, and the target then matches a host that never outlined.
#[test]
fn a_retained_target_keeps_no_damage_outline() {
    let gpu = headless_test_gpu();
    let host = |retained: bool| {
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::mono())
            .retained_target(retained)
            .build();
        host.set_window_bg(RgbaF32::BLACK);
        host
    };
    let mut retained = host(true);
    let texture = gpu.target("palantir.offscreen.outlined", UVec2::new(32, 16));
    let scene = |red: bool| {
        move |ui: &mut Ui| {
            let color = if red {
                RgbaF32::new(1.0, 0.0, 0.0, 1.0)
            } else {
                RgbaF32::WHITE
            };
            Block::new()
                .id_salt("tile")
                .size(4.0)
                .chrome(Chrome::new(color))
                .show(ui);
        }
    };
    for (frame, outline, via_backbuffer, partial) in [
        (0, true, false, false),
        (1, true, true, false),
        (2, true, true, true),
        (3, false, false, false),
        (4, false, false, true),
    ] {
        retained.edit_settings(|settings| {
            settings.debug_overlay = DebugOverlayConfig {
                damage_rect: outline,
                ..DebugOverlayConfig::default()
            }
        });
        let mut app = recorded_app(scene(frame % 2 == 1));
        let path = retained
            .frame_path(texture.as_target(), &mut app)
            .expect("each frame changes something");
        let what = format!("frame {frame}: {path:?}");
        assert_eq!(path.route == Route::ViaBackbuffer, via_backbuffer, "{what}");
        assert_eq!(
            matches!(path.plan.damage, Damage::Partial(_)),
            partial,
            "{what}"
        );
    }
    let reference = gpu.target("palantir.offscreen.unoutlined", UVec2::new(32, 16));
    host(false).frame(reference.as_target(), &mut recorded_app(scene(false)));
    assert_eq!(texture.read_back(), reference.read_back());
}

/// On a retained target that gives no copy, a partial frame whose backdrop captures paints
/// through the backbuffer, decided before it builds: as a partial frame over the backbuffer
/// the first frame left, then whole once a direct frame left the backbuffer behind. A partial
/// frame whose backdrop holds its result paints in place.
#[test]
fn a_retained_target_without_copies_captures_through_the_backbuffer() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .retained_target(true)
        .build();
    let texture = gpu.uncopied_target("palantir.offscreen.uncopied", UVec2::new(64, 32));
    let scene = |under: bool, away: bool| {
        let color = |on: bool| if on { RgbaF32::WHITE } else { RgbaF32::BLACK };
        move |ui: &mut Ui| {
            Canvas::new()
                .id_salt("uncopied")
                .size(Sizing::FILL)
                .show(ui, |canvas| {
                    let ui = canvas.ui();
                    ui.add_shape(
                        Shape::rect().at(Rect::new(8.0, 8.0, 4.0, 4.0)),
                        color(under),
                    );
                    ui.add_shape(
                        Shape::rect().at(Rect::new(50.0, 20.0, 4.0, 4.0)),
                        color(away),
                    );
                    ui.add_shape(
                        Shape::rect().at(Rect::new(4.0, 4.0, 16.0, 12.0)),
                        Material::blur(1.0),
                    );
                });
        }
    };
    for (under, away, via_backbuffer, partial) in [
        (false, false, true, false),
        (true, false, true, true),
        (true, true, false, true),
        (false, true, true, false),
    ] {
        let mut app = recorded_app(scene(under, away));
        let path = host
            .frame_path(texture.as_target(), &mut app)
            .expect("each frame changes something");
        let what = format!("under {under}, away {away}: {path:?}");
        assert_eq!(path.route == Route::ViaBackbuffer, via_backbuffer, "{what}");
        assert_eq!(
            matches!(path.plan.damage, Damage::Partial(_)),
            partial,
            "{what}"
        );
    }
}

/// The CPU half leaves a frame's output pending and the GPU half completes it.
#[test]
fn the_gpu_half_completes_what_the_cpu_half_leaves_pending() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .build();
    let texture = gpu.target("palantir.offscreen.validity", UVec2::new(64, 48));
    let mut app = recorded_app(|ui: &mut Ui| {
        Block::new()
            .id_salt("tile")
            .size(10.0)
            .chrome(Chrome::new(RgbaF32::WHITE))
            .show(ui);
    });

    for (frame, paints) in [(0, true), (1, false)] {
        host.halves(texture.as_target(), &mut app, |built, frames| {
            let built = built.expect("this host's target always takes something");
            assert_eq!(built.path().is_some(), paints, "frame {frame}");
            if !paints {
                assert!(
                    matches!(built, BuiltFrame::CopyBackbuffer),
                    "a still frame re-presents"
                );
            }
            assert!(
                !frames.output_valid(),
                "frame {frame} is pending until the GPU half runs",
            );
        });
        assert!(
            host.window.frames.output_valid(),
            "frame {frame} is complete once submitted",
        );
    }
}
/// A frame asks for a region but is never presented, as an outdated swapchain leaves it, and
/// the window shrinks from 64 × 48 to 32 × 24 before a frame paints. The request carries to
/// that frame and is resolved against its window: (20, 10) + 30 × 20 clamps to
/// (20, 10) + 12 × 14, and the image is that crop of the small target.
#[test]
fn a_screenshot_request_carries_to_the_frame_that_paints_it() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .build();
    let mut scene = recorded_app(|ui: &mut Ui| {
        Canvas::new()
            .auto_id()
            .size(Sizing::FILL)
            .show(ui, |canvas| {
                canvas.at((18.0, 8.0), |ui| {
                    Block::new()
                        .id_salt("tile")
                        .size(10.0)
                        .chrome(Chrome::new(RgbaF32::hex(0xd23f7a)))
                        .show(ui)
                });
            });
    });

    let large = gpu.target("palantir.offscreen.capture.large", UVec2::new(64, 48));
    host.frame(large.as_target(), &mut scene);
    let asked = host
        .frames_mut()
        .ask_screenshot(Some(Rect::new(20.0, 10.0, 30.0, 20.0)))
        .expect("the region has pixels in the large window");
    let spec = host.spec(large.as_target());
    let CpuFrame { recorded, .. } = host.record(spec, &mut scene);
    assert!(
        recorded.repaint_requested(),
        "the unpainted request asks for a frame"
    );

    let small = gpu.target("palantir.offscreen.capture.small", UVec2::new(32, 24));
    host.frame(small.as_target(), &mut scene);
    let target = small.read_back();
    host.wait_for_gpu();
    host.frame(small.as_target(), &mut scene);
    let shot = host
        .window
        .frames
        .screenshot_taken(asked)
        .expect("the carried request lands once the device finishes its copy")
        .expect("the region has pixels");
    assert_eq!(shot.region(), Rect::new(20.0, 10.0, 12.0, 14.0));
    let image = shot.image();
    assert_eq!(image.size(), UVec2::new(12, 14));
    assert_eq!(
        *image,
        target.cropped(UVec2::new(20, 10), UVec2::new(12, 14))
    );
}

/// The whole window is the window of the frame that paints it: asked before the host's first
/// frame it lands at the target's 100 × 100, and asked between frames, at the 200 × 150 the next
/// one paints. Before that first frame no region is outside a window yet, but an empty one asks
/// nothing; after it, one outside is refused.
#[test]
fn a_whole_window_ask_takes_the_window_that_paints_it() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .build();
    let mut app = recorded_app(|ui: &mut Ui| {
        Canvas::new()
            .auto_id()
            .size(Sizing::FILL)
            .show(ui, |canvas| {
                canvas.at((18.0, 8.0), |ui| {
                    Block::new()
                        .id_salt("tile")
                        .size(10.0)
                        .chrome(Chrome::new(RgbaF32::hex(0xd23f7a)))
                        .show(ui)
                });
            });
    });
    let empty = Rect::new(4.0, 4.0, 0.0, 3.0);
    assert_eq!(
        host.frames_mut().ask_screenshot(Some(empty)),
        Err(ScreenshotError::EmptyRegion)
    );
    for size in [UVec2::new(100, 100), UVec2::new(200, 150)] {
        let asked = host
            .frames_mut()
            .ask_screenshot(None)
            .expect("room for one");
        let target = gpu.target("palantir.offscreen.capture.whole", size);
        host.frame(target.as_target(), &mut app);
        let pixels = target.read_back();
        host.wait_for_gpu();
        host.frame(target.as_target(), &mut app);
        let shot = host
            .window
            .frames
            .screenshot_taken(asked)
            .expect("it lands")
            .expect("the region has pixels");
        assert_eq!(
            shot.region(),
            Rect::new(0.0, 0.0, size.x as f32, size.y as f32)
        );
        assert_eq!(*shot.image(), pixels, "{size}");
    }
    let outside = Rect::new(200.0, 0.0, 10.0, 10.0);
    assert_eq!(
        host.frames_mut().ask_screenshot(Some(outside)),
        Err(ScreenshotError::EmptyRegion)
    );
}

/// A carried request whose region the window shrank wholly past has no pixel to copy, so its frame
/// answers it with [`ScreenshotError::EmptyRegion`], in its turn between the images asked before and
/// after it, and the app's own ask takes the same. (40, 30) + 10 × 10 is inside 64 × 48 and outside
/// 32 × 24.
#[test]
fn a_carried_request_the_window_shrank_past_is_refused_in_its_turn() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .build();
    let mut still = recorded_app(|_: &mut Ui| {});
    let large = gpu.target("palantir.offscreen.capture.large", UVec2::new(64, 48));
    host.frame(large.as_target(), &mut still);
    let gone = Some(Rect::new(40.0, 30.0, 10.0, 10.0));
    let asks = [None, gone, None].map(|region| {
        host.frames_mut()
            .ask_screenshot(region)
            .expect("the region has pixels in the large window")
    });
    let spec = host.spec(large.as_target());
    let _ = host.record(spec, &mut still);

    let small = gpu.target("palantir.offscreen.capture.small", UVec2::new(32, 24));
    host.frame(small.as_target(), &mut still);
    let whole = Rect::new(0.0, 0.0, 32.0, 24.0);
    for want in [Ok(whole), Err(ScreenshotError::EmptyRegion), Ok(whole)]
        .into_iter()
        .zip(asks)
        .map(|(want, id)| (id, want))
    {
        host.wait_for_gpu();
        host.frame(small.as_target(), &mut still);
        let landed: Vec<_> = asks
            .into_iter()
            .filter_map(|id| Some((id, host.window.frames.screenshot_taken(id)?)))
            .map(|(id, shot)| (id, shot.map(Screenshot::region)))
            .collect();
        assert_eq!(landed, [want]);
    }
    let report = host.frame(small.as_target(), &mut still);
    assert!(!report.repaint_requested, "nothing is owed any more");
}

mod canvas;
mod census;
mod font_load;
mod forced_frame;
mod frame_group;
mod frames_in_flight;
mod held_cutouts;
mod image_streams;
mod lazy_pipelines;
mod promote;
mod purge;
mod recovery;
mod theme_transition;

/// The builder seeds every system fact, and the host's setters change them from the next frame
/// on: 2, 60 Hz, light, reduced motion, transparency and power, then 1.5, none, no scheme, full
/// motion, transparency and power.
#[test]
fn the_system_facts_seed_at_build_and_change_by_setter() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .system_scale(SystemScale::new(2.0).unwrap())
        .refresh_millihertz(NonZeroU32::new(60_000).unwrap())
        .system_color_scheme(ColorScheme::Light)
        .system_reductions(Reductions::ALL)
        .build();
    // Before any frame, as an app reads them to set itself up.
    assert_eq!(host.window().color_scheme(), ColorScheme::Light);
    assert_eq!(host.window().reductions(), Reductions::ALL);
    let texture = gpu.target("palantir.offscreen.facts", UVec2::new(8, 8));
    let mut app = recorded_app(|_: &mut Ui| {});
    host.frame(texture.as_target(), &mut app);
    let display = host.window().display();
    assert_eq!(
        (display.system_scale(), display.refresh_millihertz()),
        (SystemScale::new(2.0).unwrap(), NonZeroU32::new(60_000))
    );
    assert_eq!(
        host.window().system_color_scheme(),
        Some(ColorScheme::Light)
    );
    assert_eq!(host.window().system_reductions(), Reductions::ALL);
    assert_eq!(host.window().reductions(), Reductions::ALL);

    host.set_system_scale(SystemScale::new(1.5).unwrap())
        .set_refresh_millihertz(None)
        .set_system_color_scheme(None)
        .set_system_reductions(Reductions::NONE);
    host.frame(texture.as_target(), &mut app);
    let display = host.window().display();
    assert_eq!(
        (display.system_scale(), display.refresh_millihertz()),
        (SystemScale::new(1.5).unwrap(), None)
    );
    assert_eq!(host.window().system_color_scheme(), None);
    assert_eq!(host.window().system_reductions(), Reductions::NONE);
    assert_eq!(host.window().reductions(), Reductions::NONE);
}

/// A [`Waker`](palantir_core::Waker) wake shows on the offscreen host as on a harness: pending
/// until a frame takes it, and a wait that returns at once while one is pending and times out while
/// none is.
#[test]
fn a_waker_wake_is_pending_until_a_frame_takes_it() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::mono())
        .time(OffscreenTime::Manual)
        .build();
    let texture = gpu.target("palantir.offscreen.wake", UVec2::new(8, 8));
    host.frame(texture.as_target(), &mut recorded_app(|_: &mut Ui| {}));
    assert!(!host.has_pending_wake(), "nothing woke it yet");
    assert!(
        !host.wait_for_wake(Duration::ZERO),
        "a wait with none pending times out"
    );
    host.window().waker().wake();
    assert!(host.has_pending_wake());
    assert!(
        host.wait_for_wake(Duration::ZERO),
        "a pending wake ends the wait at once"
    );
    host.frame(texture.as_target(), &mut recorded_app(|_: &mut Ui| {}));
    assert!(!host.has_pending_wake(), "the frame took the wake");
}
