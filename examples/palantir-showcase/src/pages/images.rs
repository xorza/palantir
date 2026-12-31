//! Image drawing: fit modes on a 64×64 checkerboard, tint and alpha on a gradient source, tiled
//! repeat (`fract` in-shader), linear vs nearest under magnification and minification, the
//! minification tap modes on a starfield, and a night sky that streams to the GPU.

#![expect(
    clippy::cast_sign_loss,
    reason = "the showcase casts non-negative sizes, ids and color channels"
)]

use palantir::glam::{UVec2, Vec2};
use palantir::{
    Assets, Button, ComboBox, Configure, Fit, Image, ImageDownsample, ImageFilter, ImageHandle,
    ImagePaint, RgbaF32, Shape, Sizing, SrgbaU8, Switch, Text,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::made_image::MadeImage;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::demo_cell::DemoCell;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;

fn checker() -> Image {
    const N: u32 = 64;
    const CELL: u32 = 8;
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let on = ((x / CELL) ^ (y / CELL)) & 1 == 0;
            let rgb = if on { 230 } else { 30 };
            pixels.extend_from_slice(&[rgb, rgb, rgb, 255]);
        }
    }
    Image::from_srgba8(UVec2::new(N, N), pixels).expect("the demo pixels match their size")
}

/// 64×64 vertical magenta-to-cyan gradient, for tint.
fn gradient() -> Image {
    const W: u32 = 64;
    const H: u32 = 64;
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        let t = y as f32 / (H - 1) as f32;
        let r = (255.0 * (1.0 - t)) as u8;
        let g = (255.0 * t) as u8;
        for _ in 0..W {
            pixels.extend_from_slice(&[r, g, 255, 255]);
        }
    }
    Image::from_srgba8(UVec2::new(W, H), pixels).expect("the demo pixels match their size")
}

/// 4×4 primary-color sprite: any tile-sized draw is a heavy upscale, so linear vs nearest shows.
fn sprite() -> Image {
    let px: [[u8; 4]; 16] = [
        [230, 60, 60, 255],
        [230, 200, 60, 255],
        [60, 200, 90, 255],
        [60, 120, 230, 255],
        [230, 120, 60, 255],
        [240, 240, 240, 255],
        [30, 30, 30, 255],
        [140, 60, 200, 255],
        [60, 200, 200, 255],
        [30, 30, 30, 255],
        [240, 240, 240, 255],
        [200, 60, 140, 255],
        [120, 200, 60, 255],
        [60, 60, 120, 255],
        [200, 200, 120, 255],
        [120, 30, 30, 255],
    ];
    Image::from_srgba8(UVec2::new(4, 4), px.into_iter().flatten().collect())
        .expect("the demo pixels match their size")
}

/// 512×512 near-black with one-pixel stars (xorshift, fixed seed): the worst case for minification
/// and what [`ImageDownsample`] is for. In a demo cell it shrinks ~5×, so one bilinear tap reads
/// ~4 of each pixel's 27 source texels and most stars miss it.
fn starfield() -> Image {
    const N: u32 = 512;
    let mut pixels = vec![0u8; (N * N * 4) as usize];
    for px in pixels.as_chunks_mut::<4>().0 {
        *px = [6, 8, 14, 255];
    }
    scatter_stars(&mut pixels, N, 900);
    Image::from_srgba8(UVec2::new(N, N), pixels).expect("the demo pixels match their size")
}

/// 2048×2048, 16 MiB of texels, which the stream carries over more than one frame: stars over a
/// glow at the horizon.
fn night() -> Image {
    const N: u32 = 2048;
    let ground = RgbaF32::hex(0x0b1026);
    let horizon = RgbaF32::hex(0xf0803c);
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        let height = y as f32 / N as f32;
        let glow = height * height * height;
        let mix = |from: f32, to: f32| from + (to - from) * glow;
        let row = RgbaF32::new(
            mix(ground.r, horizon.r),
            mix(ground.g, horizon.g),
            mix(ground.b, horizon.b),
            1.0,
        );
        let SrgbaU8 { r, g, b, a } = row.to_srgba8();
        for _ in 0..N {
            pixels.extend_from_slice(&[r, g, b, a]);
        }
    }
    scatter_stars(&mut pixels, N, 6000);
    Image::from_srgba8(UVec2::new(N, N), pixels).expect("the demo pixels match their size")
}

/// `count` stars of one pixel over the `n`×`n` RGBA `pixels`, always the same.
fn scatter_stars(pixels: &mut [u8], n: u32, count: usize) {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..count {
        let r = next();
        let x = (r % u64::from(n)) as u32;
        let y = ((r >> 20) % u64::from(n)) as u32;
        // Varied magnitudes and a warm/cool split, so `Peak` picking a whole tap shows as kept color.
        let mag = 90 + ((r >> 40) % 166) as u8;
        let warm = (r >> 48) & 1 == 0;
        let (red, green, blue) = if warm {
            (mag, mag.saturating_sub(30), mag.saturating_sub(70))
        } else {
            (mag.saturating_sub(60), mag.saturating_sub(20), mag)
        };
        let i = ((y * n + x) * 4) as usize;
        pixels[i..i + 4].copy_from_slice(&[red, green, blue, 255]);
    }
}

/// The demo images; dropping one frees its VRAM.
#[derive(Debug)]
pub(crate) struct Sources {
    checker: MadeImage,
    gradient: MadeImage,
    sprite: MadeImage,
    starfield: MadeImage,
    /// The night sky, once asked for.
    night: Option<Night>,
}

/// An image that streams.
#[derive(Debug)]
struct Night {
    handle: ImageHandle,
    /// Its last band has been seen on the GPU, so its absence later means a new device.
    landed: bool,
}

impl Night {
    fn ask(assets: &mut Assets) -> Self {
        Self {
            handle: assets
                .stream_image(night())
                .expect("a showcase image fits every supported GPU"),
            landed: false,
        }
    }
}

/// What a person does at the page, past its knobs.
#[derive(Clone, Copy, Debug)]
pub enum ImagesAction {
    /// Stream the night sky, from its first band again when it is there.
    Stream,
}

impl ImagesAction {
    pub(crate) fn apply(self, app: &mut AppState) {
        match self {
            Self::Stream => app.images.night = Some(Night::ask(&mut app.assets)),
        }
    }
}

impl Sources {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        Self {
            checker: MadeImage::new(assets, checker),
            gradient: MadeImage::new(assets, gradient),
            sprite: MadeImage::new(assets, sprite),
            starfield: MadeImage::new(assets, starfield),
            night: None,
        }
    }

    /// The images made whole.
    const fn all(&self) -> [&MadeImage; 4] {
        [&self.checker, &self.gradient, &self.sprite, &self.starfield]
    }

    /// Write again what the device attached now does not hold, and see whether the night landed.
    pub(crate) fn refill(&mut self, assets: &mut Assets) {
        for image in self.all() {
            image.refill(assets);
        }
        if let Some(night) = &mut self.night {
            if night.handle.is_resident() {
                night.landed = true;
            } else if night.landed {
                *night = Night::ask(assets);
            }
        }
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    live(ui, k, app);
    let src = &app.images;

    Section::new("Fit")
        .apis(&[api!(type Fit)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "How the source maps onto a rect that is not its shape.",
            );
            scaffold::tiles(ui, |ui| {
                for (label, fit) in [
                    ("Fill — stretch to the rect", Fit::Fill),
                    ("Contain — whole image, letterboxed", Fit::Contain),
                    ("Cover — fill the rect, crop", Fit::Cover),
                    ("Natural — 1:1, centered", Fit::Natural),
                ] {
                    DemoCell::new(label).size(232.0, 132.0).show(ui, k, |ui| {
                        ui.add_shape(Shape::rect(), fitted(src.checker.handle(), fit));
                    });
                }
            });
        });

    Section::new("Tint")
        .apis(&[api!(type ImageHandle)])
        .show(ui, k, |ui| {
            scaffold::note(ui, k, "The tint multiplies each sampled texel.");
            scaffold::tiles(ui, |ui| {
                DemoCell::new("no tint").show(ui, k, |ui| {
                    ui.add_shape(Shape::rect(), fitted(src.gradient.handle(), Fit::Fill));
                });
                DemoCell::new("red tint").show(ui, k, |ui| {
                    ui.add_shape(
                        Shape::rect(),
                        fitted(src.gradient.handle(), Fit::Fill).tint(k.swatch.red),
                    );
                });
                DemoCell::new("half alpha").show(ui, k, |ui| {
                    ui.add_shape(
                        Shape::rect(),
                        fitted(src.gradient.handle(), Fit::Fill)
                            .tint(RgbaF32::WHITE.with_alpha(0.5)),
                    );
                });
            });
        });

    Section::new("Tiling").show(ui, k, |ui| {
        scaffold::note(ui, k, "The UVs wrap, with a scale and an offset.");
        scaffold::tiles(ui, |ui| {
            DemoCell::new("tile 3×3").show(ui, k, |ui| {
                ui.add_shape(
                    Shape::rect(),
                    ImagePaint::new(src.checker.handle().clone())
                        .tile(Vec2::ZERO, Vec2::splat(3.0)),
                );
            });
            DemoCell::new("tile 2×4, offset 0.25").show(ui, k, |ui| {
                ui.add_shape(
                    Shape::rect(),
                    ImagePaint::new(src.gradient.handle().clone())
                        .tile(Vec2::new(0.25, 0.0), Vec2::new(2.0, 4.0)),
                );
            });
        });
    });

    Section::new("Filtering")
        .apis(&[api!(type ImageFilter)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Magnification on a 4×4 sprite, minification on a 64×64 checker tiled \
                 32 times.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("magnify — Linear").show(ui, k, |ui| {
                    magnified(ui, src.sprite.handle(), ImageFilter::Linear);
                });
                DemoCell::new("magnify — Nearest").show(ui, k, |ui| {
                    magnified(ui, src.sprite.handle(), ImageFilter::Nearest);
                });
                DemoCell::new("minify — Linear").show(ui, k, |ui| {
                    minified(ui, src.checker.handle(), ImageFilter::Linear);
                });
                DemoCell::new("minify — Nearest").show(ui, k, |ui| {
                    minified(ui, src.checker.handle(), ImageFilter::Nearest);
                });
            });
        });

    Section::new("Downsampling")
        .apis(&[api!(type ImageDownsample)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A 512×512 starfield shrunk about 5 times. Single keeps a shifting \
                 subset of the stars, Mean keeps all of them and dims each by its \
                 footprint, and Peak keeps them at their own brightness.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("Single (default)").show(ui, k, |ui| {
                    downsampled(ui, src.starfield.handle(), ImageDownsample::Single);
                });
                DemoCell::new("Mean").show(ui, k, |ui| {
                    downsampled(ui, src.starfield.handle(), ImageDownsample::Mean);
                });
                DemoCell::new("Peak").show(ui, k, |ui| {
                    downsampled(ui, src.starfield.handle(), ImageDownsample::Peak);
                });
            });
        });

    streaming(ui, k, src);
}

fn streaming(ui: &mut Ui, k: Kit, src: &Sources) {
    Section::new("Streaming")
        .apis(&[
            api!(Assets::stream_image),
            api!(ImageHandle::is_resident),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A 2048×2048 night sky, 16 MiB of texels, goes to the GPU in bands of rows, at most \
                 8 MiB a frame, so no frame waits for all of it. It paints nothing until its last \
                 band lands, and the starfield stands in until then.",
            );
            let landed = src.night.as_ref().filter(|night| night.landed);
            scaffold::row(ui, |ui| {
                Button::new()
                    .label("Stream the night")
                    .show(ui)
                    .on_click(ui, |_| Action::Images(ImagesAction::Stream));
                let state = match (&src.night, landed) {
                    (None, _) => "not asked for",
                    (Some(_), None) => "streaming",
                    (Some(_), Some(_)) => "landed",
                };
                scaffold::readout(ui, k, "night sky", state);
            });
            let shown = landed.map_or_else(|| src.starfield.handle(), |night| &night.handle);
            DemoCell::new("the night, or its stand-in")
                .size(360.0, 200.0)
                .show(ui, k, |ui| {
                    ui.add_shape(
                        Shape::rect(),
                        fitted(shown, Fit::Cover).downsample(ImageDownsample::Peak),
                    );
                });
        });
}

fn fitted(handle: &ImageHandle, fit: Fit) -> ImagePaint {
    ImagePaint::new(handle.clone()).fit(fit)
}

fn magnified(ui: &mut Ui, handle: &ImageHandle, filter: ImageFilter) {
    ui.add_shape(
        Shape::rect(),
        ImagePaint::new(handle.clone())
            .fit(Fit::Fill)
            .mag_filter(filter),
    );
}

fn downsampled(ui: &mut Ui, handle: &ImageHandle, downsample: ImageDownsample) {
    ui.add_shape(
        Shape::rect(),
        ImagePaint::new(handle.clone())
            .fit(Fit::Contain)
            .downsample(downsample),
    );
}

fn minified(ui: &mut Ui, handle: &ImageHandle, filter: ImageFilter) {
    ui.add_shape(
        Shape::rect(),
        ImagePaint::new(handle.clone())
            .tile(Vec2::ZERO, Vec2::splat(32.0))
            .min_filter(filter),
    );
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Placement {
    #[default]
    Fill,
    Contain,
    Cover,
    Natural,
    Tile,
}

impl Placement {
    const ALL: [Self; 5] = [
        Self::Fill,
        Self::Contain,
        Self::Cover,
        Self::Natural,
        Self::Tile,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Fill => "Fill",
            Self::Contain => "Contain",
            Self::Cover => "Cover",
            Self::Natural => "Natural",
            Self::Tile => "Tile 3×3",
        }
    }

    fn paint(self, handle: &ImageHandle) -> ImagePaint {
        let paint = ImagePaint::new(handle.clone());
        match self {
            Self::Fill => paint.fit(Fit::Fill),
            Self::Contain => paint.fit(Fit::Contain),
            Self::Cover => paint.fit(Fit::Cover),
            Self::Natural => paint.fit(Fit::Natural),
            Self::Tile => paint.tile(Vec2::ZERO, Vec2::splat(3.0)),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct LiveImage {
    placement: Placement,
    nearest: bool,
}

fn live(ui: &mut Ui, k: Kit, app: &AppState) {
    Section::new("Live image")
        .apis(&[api!(type Fit), api!(type ImageFilter)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Fit a 4×4 sprite to a wide rect and pick how a magnified texel samples: Linear \
                 blends its neighbors, Nearest keeps it a block.",
            );
            let l = &app.pages.images;
            scaffold::row(ui, |ui| {
                Text::new("fit").style(&k.t.caption()).show(ui);
                ComboBox::new(&l.placement, Placement::ALL, |placement| placement.label())
                    .size((120.0, Sizing::HUG))
                    .show(ui)
                    .on_change(ui, |v| Action::set(|pages| &mut pages.images.placement, v));
                Switch::new(l.nearest)
                    .label("Nearest")
                    .show(ui)
                    .on_change(ui, |v| Action::set(|pages| &mut pages.images.nearest, v));
            });
            let placement = l.placement;
            let filter = if l.nearest {
                ImageFilter::Nearest
            } else {
                ImageFilter::Linear
            };
            DemoCell::new("the knobs' image")
                .size(360.0, 160.0)
                .show(ui, k, |ui| {
                    ui.add_shape(
                        Shape::rect(),
                        placement
                            .paint(app.images.sprite.handle())
                            .mag_filter(filter),
                    );
                });
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::internals::headless_test_gpu;
    use palantir::{AgentWindow, Harness, HarnessDepth};

    use crate::app_state::AppState;
    use crate::pages::images::ImagesAction;
    use crate::shell::Shell;

    /// A new device holds none of the demo images, and a refill writes each one again.
    #[test]
    fn a_new_device_gets_every_image_again() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(1000, 600))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .actions()
            .build();
        let page = Shell::page_idx("Images").expect("the tour has the page");
        let mut shell = Shell::open(page, h.assets());
        h.frame_app(&mut shell);
        let before = h.read_back();

        let resident = |app: &AppState| app.images.all().map(|image| image.handle().is_resident());
        h.recover(gpu.handles());
        assert_eq!(resident(&shell.app), [false; 4]);
        h.frame_app(&mut shell);
        assert_eq!(resident(&shell.app), [true; 4]);
        assert!(
            h.read_back() == before,
            "the page paints as before the new device"
        );
    }

    /// The night takes more than the frame that asks for it, and streams again to a new device.
    #[test]
    fn the_night_streams_to_each_device() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(1000, 600))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .actions()
            .build();
        let page = Shell::page_idx("Images").expect("the tour has the page");
        let mut shell = Shell::open(page, h.assets());
        h.session(&mut shell).settle().unwrap();
        let landed = |shell: &Shell| shell.app.images.night.as_ref().map(|night| night.landed);
        assert_eq!(landed(&shell), None);

        ImagesAction::Stream.apply(&mut shell.app);
        shell.app.refresh();
        assert_eq!(landed(&shell), Some(false), "the frame that asks for it");
        h.session(&mut shell).settle().unwrap();
        assert_eq!(landed(&shell), Some(true));

        h.recover(gpu.handles());
        h.frame_app(&mut shell);
        assert_eq!(
            landed(&shell),
            Some(false),
            "the new device holds none of it"
        );
        h.session(&mut shell).settle().unwrap();
        assert_eq!(landed(&shell), Some(true));
    }
}
