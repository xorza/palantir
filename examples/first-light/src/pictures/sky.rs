//! [`Sky`]: what the telescope looks at, and the frames it takes of it: a photograph of the Andromeda
//! Galaxy, through each filter, under the glow of a town.

use std::array;
use std::f32::consts::TAU;

use palantir::glam::{UVec2, Vec2, Vec3};
use palantir::{RgbaF32, SrgbaU8};

use crate::noise;
use crate::pictures::plate::{LUMA, Lift, Plate, SIZE, TEXELS};
use crate::process::graph::LIFT;
use crate::settings::config::Filter;

/// [Andromeda (M31)](https://www.flickr.com/photos/133259498@N05/55042239452/) by Giuseppe
/// Donatiello, CC0, cropped to 3 by 2 and scaled to [`SIZE`].
const PHOTO: &[u8] = include_bytes!("../../assets/andromeda.jpg");

const FILTERS: usize = Filter::ALL.len();

/// The light of the town over the middle of the picture, and what it gains toward a corner.
const GLOW: Vec3 = Vec3::new(0.085, 0.066, 0.055);
const GLOW_SLOPE: Vec2 = Vec2::new(0.55, 0.45);

#[derive(Debug)]
pub(super) struct Sky {
    /// What each filter lets through, once no noise is left.
    light: [Vec<f32>; FILTERS],
    /// Noise of 1 for each filter.
    grain: [Vec<f32>; FILTERS],
}

impl Sky {
    pub(super) fn new() -> Self {
        let mut color = galaxy();
        for (idx, color) in color.iter_mut().enumerate() {
            *color += GLOW * (1.0 + place(idx).dot(GLOW_SLOPE));
        }
        let through = |filter: Filter, color: Vec3| match filter {
            Filter::Luminance => color.dot(LUMA),
            Filter::Red => color.x,
            Filter::Green => color.y,
            Filter::Blue => color.z,
        };
        Self {
            light: Filter::ALL
                .map(|filter| color.iter().map(|&color| through(filter, color)).collect()),
            grain: array::from_fn(|filter| (0..TEXELS).map(|idx| gaussian(idx, filter)).collect()),
        }
    }

    /// The mean of the frames `filter` gathered `seconds` of light in, `None` for none. A mean's
    /// noise falls with the root of the light in it, and counting light is noisier where there is
    /// more; so one grain, scaled, stands for any count of frames.
    pub(super) fn stack(&self, filter: Filter, seconds: u32) -> Option<Plate> {
        if seconds == 0 {
            return None;
        }
        // Clear glass lets three times a color's light through.
        let each: f32 = match filter {
            Filter::Luminance => 0.45,
            Filter::Red | Filter::Green | Filter::Blue => 0.78,
        };
        let noise = each / (seconds as f32).sqrt();
        let texels = self.light[filter as usize]
            .iter()
            .zip(&self.grain[filter as usize])
            .map(|(light, grain)| light + noise * light.sqrt() * grain)
            .collect();
        Some(Plate::mono(texels))
    }
}

/// The light the photograph was made of. It was lifted once to be seen, so the lift the graph opens
/// with is taken off here, and the graph puts it back.
fn galaxy() -> Vec<Vec3> {
    let photo = image::load_from_memory(PHOTO).expect("the photograph is a JPEG");
    let photo = photo.into_rgb8();
    assert_eq!(UVec2::from(photo.dimensions()), SIZE);
    let lift = Lift::of(LIFT);
    photo
        .pixels()
        .map(|pixel| {
            let [r, g, b] = pixel.0;
            let shown = RgbaF32::from(SrgbaU8::rgb(r, g, b));
            let shown = Vec3::new(shown.r, shown.g, shown.b);
            lift.share_before(shown.dot(LUMA)) * shown
        })
        .collect()
}

/// Where the texel `idx` lies from the middle, in the picture's heights.
fn place(idx: usize) -> Vec2 {
    let (col, row) = (idx as u32 % SIZE.x, idx as u32 / SIZE.x);
    let from_corner = Vec2::new(col as f32 + 0.5, row as f32 + 0.5);
    (from_corner - 0.5 * SIZE.as_vec2()) / SIZE.y as f32
}

/// Noise around 0 with a spread of 1, by Box and Muller's transform.
fn gaussian(idx: usize, filter: usize) -> f32 {
    let row = 2.0 * filter as f32 + 1000.0;
    let random = |row: f32| noise::hash(Vec2::new(idx as f32, row));
    let far = (-2.0 * (1.0 - random(row)).ln()).sqrt();
    far * (TAU * random(row + 1.0)).cos()
}

#[cfg(test)]
mod tests {
    use crate::pictures::plate::{Plate, TEXELS};
    use crate::pictures::sky::{PHOTO, Sky, galaxy, gaussian};
    use crate::process::graph::LIFT;
    use crate::settings::config::Filter;

    /// The graph's opening lift gives the photograph back, to the last bit of a byte.
    #[test]
    fn the_opening_lift_shows_the_photograph() {
        let photo = image::load_from_memory(PHOTO).unwrap().into_rgb8();
        let galaxy = galaxy();
        let channel =
            |channel: usize| Plate::mono(galaxy.iter().map(|light| light[channel]).collect());
        let [r, g, b] = [0, 1, 2].map(channel);
        let plate = Plate::combine(None, [Some(&r), Some(&g), Some(&b)], 1.0);
        let shown = plate.unwrap().stretch(LIFT).image(1);
        for (shown, photo) in shown.texels().iter().zip(photo.pixels()) {
            let bytes = [shown.r, shown.g, shown.b];
            for (shown, photo) in bytes.into_iter().zip(photo.0) {
                assert!(shown.abs_diff(photo) <= 1, "{shown} for {photo}");
            }
        }
    }

    /// Noise around 0 of spread 1, and another one for each filter.
    #[test]
    fn the_grain_is_noise_of_one() {
        for filter in [0, 3] {
            let (mut sum, mut squares, mut both) = (0.0, 0.0, 0.0);
            for idx in 0..TEXELS {
                let grain = f64::from(gaussian(idx, filter));
                sum += grain;
                squares += grain * grain;
                both += grain * f64::from(gaussian(idx, 1));
            }
            let count = TEXELS as f64;
            assert!((sum / count).abs() < 0.01, "{filter}: {}", sum / count);
            assert!(
                (squares / count - 1.0).abs() < 0.01,
                "{filter}: {}",
                squares / count
            );
            assert!((both / count).abs() < 0.01, "{filter}: {}", both / count);
        }
    }

    /// Four times the light halves what a stack strays from the sky; no light is no picture, and
    /// each filter sees its own.
    #[test]
    fn four_times_the_frames_halve_the_grain() {
        let sky = Sky::new();
        assert_eq!(sky.stack(Filter::Red, 0), None);
        for filter in Filter::ALL {
            let light = &sky.light[filter as usize];
            assert!(light.iter().all(|&light| light.is_finite() && light > 0.0));
            let strays = |seconds| {
                let plate = sky.stack(filter, seconds).unwrap();
                let pairs = plate.texels().iter().zip(light);
                pairs
                    .map(|(a, b)| f64::from(a - b).powi(2))
                    .sum::<f64>()
                    .sqrt()
            };
            let ratio = strays(1200) / strays(4800);
            assert!((ratio - 2.0).abs() < 1e-3, "{filter:?}: {ratio}");
        }
        assert_ne!(sky.light[0], sky.light[1]);
        assert_ne!(sky.light[1], sky.light[3]);
    }
}
