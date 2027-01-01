//! Field validators for file-borne scalars: the [`domain`] kinds applied to serde. A theme file is
//! untrusted and its scalars reach asserting sinks (`Sizing::fixed`,
//! `set_gap`), so each numeric field names one of these in
//! `#[serde(deserialize_with)]` and a bad value is a deserialization error. A length or an offset
//! is also held to `domain::MAX_BOUNDED_LENGTH`, which the packed stores and their sums need; a gap
//! is a length here.

pub mod seconds;

use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::math::domain;
use crate::primitives::value_check::{self, BrokenNumber};
use ::serde::{Deserialize, Deserializer, de};
use glam::Vec2;
use std::fmt::Display;

/// `value` where `check` takes it, or what it breaks as a deserialization error.
fn held<T: Display + Copy, B: Display, E: de::Error>(
    value: T,
    check: fn(T) -> Result<(), B>,
) -> Result<T, E> {
    check(value)
        .map(|()| value)
        .map_err(|broken| E::custom(format_args!("{broken}, got {value}")))
}

/// Each of `values` by `check`, so the error names the one that breaks it.
fn each_held<E: de::Error>(
    values: impl IntoIterator<Item = f32>,
    check: fn(f32) -> Result<(), BrokenNumber>,
) -> Result<(), E> {
    for value in values {
        held::<f32, BrokenNumber, E>(value, check)?;
    }
    Ok(())
}

/// The reader every check of one scalar is.
fn read<'de, D: Deserializer<'de>, T: Deserialize<'de> + Display + Copy>(
    deserializer: D,
    check: fn(T) -> Result<(), BrokenNumber>,
) -> Result<T, D::Error> {
    held(T::deserialize(deserializer)?, check)
}

/// [`read`] for a field a file may leave out.
fn read_optional<'de, D: Deserializer<'de>, B: Display>(
    deserializer: D,
    check: fn(f32) -> Result<(), B>,
) -> Result<Option<f32>, D::Error> {
    Option::<f32>::deserialize(deserializer)?
        .map(|value| held(value, check))
        .transpose()
}

/// A length: finite, not negative, and at most 8192.
pub fn length<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::length)
}

/// An extent: a [`length`], or infinite for no bound.
pub fn extent<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::extent)
}

/// The bounds of a box, each axis an [`extent`]: one left out reads as unbounded.
pub fn extent2<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Size, D::Error> {
    let size = Size::deserialize(deserializer)?;
    each_held([size.w, size.h], value_check::extent)?;
    Ok(size)
}

/// A font size: finite, above [`EPS`](crate::widget::domain::EPS) and at most 8192, so the shaper
/// takes it.
pub fn font_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::font_size)
}

/// An optional [`font_size`].
pub(crate) fn optional_font_size<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<f32>, D::Error> {
    read_optional(deserializer, value_check::font_size)
}

/// A rate or a divisor: finite and above 0.
pub fn positive<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::positive)
}

/// An optional [factor](domain::factor) that packs into an f16 [lane](domain::lane), as a
/// material's luminance bounds.
pub(crate) fn optional_lane_factor<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<f32>, D::Error> {
    read_optional(deserializer, |value| {
        if !domain::is_factor(value) {
            Err(domain::FACTOR_RULE)
        } else if !domain::is_lane(value) {
            Err(domain::LANE_RULE)
        } else {
            Ok(())
        }
    })
}

/// A value in `0..=1`. One outside is refused, not clamped.
pub fn fraction<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::fraction)
}

/// A signed offset: finite and within ±8192.
pub fn offset<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::offset)
}

/// An angle: any finite value.
pub fn angle<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    read(deserializer, value_check::angle)
}

/// A 2-D extent, each axis a [`length`], so a file names both: an axis left out reads as
/// unbounded.
pub fn size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Size, D::Error> {
    let size = Size::deserialize(deserializer)?;
    each_held([size.w, size.h], value_check::length)?;
    Ok(size)
}

/// A window's inner size: both axes [positive](domain::is_positive), so a file names both. Not held
/// to `domain::MAX_BOUNDED_LENGTH`, as a window spans several displays and no packed store holds it.
pub(crate) fn window_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Size, D::Error> {
    let size = Size::deserialize(deserializer)?;
    each_held([size.w, size.h], value_check::positive)?;
    Ok(size)
}

/// An ellipse's two radii, each a [`length`].
pub(crate) fn length2<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec2, D::Error> {
    let radii = Vec2::deserialize(deserializer)?;
    each_held(radii.to_array(), value_check::length)?;
    Ok(radii)
}

/// A 2-D offset, each axis an [`offset`].
pub fn offset2<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec2, D::Error> {
    read(deserializer, value_check::offset2)
}

/// A padding, each edge a [`length`].
pub fn padding<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Spacing, D::Error> {
    let padding = Spacing::deserialize(deserializer)?;
    each_held(padding.to_array(), value_check::length)?;
    Ok(padding)
}

/// A margin, each edge an [`offset`].
pub fn margin<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Spacing, D::Error> {
    let margin = Spacing::deserialize(deserializer)?;
    each_held(margin.to_array(), value_check::offset)?;
    Ok(margin)
}

/// Corner radii, each a [`length`].
pub fn corners<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Corners, D::Error> {
    let corners = Corners::deserialize(deserializer)?;
    each_held(corners.to_array(), value_check::length)?;
    Ok(corners)
}

/// Three points, as of a check mark, each an [`offset2`]. Three because serde implements arrays per
/// length.
pub fn offset_points3<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[Vec2; 3], D::Error> {
    let points = <[Vec2; 3]>::deserialize(deserializer)?;
    for point in points {
        held::<Vec2, BrokenNumber, D::Error>(point, value_check::offset2)?;
    }
    Ok(points)
}

#[cfg(test)]
mod tests;
