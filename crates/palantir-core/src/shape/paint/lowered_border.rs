//! [`LoweredBorder`]: a box's or a triangle's border, lowered.

use std::hash::Hasher;

use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::math::domain::is_invisible;
use crate::primitives::paint::border::Border;

/// A lowered border: a straight-alpha color and a logical-px width, inside the shape's edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoweredBorder {
    pub width: f32,
    pub color: RgbaF16,
}

impl LoweredBorder {
    /// `border` lowered: its color quantized to f16, and normalized on the way in, as a record's
    /// raw bytes are a hash key, and `-0.0`, a sub-`EPS` hair or invisible ink would each hash
    /// apart while painting nothing. A named method, not `From`, as it loses both.
    #[inline]
    pub fn lower(border: Border) -> Self {
        Self {
            width: border.width,
            color: RgbaF16::of(border.color),
        }
        .normalized()
    }

    #[inline]
    #[must_use]
    pub fn faded(self, by: f32) -> Self {
        Self {
            color: self.color.faded(by),
            ..self
        }
    }

    /// The border a no-op normalizes to, read as "no border here" in a payload.
    pub const NONE: Self = Self {
        width: 0.0,
        color: RgbaF16::TRANSPARENT,
    };

    #[inline]
    pub(crate) fn hash_into<H: Hasher>(self, h: &mut H) {
        h.write_u64(self.color.as_u64());
        h.write_u32(self.width.to_bits());
    }

    #[inline]
    pub const fn is_noop(self) -> bool {
        is_invisible(self.width) || self.color.is_noop()
    }

    /// Collapses a no-op border to [`Self::NONE`], so `ClosedFill::is_noop` can test the border by
    /// color alone. A NaN width normalizes away like any non-painting width; the shape setters and
    /// `Recorder::add_shape` catch it loudly.
    #[inline]
    #[must_use]
    pub const fn normalized(self) -> Self {
        if self.is_noop() { Self::NONE } else { self }
    }

    #[inline]
    pub(crate) const fn has_nan(&self) -> bool {
        self.width.is_nan() || self.color.has_nan()
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::color::RgbaF32;
    use crate::primitives::color::rgba_f16::RgbaF16;
    use crate::primitives::paint::border::Border;
    use crate::shape::paint::lowered_border::LoweredBorder;

    /// Every border that paints nothing (`-0.0` width, a hair below `EPS`, transparent ink) lowers
    /// to one value.
    #[test]
    fn every_invisible_border_lowers_to_one_value() {
        let cases = [
            Border::new(RgbaF32::WHITE, -0.0),
            Border::new(RgbaF32::WHITE, 0.0),
            Border::new(RgbaF32::WHITE, 1e-9),
            Border::new(RgbaF32::TRANSPARENT, 4.0),
        ];
        for border in cases {
            assert_eq!(
                LoweredBorder::lower(border),
                LoweredBorder::NONE,
                "{border:?} paints nothing",
            );
        }
        let visible = Border::new(RgbaF32::WHITE, 2.0);
        assert_eq!(
            LoweredBorder::lower(visible),
            LoweredBorder {
                width: 2.0,
                color: RgbaF16::of(RgbaF32::WHITE),
            },
        );
    }
}
