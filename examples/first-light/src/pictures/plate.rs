//! [`Plate`]: a picture in linear light, and what the graph's steps do to one.

use std::f32::consts::LN_10;

use palantir::glam::{UVec2, Vec3};
use palantir::{Image, RgbaF32};

/// Every plate's size in texels.
pub(crate) const SIZE: UVec2 = UVec2::new(1200, 800);
const COLS: usize = SIZE.x as usize;
const ROWS: usize = SIZE.y as usize;
pub(super) const TEXELS: usize = COLS * ROWS;

/// How much of each color's light the eye sees, Rec. 709's weights; they sum to 1.
pub(super) const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// A picture in linear light, of one channel or three; 1 shows as white, and what is over it or
/// under 0 is kept.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plate {
    /// One channel after another, each row by row from the top.
    texels: Vec<f32>,
}

impl Plate {
    pub(super) fn mono(texels: Vec<f32>) -> Self {
        assert_eq!(texels.len(), TEXELS);
        Self { texels }
    }

    fn channels(&self) -> impl Iterator<Item = &[f32]> {
        self.texels
            .as_chunks::<TEXELS>()
            .0
            .iter()
            .map(<[f32; TEXELS]>::as_slice)
    }

    /// Each texel's color, row by row from the top.
    pub(crate) fn colors(&self) -> impl Iterator<Item = Vec3> {
        (0..TEXELS).map(|idx| self.color(idx))
    }

    /// The color of the texel `idx`, gray on a plate of one channel.
    pub(crate) fn color(&self, idx: usize) -> Vec3 {
        if self.texels.len() == TEXELS {
            Vec3::splat(self.texels[idx])
        } else {
            Vec3::new(
                self.texels[idx],
                self.texels[TEXELS + idx],
                self.texels[2 * TEXELS + idx],
            )
        }
    }

    /// What the eye sees of the texel `idx`.
    fn luma(&self, idx: usize) -> f32 {
        if self.texels.len() == TEXELS {
            self.texels[idx]
        } else {
            self.color(idx).dot(LUMA)
        }
    }

    /// Each channel through `step`, which reads one and writes one.
    fn each(&self, mut step: impl FnMut(&[f32], &mut [f32])) -> Self {
        let mut texels = vec![0.0; self.texels.len()];
        for (from, to) in self.channels().zip(texels.as_chunks_mut::<TEXELS>().0) {
            step(from, to);
        }
        Self { texels }
    }

    /// One picture of up to four plates: the light of `luminance` in the colors of the other three,
    /// `strength` of them. A plate that is missing takes the place of none: a color reads as
    /// neutral, and the luminance as what the colors give. `None` where all are missing.
    pub(super) fn combine(
        luminance: Option<&Self>,
        colors: [Option<&Self>; 3],
        strength: f32,
    ) -> Option<Self> {
        let present = colors.iter().flatten().count();
        if luminance.is_none() && present == 0 {
            return None;
        }
        let mut texels = vec![0.0; 3 * TEXELS];
        for idx in 0..TEXELS {
            let read = colors.map(|plate| plate.map(|plate| plate.luma(idx)));
            let light = luminance.map(|plate| plate.luma(idx));
            let neutral =
                light.unwrap_or_else(|| read.iter().flatten().sum::<f32>() / present as f32);
            let color = Vec3::from_array(read.map(|value| value.unwrap_or(neutral)));
            let luma = color.dot(LUMA);
            // Added and not scaled, so the grain of a dark sky is never divided by next to nothing.
            let shown = light.unwrap_or(luma) + strength * (color - luma);
            for (channel, value) in shown.to_array().into_iter().enumerate() {
                texels[channel * TEXELS + idx] = value;
            }
        }
        Some(Self { texels })
    }

    /// Take `strength` of the sky's glow off: a plane laid through the tiles along the edge, where
    /// the least of the galaxy is.
    pub(super) fn flatten(&self, strength: f32) -> Self {
        let mut tile = Vec::with_capacity(TILE * TILE);
        self.each(|from, to| {
            let glow = Glow::of(from, &mut tile);
            for (idx, (to, from)) in to.iter_mut().zip(from).enumerate() {
                *to = from - strength * glow.at(idx % COLS, idx / COLS);
            }
        })
    }

    /// Take the grain off by the [guided filter](https://people.csail.mit.edu/kaiming/eccv10/): in
    /// each small window a channel becomes a straight line of the luminance, as flat as the noise
    /// makes it. All channels follow one guide, so no star gets a ring of one color. At 1 a detail
    /// has to stand eight times over the noise to keep half of itself.
    pub(super) fn denoise(&self, strength: f32) -> Self {
        if strength == 0.0 {
            return self.clone();
        }
        let guide: Vec<f32> = (0..TEXELS).map(|idx| self.luma(idx)).collect();
        let squares: Vec<f32> = guide.iter().map(|light| light * light).collect();
        let level = window_means(&guide);
        let mut spread = window_means(&squares);
        for (spread, level) in spread.iter_mut().zip(&level) {
            *spread = (*spread - level * level).max(0.0);
        }
        // Over 0 also where the picture is even, so nothing is divided by 0.
        let limit = (8.0 * strength * noise(&guide)).powi(2).max(1e-14);
        self.each(|from, to| {
            let products: Vec<f32> = from.iter().zip(&guide).map(|(a, b)| a * b).collect();
            let mut slope = window_means(&products);
            let mut foot = window_means(from);
            for idx in 0..TEXELS {
                let together = slope[idx] - foot[idx] * level[idx];
                slope[idx] = together / (spread[idx] + limit);
                foot[idx] -= slope[idx] * level[idx];
            }
            let (slope, foot) = (window_means(&slope), window_means(&foot));
            for (idx, to) in to.iter_mut().enumerate() {
                *to = slope[idx] * guide[idx] + foot[idx];
            }
        })
    }

    /// Add the details a few texels wide once more, `strength` twofold.
    pub(super) fn sharpen(&self, strength: f32) -> Self {
        let mut near = vec![0.0; TEXELS];
        let mut far = vec![0.0; TEXELS];
        let mut across = vec![0.0; TEXELS];
        self.each(|from, to| {
            blur(from, &mut across, &mut near, 1);
            blur(&near, &mut across, &mut far, 2);
            for ((to, from), far) in to.iter_mut().zip(from).zip(&far) {
                *to = from + 2.0 * strength * (from - far);
            }
        })
    }

    /// Lift what is dark and hold white where it is, on the light alone, so no color shifts: 0
    /// leaves the plate as it is, and 1 makes the darkest a hundred and thirty times brighter.
    pub(super) fn stretch(&self, strength: f32) -> Self {
        if strength == 0.0 {
            return self.clone();
        }
        let lift = Lift::of(strength);
        let gains: Vec<f32> = (0..TEXELS).map(|idx| lift.gain(self.luma(idx))).collect();
        self.each(|from, to| {
            for ((to, from), gain) in to.iter_mut().zip(from).zip(&gains) {
                *to = gain * from;
            }
        })
    }

    /// The plate as a screen shows it, each `side` by `side` texels as one.
    pub(crate) fn image(&self, side: u32) -> Image {
        let mut image = Image::blank(SIZE / side);
        let share = 1.0 / (side * side) as f32;
        image.fill_with(|at| {
            let mut sum = Vec3::ZERO;
            for row in at.y * side..(at.y + 1) * side {
                for col in at.x * side..(at.x + 1) * side {
                    sum += self.color((row * SIZE.x + col) as usize);
                }
            }
            let shown = (share * sum).clamp(Vec3::ZERO, Vec3::ONE);
            RgbaF32::new(shown.x, shown.y, shown.z, 1.0).to_srgba8()
        });
        image
    }
}

/// The curve of [Lupton et al.](https://arxiv.org/abs/astro-ph/0312483), `asinh(β light) / asinh(β)`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lift {
    softening: f32,
    white: f32,
}

impl Lift {
    /// The lift of a `strength` over 0.
    pub(super) fn of(strength: f32) -> Self {
        let softening = (3.0 * strength * LN_10).exp_m1();
        Self {
            softening,
            white: softening.asinh(),
        }
    }

    /// How many times brighter `light` gets.
    fn gain(self, light: f32) -> f32 {
        // The curve's slope in the dark, which what lies under 0 keeps.
        if light <= 1e-6 {
            self.softening / self.white
        } else {
            (self.softening * light).asinh() / (self.white * light)
        }
    }

    /// The share of `shown` that was there before the lift.
    pub(super) fn share_before(self, shown: f32) -> f32 {
        if shown <= 1e-6 {
            self.white / self.softening
        } else {
            (self.white * shown).sinh() / (self.softening * shown)
        }
    }
}

/// The side of the tiles the glow is read from.
const TILE: usize = 100;

/// A sky's glow over one channel: `level` in the middle, and what it gains a tile to the right and
/// a tile down.
#[derive(Clone, Copy, Debug)]
struct Glow {
    level: f32,
    right: f32,
    down: f32,
}

impl Glow {
    /// The plane under the medians of the tiles along the edge: tilted as they are by least squares,
    /// and as high as the darkest one lets it be, as the galaxy reaches into the others. The tiles
    /// lie alike on both sides of the middle, so each tilt is a sum of its own.
    fn of(channel: &[f32], tile: &mut Vec<f32>) -> Self {
        const ACROSS: usize = COLS / TILE;
        const DOWN: usize = ROWS / TILE;
        let mut medians = Vec::with_capacity(2 * (ACROSS + DOWN));
        for row in 0..DOWN {
            for col in 0..ACROSS {
                if (1..ACROSS - 1).contains(&col) && (1..DOWN - 1).contains(&row) {
                    continue;
                }
                tile.clear();
                for line in row * TILE..(row + 1) * TILE {
                    let from = line * COLS + col * TILE;
                    tile.extend_from_slice(&channel[from..from + TILE]);
                }
                let x = col as f32 - 0.5 * (ACROSS - 1) as f32;
                let y = row as f32 - 0.5 * (DOWN - 1) as f32;
                medians.push(Vec3::new(x, y, median(tile)));
            }
        }
        let tilt = |axis: usize| {
            let along: f32 = medians.iter().map(|at| at[axis] * at.z).sum();
            let squares: f32 = medians.iter().map(|at| at[axis] * at[axis]).sum();
            along / squares
        };
        let (right, down) = (tilt(0), tilt(1));
        let level = medians
            .iter()
            .map(|at| at.z - right * at.x - down * at.y)
            .fold(f32::INFINITY, f32::min);
        Self { level, right, down }
    }

    fn at(self, col: usize, row: usize) -> f32 {
        let from_middle =
            |idx: usize, count: usize| (idx as f32 - 0.5 * (count - 1) as f32) / TILE as f32;
        self.level + self.right * from_middle(col, COLS) + self.down * from_middle(row, ROWS)
    }
}

/// The value half of `values` lie under; it puts them out of order.
fn median(values: &mut [f32]) -> f32 {
    let half = values.len() / 2;
    *values.select_nth_unstable_by(half, f32::total_cmp).1
}

/// The spread of the noise in `channel`, from the details one texel wide: most of those are noise.
fn noise(channel: &[f32]) -> f32 {
    /// What the details keep of noise of 1, and the median of its size.
    const KEPT: f32 = 0.889;
    const MEDIAN: f32 = 0.6745;
    let mut smooth = vec![0.0; TEXELS];
    blur(channel, &mut vec![0.0; TEXELS], &mut smooth, 1);
    let details = channel.iter().zip(&smooth);
    let mut sizes: Vec<f32> = details.map(|(a, b)| (a - b).abs()).collect();
    median(&mut sizes) / (MEDIAN * KEPT)
}

/// The mean of the window of 11 by 11 texels around each, of what of it lies in the picture. A sum
/// runs along with the window, so a wider one costs no more.
fn window_means(from: &[f32]) -> Vec<f32> {
    const REACH: usize = 5;
    let held = |idx: usize, count: usize| (idx + REACH + 1).min(count) - idx.saturating_sub(REACH);
    let mut across = vec![0.0; TEXELS];
    let rows = from.as_chunks::<COLS>().0;
    for (from, across) in rows.iter().zip(across.as_chunks_mut::<COLS>().0) {
        // In `f64`, so a bright star leaves nothing behind in the dark after it.
        let mut sum: f64 = from[..REACH].iter().copied().map(f64::from).sum();
        for (col, across) in across.iter_mut().enumerate() {
            if let Some(&next) = from.get(col + REACH) {
                sum += f64::from(next);
            }
            if col > REACH {
                sum -= f64::from(from[col - REACH - 1]);
            }
            *across = (sum / held(col, COLS) as f64) as f32;
        }
    }
    let rows = across.as_chunks::<COLS>().0;
    let mut sums = vec![0.0_f64; COLS];
    for row in &rows[..REACH] {
        for (sum, &next) in sums.iter_mut().zip(row) {
            *sum += f64::from(next);
        }
    }
    let mut means = vec![0.0; TEXELS];
    for (row, means) in means.as_chunks_mut::<COLS>().0.iter_mut().enumerate() {
        if let Some(next) = rows.get(row + REACH) {
            for (sum, &next) in sums.iter_mut().zip(next) {
                *sum += f64::from(next);
            }
        }
        if row > REACH {
            for (sum, &last) in sums.iter_mut().zip(&rows[row - REACH - 1]) {
                *sum -= f64::from(last);
            }
        }
        let share = 1.0 / held(row, ROWS) as f64;
        for (mean, sum) in means.iter_mut().zip(&sums) {
            *mean = (share * sum) as f32;
        }
    }
    means
}

/// `from` through the B3 spline, `1 4 6 4 1` over 16, its taps `gap` texels apart, first along the
/// rows into `across`, then down them into `to`. The edge's texels go on past it.
fn blur(from: &[f32], across: &mut [f32], to: &mut [f32], gap: usize) {
    let taps = |far: f32, near: f32, middle: f32| (far + 4.0 * near + 6.0 * middle) / 16.0;
    let places = |idx: usize, last: usize| {
        (
            [idx.saturating_sub(2 * gap), (idx + 2 * gap).min(last)],
            [idx.saturating_sub(gap), (idx + gap).min(last)],
        )
    };
    for (from, across) in from
        .as_chunks::<COLS>()
        .0
        .iter()
        .zip(across.as_chunks_mut::<COLS>().0)
    {
        for (col, across) in across.iter_mut().enumerate() {
            let (far, near) = places(col, COLS - 1);
            *across = taps(
                from[far[0]] + from[far[1]],
                from[near[0]] + from[near[1]],
                from[col],
            );
        }
    }
    let line = |row: usize| &across[row * COLS..(row + 1) * COLS];
    for (row, to) in to.as_chunks_mut::<COLS>().0.iter_mut().enumerate() {
        let (far, near) = places(row, ROWS - 1);
        let (far, near) = (far.map(line), near.map(line));
        for ((col, to), middle) in to.iter_mut().enumerate().zip(line(row)) {
            *to = taps(
                far[0][col] + far[1][col],
                near[0][col] + near[1][col],
                *middle,
            );
        }
    }
}

/// What the tests of the sky read of a plate.
#[cfg(test)]
mod test_internals {
    use crate::pictures::plate::Plate;

    impl Plate {
        pub(crate) fn texels(&self) -> &[f32] {
            &self.texels
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::SrgbaU8;
    use palantir::glam::{UVec2, Vec2, Vec3};

    use crate::noise;
    use crate::pictures::plate::{COLS, LUMA, Plate, ROWS, SIZE, TEXELS, window_means};

    fn made(texel: impl Fn(usize, usize) -> f32) -> Plate {
        Plate::mono(
            (0..TEXELS)
                .map(|idx| texel(idx % COLS, idx / COLS))
                .collect(),
        )
    }

    fn even(value: f32) -> Plate {
        made(|_, _| value)
    }

    fn farthest(a: &Plate, b: &Plate) -> f32 {
        assert_eq!(a.texels.len(), b.texels.len());
        let apart = a.texels.iter().zip(&b.texels).map(|(a, b)| (a - b).abs());
        apart.fold(0.0, f32::max)
    }

    /// The root of the mean square of a plate around `middle`.
    fn spread(plate: &Plate, middle: f32) -> f32 {
        let sum: f64 = plate
            .texels
            .iter()
            .map(|v| f64::from(v - middle).powi(2))
            .sum();
        (sum / plate.texels.len() as f64).sqrt() as f32
    }

    /// Red alone, 0.5 over a luminance of 0.2: the others read as the luminance, the light comes out
    /// at 0.2, and red over the others by 0.3; at no strength it is gray, and with no plate nothing.
    #[test]
    fn a_picture_takes_its_light_from_the_luminance() {
        let (light, red) = (even(0.2), even(0.5));
        let color = |plate: Option<Plate>| plate.unwrap().color(7);
        let shown = color(Plate::combine(Some(&light), [Some(&red), None, None], 1.0));
        assert!((shown.dot(LUMA) - 0.2).abs() < 1e-6);
        assert!((shown.x - shown.y - 0.3).abs() < 1e-6);
        assert_eq!(shown.y, shown.z);
        let gray = color(Plate::combine(Some(&light), [Some(&red), None, None], 0.0));
        assert_eq!(gray, Vec3::splat(0.2));
        // With no luminance the colors stand as they are, a missing one the mean of the others.
        let bare = color(Plate::combine(None, [Some(&red), Some(&light), None], 1.0));
        assert!((bare - Vec3::new(0.5, 0.2, 0.35)).abs().max_element() < 1e-6);
        assert_eq!(Plate::combine(None, [None; 3], 1.0), None);
    }

    /// A glow that is a plane goes whole, whatever its slope, half of it at half the strength, and a
    /// galaxy in the middle, which no edge tile sees, stays.
    #[test]
    fn a_plane_of_glow_is_taken_off() {
        let glow = |col: usize, row: usize| 0.1 + 1e-4 * col as f32 - 5e-5 * row as f32;
        let galaxy = |col: usize, row: usize| {
            let from = Vec2::new(col as f32 - 300.0, row as f32 - 200.0).length();
            (1.0 - from / 100.0).max(0.0)
        };
        let plate = made(|col, row| glow(col, row) + galaxy(col, row));
        assert!(farthest(&plate.flatten(1.0), &made(galaxy)) < 1e-4);
        // One that reaches over two corners leaves the glow under it as it is.
        let wide = |col: usize, row: usize| {
            let over = |x: usize, y: usize| if x < 100 && y < 100 { 0.2 } else { 0.0 };
            over(col, row) + over(COLS - 1 - col, ROWS - 1 - row)
        };
        let plate_of_wide = made(|col, row| glow(col, row) + wide(col, row));
        assert!(farthest(&plate_of_wide.flatten(1.0), &made(wide)) < 1e-2);
        let half = made(|col, row| 0.5 * glow(col, row) + galaxy(col, row));
        assert!(farthest(&plate.flatten(0.5), &half) < 1e-4);
        assert_eq!(plate.flatten(0.0), plate);
    }

    /// Even light stays as it is; grain falls to a tenth and less, more at more strength, and at none
    /// it stays; a bright star keeps nine tenths of its light.
    #[test]
    fn denoise_takes_grain_and_leaves_a_star() {
        assert!(farthest(&even(0.25).denoise(1.0), &even(0.25)) < 1e-6);
        let grain =
            |col: usize, row: usize| 0.02 * (noise::hash(Vec2::new(col as f32, row as f32)) - 0.5);
        let star = |col, row| if (col, row) == (300, 200) { 1.0 } else { 0.0 };
        let plate = made(|col, row| 0.25 + grain(col, row) + star(col, row));
        assert!(farthest(&plate.denoise(0.0), &plate) < 1e-6);
        let sky = |plate: &Plate| {
            spread(
                &Plate {
                    texels: plate.texels[..100 * COLS].to_vec(),
                },
                0.25,
            )
        };
        let (before, some, more) = (
            sky(&plate),
            sky(&plate.denoise(0.25)),
            sky(&plate.denoise(0.5)),
        );
        assert!(some < 0.3 * before, "{some} of {before}");
        assert!(more < 0.1 * before, "{more} of {before}");
        assert!(more < some);
        let peak = plate.denoise(0.5).texels[200 * COLS + 300];
        assert!(peak > 0.25 + 0.9, "{peak}");
    }

    /// The mean of what of the window lies in the picture: a texel of 1 in the corner is one of 6 by 6
    /// there and of 11 by 11 five texels in, and out of the window of the sixth.
    #[test]
    fn a_window_mean_counts_what_lies_in_the_picture() {
        let last = TEXELS - 1;
        for corner in [0, last] {
            let mut light = vec![0.0; TEXELS];
            light[corner] = 1.0;
            let means = window_means(&light);
            let inward = |steps: usize| corner.abs_diff(steps * (COLS + 1));
            for (steps, want) in [(0, 1.0 / 36.0), (5, 1.0 / 121.0), (6, 0.0)] {
                assert!((means[inward(steps)] - want).abs() < 1e-7, "{steps}");
            }
        }
        let even = window_means(&vec![0.3; TEXELS]);
        assert!(even.iter().all(|mean| (mean - 0.3).abs() < 1e-6));
    }

    /// A white star in grain keeps its white: no channel leaves its neighbors around it, where one
    /// smoothed by itself would.
    #[test]
    fn denoise_leaves_no_ring_of_one_color() {
        let star = |col: usize, row: usize| {
            let from = Vec2::new(col as f32 - 300.0, row as f32 - 200.0);
            (-from.length_squared() / 4.0).exp()
        };
        let channel = |seed: f32| {
            made(move |col, row| {
                let grain = noise::hash(Vec2::new(col as f32 + seed, row as f32)) - 0.5;
                0.05 + 0.02 * grain + star(col, row)
            })
        };
        let [r, g, b] = [0.0, 5000.0, 9000.0].map(channel);
        let plate = Plate::combine(None, [Some(&r), Some(&g), Some(&b)], 1.0).unwrap();
        let apart = |plate: &Plate| {
            let mut farthest = 0.0_f32;
            for row in 185..215 {
                for col in 285..315 {
                    let color = plate.color(row * COLS + col);
                    farthest = farthest.max(color.max_element() - color.min_element());
                }
            }
            farthest
        };
        let (before, after) = (apart(&plate), apart(&plate.denoise(0.4)));
        assert!(before > 0.015, "{before}");
        assert!(after < 0.5 * before, "{after} of {before}");
    }

    /// A step in the light grows on both sides of its edge, and even light does not change.
    #[test]
    fn sharpen_steepens_an_edge() {
        let edge = made(|col, _| if col < 300 { 0.25 } else { 0.75 });
        let sharp = edge.sharpen(0.5);
        let row = &sharp.texels[200 * COLS..][..COLS];
        assert!(row[299] < 0.2);
        assert!(row[300] > 0.8);
        assert!((row[280] - 0.25).abs() < 1e-6);
        assert!((row[320] - 0.75).abs() < 1e-6);
        assert_eq!(edge.sharpen(0.0), edge);
    }

    /// Black and white hold; at 0.5, `β = 10^1.5 − 1 = 30.6228`, 0.05 comes to
    /// `asinh(1.53114) / asinh(30.6228) = 1.211913 / 4.115158 = 0.294500`; none changes nothing; and
    /// a color keeps its ratios.
    #[test]
    fn stretch_lifts_the_dark_and_holds_white() {
        for (light, strength, want) in [
            (0.0, 0.5, 0.0),
            (1.0, 0.5, 1.0),
            (0.05, 0.5, 0.294_5),
            (0.05, 0.0, 0.05),
        ] {
            let shown = even(light).stretch(strength).texels[0];
            assert!(
                (shown - want).abs() < 1e-5,
                "{light} at {strength}: {shown}"
            );
        }
        let color = Plate::combine(
            None,
            [Some(&even(0.1)), Some(&even(0.05)), Some(&even(0.02))],
            1.0,
        );
        let shown = color.unwrap().stretch(0.7).color(0);
        assert!((shown.x / shown.y - 2.0).abs() < 1e-4);
        assert!((shown.y / shown.z - 2.5).abs() < 1e-4);
    }

    /// Four texels make one: 1, 0, 0, 1 is half the light, 188 in sRGB; what is past white is white.
    #[test]
    fn an_image_holds_the_mean_light() {
        let checks = made(|col, row| if (col + row) % 2 == 0 { 1.0 } else { 0.0 });
        let small = checks.image(2);
        assert_eq!(small.size(), SIZE / 2);
        assert_eq!(small.texel(UVec2::new(9, 9)), SrgbaU8::hex(0xbc_bc_bc));
        let white = even(3.0).image(1);
        assert_eq!(white.size(), SIZE);
        assert_eq!(white.texel(UVec2::ZERO), SrgbaU8::hex(0xff_ff_ff));
    }
}
