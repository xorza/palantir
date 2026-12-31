//! Images: how one fits its box, how it is made larger and smaller, and one too large for a frame.

use palantir::glam::{UVec2, Vec2};
use palantir::{
    Assets, Button, Fit, Image, ImageDownsample, ImageFilter, ImageHandle, ImagePaint, RgbaF32,
    Shape, SrgbaU8,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, choice, figure, knob, readout};
use crate::made_image::MadeImage;
use crate::style::{ORANGE, VIOLET};

const SOURCE: Source = Source {
    file: "pages/images.rs",
    text: include_str!("images.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    dusk: MadeImage,
    sprite: MadeImage,
    stars: MadeImage,
    /// The large image, once asked for.
    night: Option<Night>,
    fit: Fit,
    tint: RgbaF32,
    copies: f32,
}

/// An image that goes to the GPU over several frames.
#[derive(Debug)]
struct Night {
    image: ImageHandle,
    /// All of it has been there, so when it is not, the GPU is another one.
    has_landed: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Fit(Fit),
    Tint(RgbaF32),
    Copies(f32),
    /// Send the large image, from its start again when it is there.
    Stream,
}

impl State {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        Self {
            dusk: MadeImage::new(assets, dusk),
            sprite: MadeImage::new(assets, sprite),
            stars: MadeImage::new(assets, stars),
            night: None,
            fit: Fit::Cover,
            tint: RgbaF32::WHITE,
            copies: 3.0,
        }
    }

    pub(crate) fn update(&mut self, edit: Edit, assets: &mut Assets) {
        match edit {
            Edit::Fit(fit) => self.fit = fit,
            Edit::Tint(tint) => self.tint = tint,
            Edit::Copies(copies) => self.copies = copies,
            Edit::Stream => self.night = Some(Night::send(assets)),
        }
    }

    /// Give a new GPU the images again, and see whether the large one is there.
    pub(crate) fn follow_device(&mut self, assets: &mut Assets) {
        for image in [&self.dusk, &self.sprite, &self.stars] {
            image.refill(assets);
        }
        if let Some(night) = &mut self.night {
            if night.image.is_resident() {
                night.has_landed = true;
            } else if night.has_landed {
                *night = Night::send(assets);
            }
        }
    }
}

impl Night {
    fn send(assets: &mut Assets) -> Self {
        let image = assets.stream_image(night());
        Self {
            image: image.expect("the image fits every GPU"),
            has_landed: false,
        }
    }
}

const FITTED: Demo = Demo::new("In a box of another shape", SOURCE, "fn fitted")
    .about("The tint multiplies each color of the image.")
    .drawing(360.0, 180.0);
const TILED: Demo = Demo::new("Over and over", SOURCE, "fn tiled").drawing(360.0, 180.0);
const LARGER: Demo = Demo::new("Made larger", SOURCE, "fn larger")
    .about("Four pixels by four. Linear blends them, and Nearest keeps each as it is.")
    .figures();
const SMALLER: Demo = Demo::new("Made smaller", SOURCE, "fn smaller")
    .about("Stars of one pixel, a third as large. Single misses most of them, Mean dims them all, and Peak keeps them bright.")
    .figures();
const STREAMED: Demo = Demo::new("Too large for one frame", SOURCE, "fn streamed")
    .about("2048 × 2048 pixels go to the GPU in parts, so no frame waits for all of them. The small image stands in until then.")
    .drawing(360.0, 200.0);

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    const FITS: [(Fit, &str); 4] = [
        (Fit::Cover, "Cover"),
        (Fit::Contain, "Contain"),
        (Fit::Fill, "Fill"),
        (Fit::Natural, "Natural"),
    ];
    const TINTS: [(RgbaF32, &str); 3] = [
        (RgbaF32::WHITE, "White"),
        (ORANGE, "Orange"),
        (VIOLET, "Violet"),
    ];
    let state = &app.pages.images;
    FITTED.show_with(
        ui,
        app,
        |ui| fitted(ui, state),
        |ui| {
            choice(ui, "Fit", state.fit, &FITS, |v| {
                Action::Images(Edit::Fit(v))
            });
            choice(ui, "Tint", state.tint, &TINTS, |v| {
                Action::Images(Edit::Tint(v))
            });
        },
    );
    TILED.show_with(
        ui,
        app,
        |ui| tiled(ui, state),
        |ui| {
            knob(ui, "Copies", state.copies, 1.0..=12.0, "", |v| {
                Action::Images(Edit::Copies(v))
            });
        },
    );
    LARGER.show(ui, app, |ui| larger(ui, state));
    SMALLER.show(ui, app, |ui| smaller(ui, state));
    STREAMED.show_with(
        ui,
        app,
        |ui| streamed(ui, state),
        |ui| {
            let now = match &state.night {
                None => "not asked for",
                Some(night) if night.has_landed => "all there",
                Some(_) => "on its way",
            };
            readout(ui, "The large image", now);
            Button::new()
                .label("Send it")
                .show(ui)
                .on_click(ui, |_| Action::Images(Edit::Stream));
        },
    );
}

fn fitted(ui: &mut Ui, state: &State) {
    let image = state.dusk.handle().clone();
    ui.add_shape(
        Shape::rect().corners(14.0),
        ImagePaint::new(image).fit(state.fit).tint(state.tint),
    );
}

fn tiled(ui: &mut Ui, state: &State) {
    let image = state.dusk.handle().clone();
    let copies = Vec2::splat(state.copies);
    ui.add_shape(
        Shape::rect(),
        ImagePaint::new(image).tile(Vec2::ZERO, copies),
    );
}

fn larger(ui: &mut Ui, state: &State) {
    for (filter, name) in [
        (ImageFilter::Linear, "Linear"),
        (ImageFilter::Nearest, "Nearest"),
    ] {
        let image = ImagePaint::new(state.sprite.handle().clone()).fit(Fit::Fill);
        figure(ui, name, (180.0, 180.0), |ui| {
            ui.add_shape(Shape::rect(), image.mag_filter(filter));
        });
    }
}

fn smaller(ui: &mut Ui, state: &State) {
    for (downsample, name) in [
        (ImageDownsample::Single, "Single"),
        (ImageDownsample::Mean, "Mean"),
        (ImageDownsample::Peak, "Peak"),
    ] {
        let image = ImagePaint::new(state.stars.handle().clone()).fit(Fit::Fill);
        figure(ui, name, (170.0, 170.0), |ui| {
            ui.add_shape(Shape::rect(), image.downsample(downsample));
        });
    }
}

fn streamed(ui: &mut Ui, state: &State) {
    let night = state.night.as_ref().filter(|night| night.has_landed);
    let image = match night {
        Some(night) => &night.image,
        None => state.dusk.handle(),
    };
    ui.add_shape(
        Shape::rect().corners(14.0),
        ImagePaint::new(image.clone())
            .fit(Fit::Cover)
            .downsample(ImageDownsample::Peak),
    );
}

const NIGHT: RgbaF32 = RgbaF32::hex(0x0b1026);

/// A low sun, whose disc shows how the image is stretched.
fn dusk() -> Image {
    let size = UVec2::new(480, 360);
    let mut pixels = evening(size, RgbaF32::hex(0xf0803c));
    let sun = RgbaF32::hex(0xffe2a8).to_srgba8();
    for y in 0..size.y {
        for x in 0..size.x {
            let from_sun = Vec2::new(x as f32 - 240.0, y as f32 - 230.0);
            if from_sun.length() < 60.0 {
                pixels[(y * size.x + x) as usize] = sun;
            }
        }
    }
    image(size, &pixels)
}

/// Dark, with stars of one pixel.
fn stars() -> Image {
    let size = UVec2::splat(512);
    let mut pixels = evening(size, NIGHT);
    scatter(&mut pixels, 1400);
    image(size, &pixels)
}

/// 16 MiB, which take more than one frame to send.
fn night() -> Image {
    let size = UVec2::splat(2048);
    let mut pixels = evening(size, RgbaF32::hex(0x6a4fc0));
    scatter(&mut pixels, 6000);
    image(size, &pixels)
}

fn sprite() -> Image {
    let rows: [[u32; 4]; 4] = [
        [0xe63c3c, 0xe6c83c, 0x3cc85a, 0x3c78e6],
        [0xe6783c, 0xf0f0f0, 0x1e1e1e, 0x8c3cc8],
        [0x3cc8c8, 0x1e1e1e, 0xf0f0f0, 0xc83c8c],
        [0x78c83c, 0x3c3c78, 0xc8c878, 0x781e1e],
    ];
    let pixels: Vec<SrgbaU8> = rows
        .iter()
        .flatten()
        .map(|&color| RgbaF32::hex(color).to_srgba8())
        .collect();
    image(UVec2::splat(4), &pixels)
}

fn image(size: UVec2, pixels: &[SrgbaU8]) -> Image {
    let bytes = bytemuck::cast_slice(pixels).to_vec();
    Image::from_srgba8(size, bytes).expect("there is a pixel for each place")
}

/// A sky from [`NIGHT`] at the top to `low` at the horizon.
fn evening(size: UVec2, low: RgbaF32) -> Vec<SrgbaU8> {
    let mut pixels = Vec::with_capacity((size.x * size.y) as usize);
    for y in 0..size.y {
        let height = y as f32 / size.y as f32;
        let color = NIGHT.mix(low, height * height).to_srgba8();
        pixels.extend((0..size.x).map(|_| color));
    }
    pixels
}

/// `count` stars over `pixels`, always the same.
fn scatter(pixels: &mut [SrgbaU8], count: usize) {
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..count {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let light = 90 + (random >> 40) % 166;
        let light = u8::try_from(light).expect("90 + 165 fits a byte");
        let place = random % pixels.len() as u64;
        pixels[place as usize] = SrgbaU8 {
            r: light,
            g: light,
            b: light.saturating_add(20),
            a: 255,
        };
    }
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::internals::headless_test_gpu;
    use palantir::{AgentWindow, Harness, HarnessDepth};

    use crate::app::{Action, Showcase};
    use crate::pages;

    fn open() -> (Harness<Action>, Showcase) {
        let h = Harness::builder(UVec2::new(1000, 800))
            .depth(HarnessDepth::gpu(headless_test_gpu().handles()))
            .actions()
            .build();
        let app = Showcase::open(pages::named("Images"), h.assets());
        (h, app)
    }

    /// A new device holds none of the images, and the next frame writes each one again.
    #[test]
    fn a_new_device_gets_every_image_again() {
        let (mut h, mut app) = open();
        h.frame_app(&mut app);
        let before = h.read_back();
        let resident = |app: &Showcase| {
            let state = &app.pages.images;
            [&state.dusk, &state.sprite, &state.stars].map(|image| image.handle().is_resident())
        };
        h.recover(headless_test_gpu().handles());
        assert_eq!(resident(&app), [false; 3]);
        h.frame_app(&mut app);
        assert_eq!(resident(&app), [true; 3]);
        assert!(h.read_back() == before, "it paints as on the old device");
    }

    /// The large image takes more than the frame that asks for it, and goes again to a new device.
    #[test]
    fn the_night_streams_to_each_device() {
        let (mut h, mut app) = open();
        h.session(&mut app).settle().unwrap();
        let landed = |app: &Showcase| {
            app.pages
                .images
                .night
                .as_ref()
                .map(|night| night.has_landed)
        };
        assert_eq!(landed(&app), None);

        app.pages
            .images
            .update(pages::images::Edit::Stream, &mut h.assets());
        app.pages.images.follow_device(&mut h.assets());
        assert_eq!(landed(&app), Some(false), "the frame that asks for it");
        h.session(&mut app).settle().unwrap();
        assert_eq!(landed(&app), Some(true));

        h.recover(headless_test_gpu().handles());
        h.frame_app(&mut app);
        assert_eq!(landed(&app), Some(false), "the new device holds none of it");
        h.session(&mut app).settle().unwrap();
        assert_eq!(landed(&app), Some(true));
    }
}
