//! A gradient's color stops: the quantized stop, the inline run, and its builder.

use crate::common::hash::word::Word;
use crate::primitives::math::domain;
use crate::primitives::math::num;
use crate::primitives::paint::color::srgba_u8::SrgbaU8;
use crate::primitives::paint::color::{self, RgbaF32};
use serde::de::Error as _;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::hash;
use std::ops;
use std::slice;
use tinyvec::ArrayVec;

pub(crate) const MAX_STOPS: usize = 8;

/// One color stop: a 0..1 offset quantized to 8 bits and an 8-bit **sRGB-encoded** color, so a
/// hex-authored stop keeps its exact bytes. 5 B per stop; storage-only, never animated. serde
/// carries the decoded forms (`offset: 0.5`, `color: "#22ccdd"`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Stop {
    offset_u8: u8,
    color: SrgbaU8,
}

impl Stop {
    /// `offset` is a *fraction*, coerced (clamped to 0..=1, non-finite read as 0). `color` is a
    /// *color*, coerced into 8-bit sRGB as the stop stores it: a channel above 1 or below 0, which
    /// a color admits, clamps there, as an 8-bit target stores a solid brush of it. A file's stop
    /// reads the same.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](crate::widget::domain::is_color).
    #[inline]
    #[track_caller]
    pub fn new(offset: f32, color: impl Into<RgbaF32>) -> Self {
        let color = color.into();
        color.validate();
        Self {
            offset_u8: num::unit_to_u8(domain::fraction(offset)),
            color: color.to_srgba8(),
        }
    }

    /// The position decoded to a 0..1 f32.
    #[inline]
    pub const fn offset(self) -> f32 {
        self.offset_u8 as f32 / 255.0
    }

    /// The color decoded to linear f32.
    #[inline]
    pub const fn color(self) -> RgbaF32 {
        RgbaF32::from_srgba8(self.color)
    }
}

impl Serialize for Stop {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Stop", 2)?;
        state.serialize_field("offset", &self.offset())?;
        state.serialize_field("color", &self.color())?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for Stop {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawStop {
            offset: f32,
            color: RgbaF32,
        }

        let raw = RawStop::deserialize(deserializer)?;
        if !domain::is_fraction(raw.offset) {
            return Err(D::Error::custom(format_args!(
                "{}, got {}",
                domain::FRACTION_RULE,
                raw.offset
            )));
        }
        if !color::is_color(raw.color) {
            return Err(D::Error::custom(color::CHANNEL_RULE));
        }
        Ok(Self::new(raw.offset, raw.color))
    }
}

/// Inline gradient-stop sequence of two to eight stops, **held in ascending offset order**.
///
/// The order is an invariant because this value is the gradient's cache identity: `Eq`/`Hash` run
/// over the raw array, so unsorted duplicates would hash apart yet bake one LUT row. Hence no
/// `DerefMut`.
///
/// A `u8` count beside a fixed array (not `ArrayVec`'s `u16`) keeps `Gradient` at 64 B. Slots past
/// `len` hold `Stop::default()` so `Eq` agrees with the live-stops-only `Hash`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GradientStops {
    len: u8,
    stops: [Stop; MAX_STOPS],
}

impl GradientStops {
    /// Collect stops into inline storage, sorted on the way in, equal offsets keeping written
    /// order.
    ///
    /// # Panics
    ///
    /// Panics unless there are two through eight stops.
    #[track_caller]
    pub fn new(stops: impl IntoIterator<Item = Stop>) -> Self {
        Self::sorted(collect_capped(stops))
    }

    pub(crate) const fn as_slice(&self) -> &[Stop] {
        self.stops.split_at(self.len as usize).0
    }

    pub(crate) fn is_ascending(&self) -> bool {
        self.windows(2).all(|w| w[0].offset_u8 <= w[1].offset_u8)
    }

    /// The one place a `GradientStops` is built, so the ascending invariant is established here
    /// for both [`Self::new`] and `Deserialize`. Stable insertion sort: input is nearly ordered
    /// and the strict `>` keeps equal offsets in written order.
    fn sorted(mut values: ArrayVec<[Stop; MAX_STOPS]>) -> Self {
        for idx in 1..values.len() {
            let mut cur = idx;
            while cur > 0 && values[cur - 1].offset_u8 > values[cur].offset_u8 {
                values.swap(cur - 1, cur);
                cur -= 1;
            }
        }
        let mut stops = [Stop::default(); MAX_STOPS];
        stops[..values.len()].copy_from_slice(&values);
        Self {
            len: u8::try_from(values.len()).expect("MAX_STOPS fits a u8"),
            stops,
        }
    }
}

/// `items` held inline, as a gradient holds its stops: the one place the two-to-[`MAX_STOPS`]
/// rule lives, so a ninth item panics at its caller's line.
///
/// # Panics
///
/// Unless there are two through [`MAX_STOPS`] items.
#[track_caller]
pub(crate) fn collect_capped<T: Default>(
    items: impl IntoIterator<Item = T>,
) -> ArrayVec<[T; MAX_STOPS]> {
    let mut held = ArrayVec::new();
    for item in items {
        assert!(
            held.len() < MAX_STOPS,
            "gradient stop count exceeds MAX_STOPS = {MAX_STOPS}",
        );
        held.push(item);
    }
    assert!(
        held.len() >= 2,
        "gradient requires at least 2 stops, got {}",
        held.len(),
    );
    held
}

impl ops::Deref for GradientStops {
    type Target = [Stop];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl<'a> IntoIterator for &'a GradientStops {
    type Item = &'a Stop;
    type IntoIter = slice::Iter<'a, Stop>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl hash::Hash for GradientStops {
    /// **Color goes in the low half.** `SrgbaU8::to_u32` puts red on top and `FxHasher` spreads
    /// entropy upward only, so red in the high half never reaches the bucket-selecting low bits
    /// (200 gradients once collapsed to one bucket). Pinned by
    /// `tests::hash_spreads_across_buckets_for_structured_palettes`.
    #[inline]
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        state.write_u8(self.len);
        for stop in self {
            state.write_u64(
                Word::new()
                    .u32(stop.color.to_u32())
                    .u8(stop.offset_u8)
                    .get(),
            );
        }
    }
}

impl Serialize for GradientStops {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for GradientStops {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = ArrayVec::<[Stop; MAX_STOPS]>::deserialize(deserializer)?;
        if values.len() < 2 {
            return Err(D::Error::custom(format_args!(
                "gradient requires at least 2 stops, got {}",
                values.len(),
            )));
        }
        Ok(Self::sorted(values))
    }
}

#[cfg(test)]
mod tests;
