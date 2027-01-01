//! The kinds a number of a theme may be, one check each: [`file`](crate::primitives::file) reads a
//! file's numbers by them, and `#[derive(ThemeSlots)]` holds a style built in code to the check its
//! field's reader is named after, so one rule holds both. A paint built in code is held to what it
//! packs instead, as wherever a widget takes one: a corner radius of 9999 is a usual pill there.

use std::error;
use std::fmt;

use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::math::domain;
use glam::Vec2;

/// The kind a number of a theme breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrokenNumber {
    /// A length of at most 8192, or a side of a size or a padding: two lengths without that bound
    /// add up past what a box packs.
    Length,
    /// Such a length, or infinite for no bound.
    Extent,
    /// A [positive](crate::widget::domain::is_positive) number.
    Positive,
    /// A [fraction](crate::widget::domain::is_fraction).
    Fraction,
    /// An offset within ±8192, or a side of a margin.
    Offset,
    /// An [angle](crate::widget::domain::is_angle).
    Angle,
    /// A [font length](crate::widget::domain::is_font_length).
    FontSize,
    /// A line height as a multiple of its font size.
    LineHeightFactor,
}

impl fmt::Display for BrokenNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => domain::BOUNDED_LENGTH_RULE,
            Self::Extent => domain::BOUNDED_EXTENT_RULE,
            Self::Positive => domain::POSITIVE_RULE,
            Self::Fraction => domain::FRACTION_RULE,
            Self::Offset => domain::BOUNDED_OFFSET_RULE,
            Self::Angle => domain::ANGLE_RULE,
            Self::FontSize => domain::FONT_LENGTH_RULE,
            Self::LineHeightFactor => domain::LINE_HEIGHT_FACTOR_RULE,
        })
    }
}

impl error::Error for BrokenNumber {}

type Check = Result<(), BrokenNumber>;

#[inline]
const fn holds(valid: bool, broken: BrokenNumber) -> Check {
    if valid { Ok(()) } else { Err(broken) }
}

/// A length of at most 8192.
#[inline]
pub const fn length(value: f32) -> Check {
    holds(domain::is_bounded_length(value), BrokenNumber::Length)
}

/// A [`length`], or infinite for no bound.
#[inline]
pub const fn extent(value: f32) -> Check {
    holds(domain::is_bounded_extent(value), BrokenNumber::Extent)
}

/// The bounds of a box, each axis an [`extent`].
#[inline]
pub fn extent2(value: Size) -> Check {
    extent(value.w)?;
    extent(value.h)
}

/// A number above 0.
#[inline]
pub const fn positive(value: f32) -> Check {
    holds(domain::is_positive(value), BrokenNumber::Positive)
}

/// A value in `0..=1`.
#[inline]
pub const fn fraction(value: f32) -> Check {
    holds(domain::is_fraction(value), BrokenNumber::Fraction)
}

/// An offset within ±8192.
#[inline]
pub const fn offset(value: f32) -> Check {
    holds(domain::is_bounded_offset(value), BrokenNumber::Offset)
}

/// A 2-D offset, each axis an [`offset`].
#[inline]
pub fn offset2(value: Vec2) -> Check {
    offset(value.x)?;
    offset(value.y)
}

/// Three points, each an [`offset2`].
#[inline]
pub fn offset_points3(value: [Vec2; 3]) -> Check {
    value.into_iter().try_for_each(offset2)
}

/// An angle: any finite value.
#[inline]
pub const fn angle(value: f32) -> Check {
    holds(domain::is_angle(value), BrokenNumber::Angle)
}

/// A font size the shaper takes, of at most 8192.
#[inline]
pub fn font_size(value: f32) -> Check {
    holds(domain::is_font_length(value), BrokenNumber::FontSize)?;
    length(value)
}

/// A line height as a multiple of its font size, where 0 shows no text.
#[inline]
pub(crate) const fn line_height_factor(value: f32) -> Check {
    holds(
        domain::is_line_height_factor(value),
        BrokenNumber::LineHeightFactor,
    )
}

/// A 2-D extent, each axis a [`length`].
#[inline]
pub fn size(value: Size) -> Check {
    length(value.w)?;
    length(value.h)
}

/// A padding, each edge a [`length`].
#[inline]
pub fn padding(value: Spacing) -> Check {
    value.to_array().into_iter().try_for_each(length)
}

/// A margin, each edge an [`offset`].
#[inline]
pub fn margin(value: Spacing) -> Check {
    value.to_array().into_iter().try_for_each(offset)
}

/// Corner radii, each a [`length`].
#[inline]
pub fn corners(value: Corners) -> Check {
    value.to_array().into_iter().try_for_each(length)
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use crate::primitives::geometry::size::Size;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::value_check::{self, BrokenNumber, Check};

    const NAN: f32 = f32::NAN;
    const INFINITY: f32 = f32::INFINITY;

    /// Each kind over the values that tell it from the others, in the order of `VALUES`.
    #[test]
    fn a_number_is_held_to_its_kind() {
        type Kind = fn(f32) -> Check;
        const VALUES: [f32; 11] = [
            NAN, -INFINITY, -8193.0, -1.0, 0.0, 1e-5, 1.0, 8192.0, 8193.0, 1e30, INFINITY,
        ];
        // What each kind takes, as a range that holds both ends.
        let kinds: [(Kind, [f32; 2], BrokenNumber); 7] = [
            (value_check::length, [0.0, 8192.0], BrokenNumber::Length),
            (value_check::extent, [0.0, 8192.0], BrokenNumber::Extent),
            (value_check::positive, [1e-5, 1e30], BrokenNumber::Positive),
            (value_check::fraction, [0.0, 1.0], BrokenNumber::Fraction),
            (value_check::offset, [-8192.0, 8192.0], BrokenNumber::Offset),
            (value_check::angle, [-8193.0, 1e30], BrokenNumber::Angle),
            (
                value_check::line_height_factor,
                [0.0, 1e30],
                BrokenNumber::LineHeightFactor,
            ),
        ];
        for (check, [least, most], broken) in kinds {
            for value in VALUES {
                let unbounded = broken == BrokenNumber::Extent && value == INFINITY;
                let holds = (least..=most).contains(&value) || unbounded;
                let want = if holds { Ok(()) } else { Err(broken) };
                assert_eq!(check(value), want, "{broken:?}: {value}");
            }
        }
        for (value, want) in [
            (1e-5, Err(BrokenNumber::FontSize)),
            (1.0, Ok(())),
            (8192.0, Ok(())),
            (8193.0, Err(BrokenNumber::Length)),
            (INFINITY, Err(BrokenNumber::FontSize)),
        ] {
            assert_eq!(value_check::font_size(value), want, "a font size: {value}");
        }
        // 8192 · 1e34 = 8.2e37 is finite; 8192 · 1e35 = 8.2e38 is past the largest f32, 3.4e38.
        assert_eq!(value_check::line_height_factor(1e34), Ok(()));
        let infinite = Err(BrokenNumber::LineHeightFactor);
        assert_eq!(value_check::line_height_factor(1e35), infinite);
    }

    /// A value of several numbers breaks by any one of them. A spacing's and a corner's constructors
    /// take no NaN, which only their bits can hold.
    #[test]
    fn each_side_of_a_value_is_checked() {
        const F16_NAN: u16 = 0x7e00;
        let length = Err(BrokenNumber::Length);
        let offset = Err(BrokenNumber::Offset);
        for side in 0..4 {
            let mut sides = [1.0; 4];
            sides[side] = -1.0;
            let [left, top, right, bottom] = sides;
            let negative = Spacing::new(left, top, right, bottom);
            assert_eq!(value_check::padding(negative), length);
            assert_eq!(value_check::margin(negative), Ok(()));
            let mut bits = [0; 4];
            bits[side] = F16_NAN;
            assert_eq!(value_check::padding(bytemuck::cast(bits)), length);
            assert_eq!(value_check::margin(bytemuck::cast(bits)), offset);
            assert_eq!(value_check::corners(bytemuck::cast(bits)), length);
        }
        assert_eq!(value_check::padding(Spacing::ZERO), Ok(()));
        for (x, y) in [(NAN, 0.0), (0.0, NAN)] {
            let size = Size { w: x, h: y };
            let point = Vec2::new(x, y);
            assert_eq!(value_check::size(size), length);
            assert_eq!(value_check::extent2(size), Err(BrokenNumber::Extent));
            assert_eq!(value_check::offset2(point), offset);
            for at in 0..3 {
                let mut points = [Vec2::ZERO; 3];
                points[at] = point;
                assert_eq!(value_check::offset_points3(points), offset);
            }
        }
        let unbounded = Size {
            w: 280.0,
            h: INFINITY,
        };
        assert_eq!(value_check::extent2(unbounded), Ok(()));
        assert_eq!(value_check::size(unbounded), length);
    }
}
