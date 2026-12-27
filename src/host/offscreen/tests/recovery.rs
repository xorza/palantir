//! A lost device and the recovery onto another: every GPU object the host holds comes back, as a
//! fresh host builds it. The loss is real: `Device::destroy` on an isolated device, as wgpu's own
//! device-loss tests make it.

#![expect(
    clippy::disallowed_types,
    reason = "the view paints through wgpu, which only the gpu module names elsewhere"
)]

use crate::ui::commands::Commands;
use crate::ui::window::Window;
use std::convert::Infallible;
use std::vec;

use crate::gpu::gpu_paint::GpuPaint;
use crate::gpu::gpu_paint::gpu_frame_ctx::GpuFrameCtx;
use crate::gpu::gpu_paint::gpu_init_ctx::GpuInitCtx;
use crate::gpu::resource::color_pass;
use crate::gpu::surface::owned_target::OwnedTarget;
use crate::gpu::test_gpu::test_internals::isolated_headless_test_gpu_capped;
use crate::gpu::test_gpu::{TestGpu, headless_test_gpu, isolated_headless_test_gpu};
use crate::host::offscreen::{OffscreenHost, OffscreenTime};
use crate::icons::icon_set::IconSet;
use crate::icons::icon_table::IconTable;
use crate::icons::test_internals::{ONE_COLOR, TWO_COLORS};
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_handle::ImageHandle;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::mesh::Mesh;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;
use crate::primitives::paint::shadow::Shadow;
use crate::primitives::paint::stroke::Stroke;
use crate::shape::Shape;
use crate::shape::icon_paint::IconPaint;
use crate::shape::image_paint::ImagePaint;
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use crate::ui::app::App;
use crate::ui::frame::Frame;
use crate::ui::frame_report::FramePaint;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::gpu_view::GpuView;
use crate::widgets::panel::Panel;
use crate::widgets::text::Text;
use glam::{UVec2, Vec2};
use std::cell::RefCell;
use std::rc::Rc;

const SIZE: UVec2 = UVec2::new(160, 120);

/// A view that clears its target to one color, and keeps the device its `init` ran on.
#[derive(Debug, Default)]
struct ClearView {
    inits: u32,
    device: Option<wgpu::Device>,
}

impl GpuPaint for ClearView {
    fn init(&mut self, ctx: &GpuInitCtx<'_>) {
        self.inits += 1;
        self.device = Some(ctx.gpu.device().clone());
    }

    fn paint(&mut self, ctx: &mut GpuFrameCtx<'_>) {
        assert_eq!(
            self.device.as_ref(),
            Some(ctx.gpu.device()),
            "a view paints on the device its init ran on"
        );
        color_pass::begin(
            ctx.encoder,
            "palantir.test.recovery.view",
            ctx.target,
            wgpu::LoadOp::Clear(wgpu::Color {
                r: 0.0,
                g: 0.5,
                b: 0.25,
                a: 1.0,
            }),
        );
    }
}

/// One scene that holds every kind of GPU object a host keeps: solid and gradient quads
/// (gradient rows), four shadows of one key (cutout tables), a rounded clip (clip pool), text
/// (glyph atlas), a mask and a color icon (raster atlases), a mesh, a curve, a polyline, a
/// registered image (image store), a `GpuView` (view target), and a backdrop (backdrop atlas
/// and blur). It fills its image again when the image is not resident.
#[derive(Debug)]
struct Scene {
    tile: RgbaF32,
    image: Image,
    handle: Option<ImageHandle>,
    held: Option<IconSet>,
    view: Rc<RefCell<ClearView>>,
    mesh: Mesh,
    refills: u32,
}

impl Scene {
    fn new() -> Self {
        let mut image = Image::blank(UVec2::new(6, 4));
        for (i, texel) in image.texels_mut().iter_mut().enumerate() {
            *texel = SrgbaU8::rgb((i * 10) as u8, 200, 255 - (i * 10) as u8);
        }
        let mut mesh = Mesh::with_capacity(3, 3);
        let a = mesh.add_vertex(Vec2::new(4.0, 116.0), RgbaF32::hex(0xff5e44));
        let b = mesh.add_vertex(Vec2::new(20.0, 90.0), RgbaF32::hex(0xfacc15));
        let c = mesh.add_vertex(Vec2::new(36.0, 116.0), RgbaF32::hex(0x46c46c));
        mesh.add_triangle(a, b, c);
        Self {
            tile: RgbaF32::WHITE,
            image,
            handle: None,
            held: None,
            view: Rc::default(),
            mesh,
            refills: 0,
        }
    }
}

impl App for Scene {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        if let Some(handle) = &self.handle
            && !handle.is_resident()
        {
            self.refills += 1;
            handle.update(&self.image).unwrap();
        }
        if self.handle.is_none() {
            self.handle = Some(ui.assets().load_image(&self.image).unwrap());
        }
        let icons = self.held.get_or_insert_with(|| {
            ui.assets().load_icons(
                IconTable::from_svgs([("mask", ONE_COLOR), ("color", TWO_COLORS)]).unwrap(),
            )
        });
        let mask = icons.by_name("mask").unwrap();
        let color = icons.by_name("color").unwrap();
        let image = self.handle.clone().unwrap();
        Panel::canvas()
            .id_salt("scene")
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                ui.add_shape(Shape::rect().at(Rect::new(4.0, 4.0, 12.0, 12.0)), self.tile);
                ui.add_shape(
                    Shape::rect().at(Rect::new(20.0, 4.0, 40.0, 12.0)),
                    Gradient::horizontal([RgbaF32::hex(0xff0000), RgbaF32::hex(0x0000ff)]),
                );
                for i in 0..4 {
                    Block::new()
                        .id_salt(("shadowed", i))
                        .at((4.0 + 24.0 * i as f32, 24.0))
                        .size(16.0)
                        .chrome(Chrome {
                            corners: Corners::all(4.0),
                            paint: Paint {
                                fill: RgbaF32::hex(0x30364a).into(),
                                shadow: Shadow::drop(
                                    RgbaF32::srgba(0.0, 0.0, 0.0, 0.75),
                                    Vec2::new(0.0, 2.0),
                                    4.0,
                                ),
                                ..Chrome::NONE.paint
                            },
                        })
                        .show(ui);
                }
                Panel::canvas()
                    .id_salt("rounded")
                    .at((100.0, 4.0))
                    .size(28.0)
                    .chrome(Chrome::rounded(RgbaF32::hex(0x4cd3ff), Corners::all(10.0)))
                    .clip(ClipMode::Rounded)
                    .show(ui, |ui| {
                        ui.add_shape(
                            Shape::rect().at(Rect::new(0.0, 0.0, 28.0, 14.0)),
                            RgbaF32::BLACK,
                        );
                    });
                Text::new("Recover").at((4.0, 48.0)).show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(60.0, 48.0, 24.0, 12.0)),
                    IconPaint::new(mask),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(88.0, 48.0, 16.0, 16.0)),
                    IconPaint::new(color),
                );
                ui.add_shape(Shape::mesh(&self.mesh), RgbaF32::WHITE);
                ui.add_shape(
                    Shape::line(Vec2::new(44.0, 90.0), Vec2::new(80.0, 110.0)),
                    Stroke::new(RgbaF32::hex(0xffa63d), 3.0),
                );
                ui.add_shape(
                    Shape::polyline(&[
                        Vec2::new(84.0, 110.0),
                        Vec2::new(96.0, 90.0),
                        Vec2::new(108.0, 110.0),
                    ]),
                    Stroke::new(RgbaF32::hex(0xd897ff), 2.0),
                );
                ui.add_shape(
                    Shape::rect().at(Rect::new(112.0, 48.0, 12.0, 8.0)),
                    ImagePaint::new(image),
                );
                GpuView::new(&self.view)
                    .id_salt("view")
                    .at((112.0, 64.0))
                    .size(20.0)
                    .show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(96.0, 60.0, 40.0, 30.0)),
                    Material::blur(2.0),
                );
            });
    }
}

fn host_on(gpu: &TestGpu, shaper: &TextShaper) -> OffscreenHost {
    OffscreenHost::builder(gpu.handles())
        .shaper(shaper.clone())
        .collect_gpu_stats(true)
        .time(OffscreenTime::Manual)
        .build()
}

/// Two frames of `scene` on `host`, the first whole and the second partial after the tile turns,
/// each read back.
fn paint_twice(host: &mut OffscreenHost, scene: &mut Scene, target: &OwnedTarget) -> [Image; 2] {
    [RgbaF32::WHITE, RgbaF32::hex(0xd23f7a)].map(|tile| {
        scene.tile = tile;
        let report = host.frame(target.as_target(), scene);
        let want = if tile == RgbaF32::WHITE {
            FramePaint::Full
        } else {
            FramePaint::Partial
        };
        assert_eq!(report.paint, want);
        target.read_back()
    })
}

/// `host`, recovered onto `device`, paints what a fresh host on `device` paints, pixel for pixel,
/// in its first frame and in the partial frame after, which proves its backbuffer new; the app
/// filled its image again once, and the view's init ran again on `device`.
fn assert_paints_as_fresh(
    host: &mut OffscreenHost,
    scene: &mut Scene,
    device: &TestGpu,
    shaper: &TextShaper,
) {
    let refills = scene.refills;
    let inits = scene.view.borrow().inits;
    let target = device.target("palantir.test.recovery", SIZE);
    let got = paint_twice(host, scene, &target);
    let mut fresh = host_on(device, shaper);
    let want = paint_twice(
        &mut fresh,
        &mut Scene::new(),
        &device.target("palantir.test.recovery.fresh", SIZE),
    );
    assert_eq!(got, want);
    assert_eq!(scene.refills, refills + 1);
    let view = scene.view.borrow();
    assert_eq!(view.inits, inits + 1);
    assert_eq!(view.device.as_ref(), Some(&device.device));
}

/// Startup and a recovery are one flow: a host attached again to the device it holds paints what
/// it painted before, whole and then partial, and the app fills its image again once. No loss is
/// needed for the attach steps to run.
#[test]
fn attaching_the_same_device_again_paints_as_before() {
    let device = headless_test_gpu();
    let mut host = host_on(&device, &TextShaper::with_fonts(FontScope::Bundled));
    let mut scene = Scene::new();
    let target = device.target("palantir.test.recovery.again", SIZE);
    let before = paint_twice(&mut host, &mut scene, &target);
    assert_eq!(scene.refills, 0, "a first attach keeps the image resident");
    host.recover(device.handles());
    assert_eq!(paint_twice(&mut host, &mut scene, &target), before);
    assert_eq!(scene.refills, 1);
    assert_eq!(scene.view.borrow().inits, 2);
}

/// A loss between two frames, which the next frame finds: that frame runs the app and submits
/// nothing, and the host recovered onto a new device paints as a fresh host on it.
#[test]
fn a_host_recovers_from_a_loss_between_frames() {
    let shaper = TextShaper::with_fonts(FontScope::Bundled);
    let lost = isolated_headless_test_gpu();
    let mut host = host_on(&lost, &shaper);
    let mut scene = Scene::new();
    let target = lost.target("palantir.test.recovery.lost", SIZE);
    host.frame(target.as_target(), &mut scene);
    lost.lose();
    assert!(host.is_device_lost());
    host.frame(target.as_target(), &mut scene);
    assert!(
        !host.window.frames.output_valid(),
        "the frame submitted nothing"
    );
    assert_eq!(
        scene.refills, 0,
        "a lost device keeps its textures until the next attach"
    );

    let device = headless_test_gpu();
    host.recover(device.handles());
    assert!(!host.is_device_lost());
    assert_paints_as_fresh(&mut host, &mut scene, &device, &shaper);
}

/// A loss inside a frame: the device is lost after the frame's CPU half and its GPU half runs on
/// it, as the rest of a submit runs after the call that finds a real loss, and stages, copies and
/// submits nothing that panics. It is the host's second loss, after one between frames, and the
/// second recovery paints as a fresh host does too.
#[test]
fn a_host_recovers_from_a_second_loss_inside_a_frame() {
    let shaper = TextShaper::with_fonts(FontScope::Bundled);
    let first = isolated_headless_test_gpu();
    let mut host = host_on(&first, &shaper);
    let mut scene = Scene::new();
    host.frame(
        first
            .target("palantir.test.recovery.first", SIZE)
            .as_target(),
        &mut scene,
    );
    first.lose();

    let second = isolated_headless_test_gpu();
    host.recover(second.handles());
    let lost = second.target("palantir.test.recovery.second", SIZE);
    host.halves(lost.as_target(), &mut scene, |_, _| second.lose());
    assert!(host.is_device_lost());
    assert_eq!(scene.refills, 1);

    let device = headless_test_gpu();
    host.recover(device.handles());
    assert_paints_as_fresh(&mut host, &mut scene, &device, &shaper);
}

/// A loss inside a frame whose upload grows the quad instance buffer past its 256 rows: the
/// buffer made on the lost device comes back unfilled and the submit returns, where a write into
/// its mapped range panicked. 32 × 32 one-pixel blocks in a checker, which no two quads merge, are
/// 1,024 quads.
#[test]
fn a_loss_inside_a_frame_that_grows_a_buffer_submits_nothing_that_panics() {
    const SIDE: u32 = 32;
    const CHECKER: [u32; 2] = [0xd23f7a, 0x2f6fd0];
    let gpu = isolated_headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::test_mono())
        .build();
    let mut blocks = |ui: &mut Ui| {
        Panel::canvas().auto_id().show(ui, |ui| {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    Block::new()
                        .id_salt((x, y))
                        .at((x as f32, y as f32))
                        .size(1.0)
                        .chrome(Chrome::new(RgbaF32::hex(CHECKER[((x + y) % 2) as usize])))
                        .show(ui);
                }
            }
        });
    };
    let target = gpu.target("palantir.test.recovery.grow", UVec2::splat(SIDE));
    host.frame(target.as_target(), &mut |_: &mut Ui| {});
    host.halves(target.as_target(), &mut blocks, |_, _| gpu.lose());
    assert!(host.is_device_lost());
}

/// A screenshot whose copy is on its way back when the device is lost lands after the recovery,
/// taken again from the first frame on the new device: its image is that frame's pixels, and the
/// whole window, asked at 16 × 12, is the 20 × 16 that frame paints.
#[test]
fn a_screenshot_asked_before_the_loss_lands_after_it() {
    let first = isolated_headless_test_gpu();
    let mut host = OffscreenHost::builder(first.handles())
        .shaper(TextShaper::test_mono())
        .build();
    let region = Rect::new(2.0, 2.0, 8.0, 6.0);
    let asked = RefCell::new(None);
    let mut app = |ui: &mut Ui| {
        Block::new()
            .id_salt("tile")
            .at((4.0, 4.0))
            .size(4.0)
            .chrome(Chrome::new(RgbaF32::hex(0xd23f7a)))
            .show(ui);
        if asked.borrow().is_none() {
            *asked.borrow_mut() =
                Some([Some(region), None].map(|region| ui.request_screenshot(region).unwrap()));
        }
    };
    let size = UVec2::new(16, 12);
    host.frame(
        first
            .target("palantir.test.recovery.shot", size)
            .as_target(),
        &mut app,
    );
    let [id, whole] = asked.borrow().expect("both asks hold pixels");
    first.lose();

    let second = headless_test_gpu();
    host.recover(second.handles());
    let target = second.target("palantir.test.recovery.shot", UVec2::new(20, 16));
    host.frame(target.as_target(), &mut app);
    assert!(
        host.ui().screenshot_taken(id).is_none(),
        "its copy is on its way"
    );
    let pixels = target.read_back();
    host.wait_for_gpu();
    host.frame(target.as_target(), &mut app);
    let shot = host
        .ui()
        .screenshot_taken(id)
        .expect("the ask lands from the new device");
    assert_eq!(
        *shot.image(),
        pixels.cropped(UVec2::new(2, 2), UVec2::new(8, 6))
    );
    host.frame(target.as_target(), &mut app);
    let shot = host.ui().screenshot_taken(whole).expect("the next one");
    assert_eq!(*shot.image(), pixels);
}

/// A recovery onto a smaller device takes its limit: `max_image_dimension` reads 2048, the floor
/// Palantir runs on. An image registered at 4096 × 1 on the larger device no longer fits, so its
/// update is refused and writes nothing, while a 2048 × 1 one fits and is written; a new 4096 × 1
/// image is refused; and the row table grows to 2048 rows at most.
#[test]
fn a_recovery_onto_a_smaller_device_takes_its_limit() {
    let large = headless_test_gpu();
    let mut host = OffscreenHost::builder(large.handles())
        .shaper(TextShaper::test_mono())
        .build();
    let wide = Image::blank(UVec2::new(4096, 1));
    let fits = Image::blank(UVec2::new(2048, 1));
    let wide_handle = host.assets().load_image(&wide).unwrap();
    let fits_handle = host.assets().load_image(&fits).unwrap();
    assert_eq!(host.gpu_image_cache_len(), 2);

    let small = isolated_headless_test_gpu_capped(2048);
    host.recover(small.handles());
    assert_eq!(
        host.gpu_image_cache_len(),
        0,
        "the textures went with the old device"
    );
    assert_eq!(host.assets().max_image_dimension().unwrap().get(), 2048);
    assert_eq!(
        wide_handle.update(&wide),
        Err(ImageSizeError {
            size: wide.size,
            max_dimension: 2048,
        })
    );
    assert!(!wide_handle.is_resident());
    fits_handle.update(&fits).unwrap();
    assert!(fits_handle.is_resident());
    assert_eq!(host.gpu_image_cache_len(), 1);
    assert!(host.assets().load_image(&wide).is_err());
    assert!(host.assets().stream_image(wide).is_err());
    assert_eq!(host.device.backend.rows().max_rows(), 2048);
}

/// The images that stream share 8 MiB a frame: at 2048 texels wide a row is 8 KiB, so 1024 rows.
/// Of 2560 rows the ask writes 1024 and the first frame as many; the second frame writes the last
/// 512 and, in the 512 left, the whole of the image behind it. Each paints its own texels from the
/// frame it is resident in, and the frames before ask for another. A device lost after the first
/// frame starts both again, so they land on the third frame of the next: 1024, 1024, 512 + 512.
#[test]
fn streamed_images_land_a_share_a_frame_and_start_again_after_a_loss() {
    struct Streams {
        handles: Vec<ImageHandle>,
    }

    impl App for Streams {
        type Action = Infallible;

        fn update(
            &mut self,
            _: &Window,
            _: vec::Drain<'_, Infallible>,
            _: &mut Commands<Infallible>,
        ) {
        }

        fn record(&mut self, frame: Frame<'_, Infallible>) {
            let ui = frame.keep();
            for (idx, handle) in self.handles.iter().enumerate() {
                let at = Rect::new(8.0 * idx as f32, 0.0, 8.0, 8.0);
                ui.add_shape(Shape::rect().at(at), ImagePaint::new(handle.clone()));
            }
        }
    }

    let colors = [SrgbaU8::hex(0xd23f7a), SrgbaU8::hex(0x46c46c)];
    let streamed = |host: &OffscreenHost| {
        let handles = [2560, 512].iter().zip(colors).map(|(&rows, color)| {
            let mut image = Image::blank(UVec2::new(2048, rows));
            image.texels_mut().fill(color);
            host.assets().stream_image(image).unwrap()
        });
        Streams {
            handles: handles.collect(),
        }
    };
    let size = UVec2::new(16, 8);
    for loss in [false, true] {
        let first = isolated_headless_test_gpu();
        let mut host = OffscreenHost::builder(first.handles())
            .shaper(TextShaper::test_mono())
            .build();
        let mut app = streamed(&host);
        let mut target = first.target("palantir.test.recovery.stream", size);
        let mut frames = Vec::new();
        for frame in 0..5 {
            if loss && frame == 1 {
                first.lose();
                let second = headless_test_gpu();
                host.recover(second.handles());
                target = second.target("palantir.test.recovery.stream", size);
            }
            let report = host.frame(target.as_target(), &mut app);
            let resident = app.handles.iter().map(ImageHandle::is_resident);
            frames.push((resident.collect::<Vec<_>>(), report.repaint_requested));
            let pixels = target.read_back();
            let shown = colors.map(|color| pixels.texels().contains(&color));
            assert_eq!(
                shown.to_vec(),
                frames[frame].0,
                "loss {loss}, frame {frame}: an image paints once it is resident"
            );
        }
        let landing = (vec![false; 2], true);
        let landed = (vec![true; 2], false);
        let last = if loss { 3 } else { 1 };
        for (frame, state) in frames.iter().enumerate() {
            let expected = if frame < last { &landing } else { &landed };
            assert_eq!(state, expected, "loss {loss}, frame {frame}: {frames:?}");
        }
    }
}
