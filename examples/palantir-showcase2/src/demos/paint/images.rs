//! Images: a star field, a sprite of 16 texels and a night sky that streams to the GPU.

use palantir::glam::{UVec2, Vec2};
use palantir::{
    Assets, Canvas, Configure, Fit, Image, ImageDownsample, ImageFilter, ImageHandle, ImagePaint,
    RgbaF32, Shape, SizeSpec, SrgbaU8,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::made_image::MadeImage;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Picture {
    Stars,
    Sprite,
    Night,
}
const PICTURES: [Choice<Picture>; 3] = [
    choice!("Stars", Picture::Stars),
    choice!("Sprite", Picture::Sprite),
    choice!("Night", Picture::Night),
];
const FITS: [Choice<Fit>; 4] = [
    choice!("Fill", Fit::Fill),
    choice!("Contain", Fit::Contain),
    choice!("Cover", Fit::Cover),
    choice!("Natural", Fit::Natural),
];
const FILTERS: [Choice<ImageFilter>; 2] = [
    choice!("Linear", ImageFilter::Linear),
    choice!("Nearest", ImageFilter::Nearest),
];
const DOWNSAMPLES: [Choice<ImageDownsample>; 3] = [
    choice!("Single", ImageDownsample::Single),
    choice!("Mean", ImageDownsample::Mean),
    choice!("Peak", ImageDownsample::Peak),
];

#[derive(Debug)]
pub(crate) struct Images {
    picture: Picture,
    fit: Fit,
    tiled: bool,
    tiles: f32,
    shift: f32,
    tint: RgbaF32,
    enlarged: ImageFilter,
    shrunk: ImageFilter,
    taps: ImageDownsample,
}

impl Default for Images {
    fn default() -> Self {
        Self {
            picture: Picture::Stars,
            fit: Fit::Cover,
            tiled: false,
            tiles: 4.0,
            shift: 0.0,
            tint: RgbaF32::WHITE,
            enlarged: ImageFilter::Linear,
            shrunk: ImageFilter::Linear,
            taps: ImageDownsample::Peak,
        }
    }
}

impl Demo for Images {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Paint,
            seen_in: &[Page::Develop],
            apis: &[
                api!(Assets::stream_image),
                api!(ImagePaint::fit),
                api!(ImagePaint::tile),
                api!(ImagePaint::tint),
                api!(ImagePaint::mag_filter),
                api!(ImagePaint::min_filter),
                api!(ImagePaint::downsample),
                api!(ImageHandle::is_resident),
            ],
        }),
        label: "Images",
        blurb: "A paint of any shape: fitted, tiled, tinted. A large one streams, so no frame waits for it.",
        gestures: &[],
        source: source!("src/demos/paint/images.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Cover",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Contain",
            set: |d| {
                *d = Self {
                    fit: Fit::Contain,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Stretched",
            set: |d| {
                *d = Self {
                    fit: Fit::Fill,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "1:1",
            set: |d| {
                *d = Self {
                    fit: Fit::Natural,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Tinted",
            set: |d| {
                *d = Self {
                    tint: RgbaF32::hex(0xff8a5c),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Pixel art",
            set: |d| {
                *d = Self {
                    picture: Picture::Sprite,
                    fit: Fit::Contain,
                    enlarged: ImageFilter::Nearest,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Smoothed",
            set: |d| {
                *d = Self {
                    picture: Picture::Sprite,
                    fit: Fit::Contain,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Tiled",
            set: |d| {
                *d = Self {
                    picture: Picture::Sprite,
                    tiled: true,
                    enlarged: ImageFilter::Nearest,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Every star kept",
            set: |d| {
                *d = Self {
                    tiled: true,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Stars lost",
            set: |d| {
                *d = Self {
                    tiled: true,
                    taps: ImageDownsample::Single,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Streamed",
            set: |d| {
                *d = Self {
                    picture: Picture::Night,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(picture), &PICTURES);
        inspector.group("Placed");
        inspector.choice(field!(fit), &FITS);
        inspector.flag(field!(tiled));
        let times = Number {
            range: 1.0..=12.0,
            step: 0.5,
            unit: "×",
        };
        inspector.number(field!(tiles), times);
        let share = Number {
            range: 0.0..=1.0,
            step: 0.05,
            unit: "",
        };
        inspector.number(field!(shift), share);
        inspector.group("Sampled");
        inspector.color(field!(tint));
        inspector.choice(field!(enlarged), &FILTERS);
        inspector.choice(field!(shrunk), &FILTERS);
        inspector.choice(field!(taps), &DOWNSAMPLES);
    }

    fn prepare(&mut self, app: &mut AppState) {
        // Loading takes `Assets`, which the app holds and a record does not.
        app.pictures.ready(&mut app.assets, self.picture);
    }

    fn stage(&self, ui: &mut Ui, app: &AppState, _k: Kit) {
        let image = app.pictures.handle(self.picture);
        let mut paint = ImagePaint::new(image)
            .fit(self.fit)
            .tint(self.tint)
            .mag_filter(self.enlarged)
            .min_filter(self.shrunk)
            .downsample(self.taps);
        if self.tiled {
            paint = paint.tile(Vec2::splat(self.shift), Vec2::splat(self.tiles));
        }
        Canvas::new()
            .size(SizeSpec::FILL)
            .margin(M.space.xl)
            .show(ui, |canvas| {
                canvas
                    .ui()
                    .add_shape(Shape::rect().corners(M.radius.card), paint);
            });
    }
}

/// The demo's images, the streamed one asked for as it first shows.
#[derive(Debug)]
pub(crate) struct Pictures {
    stars: MadeImage,
    sprite: MadeImage,
    night: Option<Night>,
}

/// The streamed image: the stars stand in for it until its last band lands.
#[derive(Debug)]
struct Night {
    handle: ImageHandle,
    landed: bool,
}

impl Pictures {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        Self {
            stars: MadeImage::new(assets, stars),
            sprite: MadeImage::new(assets, sprite),
            night: None,
        }
    }

    /// Write again what a new device does not hold; the night sky streams again as it next shows.
    pub(crate) fn refill(&mut self, assets: &mut Assets) {
        self.stars.refill(assets);
        self.sprite.refill(assets);
        self.night
            .take_if(|night| night.landed && !night.handle.is_resident());
    }

    /// Ask for `picture` where it streams, and see whether it landed.
    fn ready(&mut self, assets: &mut Assets, picture: Picture) {
        if picture != Picture::Night {
            return;
        }
        let night = self.night.get_or_insert_with(|| Night {
            handle: assets
                .stream_image(night())
                .expect("a showcase image fits every supported GPU"),
            landed: false,
        });
        night.landed = night.handle.is_resident();
    }

    /// `picture`, [ready](Self::ready).
    fn handle(&self, picture: Picture) -> ImageHandle {
        match picture {
            Picture::Stars => self.stars.handle().clone(),
            Picture::Sprite => self.sprite.handle().clone(),
            Picture::Night => self
                .night
                .as_ref()
                .filter(|night| night.landed)
                .map_or_else(|| self.stars.handle().clone(), |night| night.handle.clone()),
        }
    }
}

/// 4×4 texels, which any stage enlarges, so the two filters differ at a glance.
fn sprite() -> Image {
    const ROWS: [[u32; 4]; 4] = [
        [0xe6_3c3c, 0xe6_c83c, 0x3c_c85a, 0x3c_78e6],
        [0xe6_783c, 0xf0_f0f0, 0x1e_1e1e, 0x8c_3cc8],
        [0x3c_c8c8, 0x1e_1e1e, 0xf0_f0f0, 0xc8_3c8c],
        [0x78_c83c, 0x3c_3c78, 0xc8_c878, 0x78_1e1e],
    ];
    let mut image = Image::blank(UVec2::splat(4));
    let texels = image.texels_mut();
    for (texel, color) in texels.iter_mut().zip(ROWS.into_iter().flatten()) {
        *texel = SrgbaU8::hex(color);
    }
    image
}

/// 512² of near black with stars of one texel each, the worst case for shrinking: one bilinear tap
/// a pixel misses most of them.
fn stars() -> Image {
    sky(512, 900, |_| SrgbaU8::new(6, 8, 14, 255))
}

/// 2048², 16 MiB of texels, which two frames of the stream carry: a glow over the horizon under
/// 6,000 stars.
fn night() -> Image {
    sky(2048, 6000, |height| {
        let glow = height * height * height;
        let ground = RgbaF32::hex(0x0b1026);
        let horizon = RgbaF32::hex(0xf0803c);
        RgbaF32::new(
            ground.r + (horizon.r - ground.r) * glow,
            ground.g + (horizon.g - ground.g) * glow,
            ground.b + (horizon.b - ground.b) * glow,
            1.0,
        )
        .to_srgba8()
    })
}

/// A square of `side` texels whose rows take `ground` of their height, 0 to 1, under `count` stars,
/// some warm and some cool, always the same.
fn sky(side: u16, count: u32, ground: fn(f32) -> SrgbaU8) -> Image {
    let mut image = Image::blank(UVec2::splat(u32::from(side)));
    for row in 0..side {
        let color = ground(f32::from(row) / f32::from(side));
        image.row_mut(u32::from(row)).fill(color);
    }
    let width = usize::from(side);
    let texels = image.texels_mut();
    // xorshift64, from a fixed seed.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let [low, high, magnitude, hue, ..] = state.to_le_bytes();
        let [x, y, ..] = (state >> 32).to_le_bytes();
        let at =
            |coarse: u8, fine: u8| usize::from(u16::from_le_bytes([fine, coarse])) * width / 65_536;
        let light = 90 + magnitude % 166;
        let dim = light - light / 3;
        texels[at(low, x) * width + at(high, y)] = if hue & 1 == 0 {
            SrgbaU8::new(light, light - light / 8, dim, 255)
        } else {
            SrgbaU8::new(dim, light - light / 8, light, 255)
        };
    }
    image
}

#[cfg(test)]
mod tests {
    use crate::action::Action;
    use palantir::glam::UVec2;
    use palantir::internals::headless_test_gpu;
    use palantir::{Harness, HarnessDepth};

    use crate::demos::paint::images::{Images, sprite, stars};
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::set_preset;

    #[test]
    fn the_made_pictures_hold_their_texels() {
        let sprite = sprite();
        let [first, .., last] = sprite.texels() else {
            panic!("16 texels")
        };
        assert_eq!(
            [first.r, first.g, first.b, first.a],
            [0xe6, 0x3c, 0x3c, 255]
        );
        assert_eq!([last.r, last.g, last.b, last.a], [0x78, 0x1e, 0x1e, 255]);
        let stars = stars();
        let lit = stars.texels().iter().filter(|texel| texel.g > 8).count();
        assert!(
            lit > 800,
            "{lit} of 900 stars, as a few fall on one another"
        );
        assert!(lit <= 900);
    }

    /// The streamed picture takes more than the frame that asks for it, and a new device, which
    /// holds none of the pictures, gets each one again.
    #[test]
    fn a_new_device_gets_every_picture_again() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .actions()
            .build();
        let mut shell = Shell::open(Page::Images, h.assets());
        let mut land = |h: &mut Harness<Action>| {
            for frame in 1..=6 {
                set_preset::<Images>(&mut shell, "Streamed");
                h.frame_app(&mut shell);
                if shell
                    .app
                    .pictures
                    .night
                    .as_ref()
                    .is_some_and(|night| night.landed)
                {
                    return frame;
                }
            }
            panic!("the picture never landed");
        };
        assert!(land(&mut h) > 1);
        h.recover(gpu.handles());
        assert!(land(&mut h) > 1);
    }
}
