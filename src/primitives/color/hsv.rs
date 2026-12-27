//! HSV — the classic axes, kept so a number copied out of another tool still
//! means what it says.

use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::{ColorModel, HUE_BLOCK};
use crate::primitives::color::srgb_transfer;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::math::domain;

/// Channel spread below which a color has no hue of its own.
const GRAY_SPREAD: f32 = 1e-6;

/// The opaque color at `h`, `s` and `v`, axes read sRGB-encoded; the hue wraps and the others
/// clamp.
pub(crate) fn color(h: f32, s: f32, v: f32) -> RgbaF32 {
    let [r, g, b] = HsvCol::new(h, s).encoded(v);
    RgbaF32::srgb(r, g, b)
}

/// The axes naming `color`, ignoring its alpha.
///
/// `fallback_hue` answers gray, which has no hue to recover.
pub(crate) fn from_color(color: RgbaF32, fallback_hue: f32) -> ColorCoords {
    let r = srgb_transfer::encode(color.r);
    let g = srgb_transfer::encode(color.g);
    let b = srgb_transfer::encode(color.b);
    let high = r.max(g).max(b);
    let low = r.min(g).min(b);
    let spread = high - low;
    if spread <= GRAY_SPREAD {
        return ColorCoords::new(ColorModel::Hsv, fallback_hue, 0.0, high);
    }
    let sixth = if high == r {
        ((g - b) / spread).rem_euclid(6.0)
    } else if high == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    ColorCoords::new(
        ColorModel::Hsv,
        (sixth / 6.0).rem_euclid(1.0),
        spread / high,
        high,
    )
}

/// One hue and saturation of [`ColorModel::Hsv`], ready to answer a run of values: each channel
/// is the value times a factor fixed here.
#[derive(Clone, Copy, Debug)]
struct HsvCol {
    sector: u32,
    /// `1 - s`, `1 - f s` and `1 - (1 - f) s`, for the hue's place `f` within its sector.
    down: f32,
    falling: f32,
    rising: f32,
}

impl HsvCol {
    /// The hue wraps and the saturation clamps, as [`color`] reads them.
    #[expect(
        clippy::cast_sign_loss,
        reason = "a turn puts the hue in [0, 6), so its sector is non-negative"
    )]
    pub(crate) fn new(h: f32, s: f32) -> Self {
        let hue = domain::turn(h) * 6.0;
        let saturation = domain::fraction(s);
        let sector = hue.floor();
        let f = hue - sector;
        Self {
            sector: sector as u32 % 6,
            down: 1.0 - saturation,
            falling: 1.0 - f * saturation,
            rising: 1.0 - (1.0 - f) * saturation,
        }
    }

    #[inline]
    fn encoded(self, v: f32) -> [f32; 3] {
        self.encoded_at(domain::fraction(v))
    }

    #[inline(always)]
    fn encoded_at(self, value: f32) -> [f32; 3] {
        let down = value * self.down;
        let falling = value * self.falling;
        let rising = value * self.rising;
        match self.sector {
            0 => [value, rising, down],
            1 => [falling, value, down],
            2 => [down, value, rising],
            3 => [down, falling, value],
            4 => [rising, down, value],
            _ => [value, down, falling],
        }
    }

    /// The texel of `encoded` channels, without the decode and encode between.
    #[inline(always)]
    fn texel([r, g, b]: [f32; 3]) -> SrgbaU8 {
        SrgbaU8 {
            r: srgb_transfer::byte_of_encoded(r),
            g: srgb_transfer::byte_of_encoded(g),
            b: srgb_transfer::byte_of_encoded(b),
            a: u8::MAX,
        }
    }
}

/// [`HUE_BLOCK`] columns of one hue side by side, a lane each, so a row of them is one loop. The
/// hue fixes the sector; only the factors vary along the row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HsvBlock {
    sector: u32,
    down: [f32; HUE_BLOCK],
    falling: [f32; HUE_BLOCK],
    rising: [f32; HUE_BLOCK],
}

impl HsvBlock {
    /// Hue `h` at each saturation of `saturations`, at most [`HUE_BLOCK`], as [`HsvCol::new`] reads
    /// them; the lanes past them hold saturation 0.
    pub(crate) fn new(h: f32, saturations: impl IntoIterator<Item = f32>) -> Self {
        let gray = HsvCol::new(h, 0.0);
        let mut block = Self {
            sector: gray.sector,
            down: [gray.down; HUE_BLOCK],
            falling: [gray.falling; HUE_BLOCK],
            rising: [gray.rising; HUE_BLOCK],
        };
        for (lane, s) in saturations.into_iter().enumerate() {
            let col = HsvCol::new(h, s);
            block.down[lane] = col.down;
            block.falling[lane] = col.falling;
            block.rising[lane] = col.rising;
        }
        block
    }

    /// Each lane's `color(h, s, v).to_srgba8()`, into `out`, a texel a lane from
    /// the first.
    pub(crate) fn row(&self, v: f32, out: &mut [SrgbaU8]) {
        let value = domain::fraction(v);
        let lanes = self.down.iter().zip(&self.falling).zip(&self.rising);
        for (texel, ((&down, &falling), &rising)) in out.iter_mut().zip(lanes) {
            let col = HsvCol {
                sector: self.sector,
                down,
                falling,
                rising,
            };
            *texel = HsvCol::texel(col.encoded_at(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::color::hsv;
    use crate::primitives::color::srgba_u8::SrgbaU8;

    /// Axes are sRGB-encoded: half value on a pure hue is `#800000` (128), not 188.
    #[test]
    fn value_is_an_encoded_component() {
        assert_eq!(
            hsv::color(0.0, 1.0, 0.5).to_srgba8(),
            SrgbaU8::hex(0x800000)
        );
        assert_eq!(
            hsv::color(0.0, 0.0, 0.5).to_srgba8(),
            SrgbaU8::hex(0x808080)
        );
    }

    #[test]
    fn the_six_corners_are_the_cube_corners() {
        let want = [
            SrgbaU8::hex(0xff0000),
            SrgbaU8::hex(0xffff00),
            SrgbaU8::hex(0x00ff00),
            SrgbaU8::hex(0x00ffff),
            SrgbaU8::hex(0x0000ff),
            SrgbaU8::hex(0xff00ff),
        ];
        for (step, expected) in want.iter().enumerate() {
            let h = step as f32 / 6.0;
            assert_eq!(hsv::color(h, 1.0, 1.0).to_srgba8(), *expected, "hue {h}");
        }
    }
}
