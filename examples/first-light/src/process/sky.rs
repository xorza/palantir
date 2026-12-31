//! [`Sky`]: what the telescope looks at, and the frames it takes of it. The Andromeda Galaxy as code
//! draws it, through each filter, under the glow of a town.

use std::array;
use std::f32::consts::TAU;

use palantir::glam::{Vec2, Vec3};

use crate::noise::{self, smoothstep};
use crate::process::plate::{LUMA, Plate, SIZE, TEXELS};
use crate::settings::config::Filter;

const FILTERS: usize = Filter::ALL.len();

/// The light of the town over the middle of the picture, and what it gains toward a corner.
const GLOW: Vec3 = Vec3::new(0.085, 0.066, 0.055);
const GLOW_SLOPE: Vec2 = Vec2::new(0.55, 0.45);

const WARM: Vec3 = Vec3::new(1.0, 0.8, 0.58);
const YOUNG: Vec3 = Vec3::new(0.72, 0.88, 1.25);
const NEBULA: Vec3 = Vec3::new(1.3, 0.35, 0.6);

/// The rows of texels in the picture's height, its unit of length.
const HEIGHT: f32 = SIZE.y as f32;

#[derive(Debug)]
pub(super) struct Sky {
    /// What each filter lets through, once no noise is left.
    light: [Vec<f32>; FILTERS],
    /// Noise of 1 for each filter.
    grain: [Vec<f32>; FILTERS],
}

impl Sky {
    pub(super) fn new() -> Self {
        let mut color: Vec<Vec3> = (0..TEXELS).map(|idx| galaxy(place(idx))).collect();
        stars(&mut color);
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
            Filter::Luminance => 1.4,
            Filter::Red | Filter::Green | Filter::Blue => 2.4,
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

/// Where the texel `idx` lies from the middle, in the picture's heights.
fn place(idx: usize) -> Vec2 {
    let (col, row) = (idx as u32 % SIZE.x, idx as u32 / SIZE.x);
    let from_corner = Vec2::new(col as f32 + 0.5, row as f32 + 0.5);
    (from_corner - 0.5 * SIZE.as_vec2()) / HEIGHT
}

/// The galaxy's light at `at`: a warm bulge in a disc seen from its side, whose two arms hold young
/// blue stars, pink nebulas and lanes of dust; and the two small ones beside it.
fn galaxy(at: Vec2) -> Vec3 {
    /// How it lies in the picture, and how far the disc is tilted from us.
    const TURN: f32 = -0.62;
    const TILT: f32 = 0.3;
    let flat = Vec2::from_angle(-TURN).rotate(at);
    let disc = flat / Vec2::new(1.0, TILT);
    let out = disc.length();
    let grain = noise::layered(9.0 * disc + 40.0, 4);
    let phase = 2.0 * disc.y.atan2(disc.x) + 6.5 * (out + 0.06).ln() + 2.4 * (grain - 0.5);
    let arm = (0.5 + 0.5 * phase.cos()).powi(2);
    let clump = noise::layered(34.0 * disc + 7.0, 3);

    let old = 0.17 * (-out / 0.17).exp() * WARM;
    let young = 0.26 * (-out / 0.24).exp() * smoothstep(0.08, 0.3, out) * arm;
    let nebulas = 0.5 * young * smoothstep(0.55, 0.75, clump);
    let mut light = old + young * (0.35 + 1.2 * clump) * YOUNG + nebulas * NEBULA;
    // The dust lies on the inner side of each arm, and darkens most the half that is nearer to us.
    let lane = (0.5 + 0.5 * (phase + 1.5).cos()).powi(3) * smoothstep(0.05, 0.16, out);
    let nearer = 0.55 + 0.35 * smoothstep(-0.1, 0.1, disc.y);
    light *= Vec3::ONE - nearer * lane * (0.5 + grain) * Vec3::new(0.75, 0.88, 1.0);

    let round = |middle: Vec2, squash: f32| ((flat - middle) / Vec2::new(1.0, squash)).length();
    let bulge = round(Vec2::ZERO, 0.62);
    light += (1.1 * (-bulge / 0.014).exp() + 0.3 * (-bulge / 0.055).exp()) * WARM;
    light += 0.5 * (-round(Vec2::new(-0.06, 0.13), 0.9) / 0.012).exp() * WARM;
    light += 0.11 * (-round(Vec2::new(0.1, -0.22), 0.5) / 0.04).exp() * WARM;
    light
}

/// Lay the stars of our own galaxy over `color`: many faint ones and few bright, as wide as the air
/// smears a point.
fn stars(color: &mut [Vec3]) {
    const COUNT: u32 = 520;
    /// How many texels from its middle a star's light is laid.
    const REACH: u32 = 9;
    for star in 0..COUNT {
        let random = |which: f32| noise::hash(Vec2::new(star as f32, -7.0 - which));
        let at = Vec2::new(random(0.0), random(1.0)) * SIZE.as_vec2();
        let bright = 0.02 / (random(2.0) + 0.008);
        let ink = Vec3::new(1.1, 0.75, 0.5).lerp(Vec3::new(0.75, 0.9, 1.3), random(3.0));
        let middle = at.as_uvec2();
        let near =
            |middle: u32, end: u32| middle.saturating_sub(REACH)..(middle + REACH + 1).min(end);
        for row in near(middle.y, SIZE.y) {
            for col in near(middle.x, SIZE.x) {
                let from = Vec2::new(col as f32 + 0.5, row as f32 + 0.5) - at;
                let square = from.length_squared();
                // A core, and the wide faint foot of a real star's image.
                let foot = 0.012 / (1.0 + 0.35 * square) * (1.0 - square / 100.0).max(0.0);
                let share = (-square / 1.3).exp() + foot;
                color[(row * SIZE.x + col) as usize] += bright * share * ink;
            }
        }
    }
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
    use crate::process::plate::TEXELS;
    use crate::process::sky::{Sky, gaussian};
    use crate::settings::config::Filter;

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
