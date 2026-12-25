//! The raw picture Develop works on: dusk over a lake, as light a sensor would count.

use palantir::glam::{UVec2, Vec2, Vec3};

pub(super) const SIZE: UVec2 = UVec2::new(600, 400);

/// Where the land meets the lake, 0 to 1 down the picture.
const SHORE: f32 = 0.74;
const SUN: Vec2 = Vec2::new(0.67, 0.56);

const ZENITH: Vec3 = Vec3::new(0.035, 0.075, 0.2);
const HORIZON: Vec3 = Vec3::new(0.95, 0.42, 0.2);
const GLOW: Vec3 = Vec3::new(5.0, 2.6, 1.1);

/// Four ridges, from the far one to the near: how far down each stands, how high it reaches, how
/// close its peaks are, and how much of the horizon's light lies before it.
const RIDGES: [Ridge; 4] = [
    Ridge::new(0.60, 0.10, 3.0, 0.42),
    Ridge::new(0.65, 0.11, 4.5, 0.2),
    Ridge::new(0.71, 0.10, 7.0, 0.07),
    Ridge::new(0.76, 0.07, 15.0, 0.0),
];
const ROCK: Vec3 = Vec3::new(0.012, 0.018, 0.03);

#[derive(Debug)]
struct Ridge {
    foot: f32,
    height: f32,
    peaks: f32,
    haze: f32,
}

impl Ridge {
    const fn new(foot: f32, height: f32, peaks: f32, haze: f32) -> Self {
        Self {
            foot,
            height,
            peaks,
            haze,
        }
    }

    /// How far down its edge stands at `x`.
    fn edge(&self, x: f32, seed: f32) -> f32 {
        let along = Vec2::new(x * self.peaks + 17.0 * seed, seed);
        self.foot - self.height * layered(along, 5)
    }
}

/// The picture's linear light, row by row from the top; 1 is what a print shows as white.
#[expect(
    clippy::cast_sign_loss,
    reason = "a column is clamped into the picture"
)]
pub(super) fn raw() -> Vec<Vec3> {
    let mut light = Vec::with_capacity((SIZE.x * SIZE.y) as usize);
    let edges: Vec<[f32; RIDGES.len()]> = (0..SIZE.x)
        .map(|col| {
            let x = share(col, SIZE.x);
            let mut seed = 0.0;
            RIDGES.each_ref().map(|ridge| {
                seed += 1.0;
                ridge.edge(x, seed)
            })
        })
        .collect();
    for row in 0..SIZE.y {
        let y = share(row, SIZE.y);
        for col in 0..SIZE.x {
            let x = share(col, SIZE.x);
            let color = if y < SHORE {
                land(Vec2::new(x, y), &edges[col as usize])
            } else {
                // The lake: the land upside down, darker, and shaken more the nearer it lies.
                let depth = y - SHORE;
                let wave = noise(Vec2::new(x * 14.0, depth * 260.0)) - 0.5;
                let shaken = (x + wave * depth * 0.12).clamp(0.0, 1.0);
                let col = (shaken * (SIZE.x - 1) as f32) as usize;
                let up = SHORE - depth * 1.9 + wave * depth * 0.16;
                0.55 * land(Vec2::new(shaken, up), &edges[col]) + Vec3::splat(0.004)
            };
            // What a sensor adds: grain, stronger where there is more light.
            let grain = hash(Vec2::new(col as f32, row as f32)) - 0.5;
            let grain = grain * (0.004 + 0.05 * color);
            light.push((color + grain).max(Vec3::ZERO));
        }
    }
    light
}

/// The land and the sky over it at `at`, the ridges' edges at its column given. A ridge covers a
/// texel by how much of it lies under the edge, so no edge is a stair.
fn land(at: Vec2, edges: &[f32; RIDGES.len()]) -> Vec3 {
    let mut left = 1.0;
    let mut light = Vec3::ZERO;
    for (ridge, &edge) in RIDGES.iter().zip(edges).rev() {
        let cover = ((at.y - edge) * SIZE.y as f32 + 0.5).clamp(0.0, 1.0);
        if cover == 0.0 {
            continue;
        }
        // Mist lies at a ridge's foot, so the next one stands before it.
        let mist = 0.6 * smoothstep(edge, ridge.foot + 0.06, at.y);
        let haze = ridge.haze * (1.0 + mist);
        light += left * cover * ROCK.lerp(0.5 * HORIZON, haze);
        left *= 1.0 - cover;
        if left == 0.0 {
            return light;
        }
    }
    light + left * sky(at)
}

fn sky(at: Vec2) -> Vec3 {
    let height = (at.y / SHORE).clamp(0.0, 1.0);
    let mut sky = ZENITH.lerp(HORIZON, height * height * height);
    let from_sun = (at - SUN) * Vec2::new(1.5, 1.7);
    sky += GLOW * (-9.0 * from_sun.length()).exp();
    // Streaks of cloud, lit from below where they are near the sun.
    let streak = layered(at * Vec2::new(3.0, 13.0) + Vec2::new(0.0, 40.0), 4);
    let cloud = smoothstep(0.5, 0.75, streak) * smoothstep(0.02, 0.3, height);
    let lit = Vec3::new(1.5, 0.55, 0.3) * (-2.4 * from_sun.length()).exp();
    sky.lerp(Vec3::new(0.1, 0.09, 0.15) + lit, 0.75 * cloud)
}

fn share(idx: u32, count: u32) -> f32 {
    (idx as f32 + 0.5) / count as f32
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise in `octaves`, each twice as fine and half as strong; 0 to 1.
fn layered(mut at: Vec2, octaves: u32) -> f32 {
    let (mut sum, mut weight) = (0.0, 0.5);
    for _ in 0..octaves {
        sum += weight * noise(at);
        weight *= 0.5;
        at = 2.03 * at + Vec2::splat(11.7);
    }
    sum
}

/// Random values on a grid, smoothed between its points.
fn noise(at: Vec2) -> f32 {
    let cell = at.floor();
    let t = at - cell;
    let t = t * t * (Vec2::splat(3.0) - 2.0 * t);
    let row = |y: f32| {
        let left = hash(cell + Vec2::new(0.0, y));
        left + t.x * (hash(cell + Vec2::new(1.0, y)) - left)
    };
    let top = row(0.0);
    top + t.y * (row(1.0) - top)
}

/// A value of 0 to 1 for a grid's point, the same each time.
fn hash(at: Vec2) -> f32 {
    let seed = (at.x as i32).cast_unsigned().wrapping_mul(0x9e37_79b1)
        ^ (at.y as i32).cast_unsigned().wrapping_mul(0x85eb_ca77);
    let mixed = (seed ^ (seed >> 15)).wrapping_mul(0x2c1b_3c6d);
    let mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) >> 8) as f32 / 16_777_216.0
}

#[cfg(test)]
mod tests {
    use palantir::glam::Vec3;

    use crate::samples::develop::scene::{self, SIZE};

    /// Every texel is light a sensor could count, and the sun is past what a print holds, so an
    /// exposure turned down brings something back.
    #[test]
    fn the_raw_picture_holds_more_than_a_print() {
        let raw = scene::raw();
        assert_eq!(raw.len(), (SIZE.x * SIZE.y) as usize);
        assert!(raw.iter().all(|c| c.is_finite() && c.min_element() >= 0.0));
        let brightest = raw.iter().fold(Vec3::ZERO, |a, &b| a.max(b));
        assert!(brightest.x > 2.0, "{brightest}");
    }
}
