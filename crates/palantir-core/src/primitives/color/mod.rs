//! Color in the forms one value takes on its way to the GPU: straight-alpha linear f32 for
//! authoring and blending, four f16 lanes for lowered records, and four sRGB-encoded bytes for
//! hex codes, gradient stops, mesh vertices and image texels.
//!
//! Naming: channels, then width. A bare `Rgba` is linear light (the crate's CPU convention);
//! `Srgba` is encoded. Every conversion lives here, so the two quantize policies cannot drift.

pub(crate) mod color_coords;
pub(crate) mod color_model;
pub(crate) mod error;
mod hsv;
mod okhsv;
pub(crate) mod oklab;
pub(crate) mod rgba_f16;
mod srgb_transfer;
pub(crate) mod srgba_u8;

use crate::primitives::color::error::ParseColorError;
use crate::primitives::color::oklab::Oklab;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::math::animatable::Animatable;
use crate::primitives::math::domain;
use crate::primitives::math::float_hash::FloatHash;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::math::num;
use ::serde::de::Error as _;
use ::serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::fmt;
use std::hash;
use std::str;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
/// An RGBA color in straight-alpha linear RGB, the space every blend, anti-aliasing step and
/// tween operates in. The sRGB encode happens on the GPU at swapchain write.
///
/// - [`Self::srgb`] / [`Self::srgba`] / [`Self::hex`] / [`Self::from_srgba8`] read their argument
///   as sRGB-encoded (the numbers CSS and Figma show) and linearize it.
/// - [`Self::new`] takes already-linear values.
///
/// Writing an sRGB value straight into the fields renders too bright. Components may exceed `1.0`
/// for HDR-shaped tween outputs. `Hash` is exact but for signed zeros;
/// `FloatHash::hash_visual` is the tolerant one.
///
/// [`Lerp::lerp`] and springs blend in Oklab, premultiplied, unclamped, as CSS Color 4
/// interpolates by default (§12): a dark-to-light change is even to the eye, and a fade to
/// [`Self::TRANSPARENT`] keeps its hue instead of passing through a darker one. A blend of two
/// in-gamut colors can leave the gamut a little, as red to white peaks 11 % over in red; the
/// lowering keeps it as it keeps an overshoot. While it moves, a color's cone roots stop at
/// white's, so an HDR color is capped at white until it lands (see `from_motion`). Alpha travels
/// with the color, so keep your own opacity with [`Self::with_alpha`].
#[must_use]
pub struct RgbaF32 {
    /// Red, linear, nominally 0..1.
    pub r: f32,
    /// Green, linear, nominally 0..1.
    pub g: f32,
    /// Blue, linear, nominally 0..1.
    pub b: f32,
    /// Alpha, 0..1, straight; the shader premultiplies.
    pub a: f32,
}

/// In motion space, a step of one 8-bit sRGB code in one channel is shortest at red 9 → 10 on
/// full green and blue, `7.01e-5`, over all 50,135,040 such steps; `2^-14 ≈ 6.10e-5` stays under
/// it.
const SETTLE_EPS: f32 = 1.0 / 16384.0;

/// Motion space is Oklab premultiplied by alpha, an `RgbaF32` holding `(L·α, a·α, b·α, α)`, so a
/// spring blends as a tween does; the arithmetic is per lane there, alpha one more lane.
impl Lerp for RgbaF32 {
    /// The ends are exact: `t` of 0 or 1, or two equal ends, return an end with no round trip
    /// through Oklab, so a color two themes share stays itself through their lerp.
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let (a, b) = (*a, *b);
        if t == 0.0 {
            return a;
        }
        if t == 1.0 || a == b {
            return b;
        }
        Self::from_motion(a.to_motion().lerp_lanes(b.to_motion(), t))
    }
}

impl Animatable for RgbaF32 {
    #[inline]
    fn sub(&self, other: &Self) -> Self {
        Self::new(
            self.r - other.r,
            self.g - other.g,
            self.b - other.b,
            self.a - other.a,
        )
    }

    #[inline]
    fn add(&self, other: &Self) -> Self {
        Self::new(
            self.r + other.r,
            self.g + other.g,
            self.b + other.b,
            self.a + other.a,
        )
    }

    #[inline]
    fn scale(&self, k: f32) -> Self {
        Self::new(self.r * k, self.g * k, self.b * k, self.a * k)
    }

    #[inline]
    fn magnitude_squared(&self) -> f32 {
        self.r * self.r + self.g * self.g + self.b * self.b + self.a * self.a
    }

    #[inline]
    fn settle_distance_squared(&self) -> f32 {
        self.magnitude_squared() / (SETTLE_EPS * SETTLE_EPS)
    }

    #[inline]
    fn zero() -> Self {
        Self::TRANSPARENT
    }

    #[inline]
    fn to_motion(&self) -> Self {
        let lab = Oklab::from_color(*self).scale(self.a);
        Self::new(lab.l, lab.a, lab.b, self.a)
    }

    /// Divided by alpha, or by the largest cone root when that is larger, so no recovered cone
    /// root passes white's 1, the hue kept. Oklab's inverse cubes, so a division by an alpha near
    /// 0 would paint as `1/α²` and flash far past white on an overshoot toward a nearly
    /// transparent color. A tween within its in-gamut ends stays under the cap but for rounding;
    /// an HDR color is capped at white while it moves. With no alpha there is no color to
    /// recover, so the channels are zero.
    #[inline]
    fn from_motion(motion: Self) -> Self {
        let Self { r, g, b, a } = motion;
        if a <= 0.0 {
            return Self::new(0.0, 0.0, 0.0, a);
        }
        let roots = Oklab { l: r, a: g, b }.cone_roots();
        let cap = roots.iter().fold(a, |cap, root| cap.max(root.abs()));
        oklab::cone_color(roots.map(|root| root / cap)).with_alpha(a)
    }
}

impl hash::Hash for RgbaF32 {
    #[inline]
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        self.hash_eq(state);
    }
}

/// A color under both of the crate's float tolerances. [`Hash`](std::hash::Hash) is the
/// equality-compatible half; the visual half is what a content cache keys on. They must not meet
/// in one key, or a difference the eye cannot see would split it on one field and not another.
impl FloatHash for RgbaF32 {
    #[inline]
    fn hash_eq<H: hash::Hasher>(&self, state: &mut H) {
        self.r.hash_eq(state);
        self.g.hash_eq(state);
        self.b.hash_eq(state);
        self.a.hash_eq(state);
    }

    #[inline]
    fn hash_visual<H: hash::Hasher>(&self, state: &mut H) {
        self.r.hash_visual(state);
        self.g.hash_visual(state);
        self.b.hash_visual(state);
        self.a.hash_visual(state);
    }
}

/// The contrast WCAG 1.4.3 asks of text against its ground, as [`RgbaF32::contrast_ratio`]
/// measures it (<https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum>).
pub(crate) const TEXT_CONTRAST: f32 = 4.5;

pub const CHANNEL_RULE: &str =
    "a color must have finite channels that round to within ±65504 in f16";

/// True if every channel of `c` is a [lane](domain::is_lane).
#[inline]
pub const fn is_color(c: RgbaF32) -> bool {
    // `&`, not `&&`: unordered, the four compares are one vector compare.
    domain::is_lane(c.r) & domain::is_lane(c.g) & domain::is_lane(c.b) & domain::is_lane(c.a)
}

impl RgbaF32 {
    /// Panics unless this is a [color](is_color): every channel a [lane](domain::lane), as a color
    /// lowers to f16 lanes. Above `1` is valid (HDR, tween overshoot), and so is below `0`, which
    /// the lowering clamps.
    #[inline]
    #[track_caller]
    pub(crate) const fn assert_valid(self) {
        assert!(is_color(self), "{}", CHANNEL_RULE);
    }

    /// Fully transparent black; [`Self::is_noop`] is `true`.
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    /// Opaque white.
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    /// Opaque black.
    pub const BLACK: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    /// Alpha is non-positive, NaN, or within `EPS` of zero: paints nothing.
    #[inline]
    pub const fn is_noop(self) -> bool {
        // Alpha decides visibility; color channels are screened for NaN only (see
        // `RgbaF16::is_noop`).
        domain::is_invisible(self.a) || self.has_nan()
    }

    /// True if any channel is NaN.
    #[inline]
    pub(crate) const fn has_nan(self) -> bool {
        self.r.is_nan() || self.g.is_nan() || self.b.is_nan() || self.a.is_nan()
    }

    /// Linear channels and a straight alpha, stored as given. A color a human picked arrives
    /// through [`Self::srgb`] or [`Self::hex`].
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// `(r, g, b)` in 0..1 sRGB-encoded space, linearized on the way in.
    #[inline]
    pub const fn srgb(r: f32, g: f32, b: f32) -> Self {
        Self::srgba(r, g, b, 1.0)
    }

    /// [`Self::srgb`] with an explicit straight alpha, which is not linearized.
    // Inlined so that a literal color is a constant in the caller, not three decodes a call.
    #[inline]
    pub const fn srgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self {
            r: srgb_transfer::decode(r as f64),
            g: srgb_transfer::decode(g as f64),
            b: srgb_transfer::decode(b as f64),
            a,
        }
    }

    /// From `self` toward `other` at `t` in linear light, each color counting by its alpha: a mix
    /// with a clear color fades and keeps its hue, and one that leaves no alpha is
    /// [`Self::TRANSPARENT`]. Between two opaque colors it is per channel. [`Lerp::lerp`] takes the
    /// same steps in Oklab, even to the eye.
    #[inline]
    pub const fn mix(self, other: Self, t: f32) -> Self {
        let a = self.a + (other.a - self.a) * t;
        if a <= 0.0 {
            return Self::TRANSPARENT;
        }
        self.lerp_lanes(other, t * other.a / a).with_alpha(a)
    }

    /// Per channel from `self` toward `other` at `t`, alpha as one more: the blend of two colors
    /// premultiplied, or in motion space, which is.
    #[inline]
    pub(crate) const fn lerp_lanes(self, other: Self, t: f32) -> Self {
        Self::new(
            self.r + (other.r - self.r) * t,
            self.g + (other.g - self.g) * t,
            self.b + (other.b - self.b) * t,
            self.a + (other.a - self.a) * t,
        )
    }

    /// `self` over `under`, both straight: the one color that paints what the two do in turn, as
    /// source-over is associative and every blend is linear. An alpha out of `0..=1` counts as it
    /// paints, clamped. Exactly opaque over an opaque color.
    pub const fn over(self, under: Self) -> Self {
        let own = self.a.clamp(0.0, 1.0);
        let shown = 1.0 - own;
        let under_a = under.a.clamp(0.0, 1.0);
        let a = 1.0 - shown * (1.0 - under_a);
        if a == 0.0 {
            return Self::TRANSPARENT;
        }
        let from_under = under_a * shown;
        Self::new(
            (self.r * own + under.r * from_under) / a,
            (self.g * own + under.g * from_under) / a,
            (self.b * own + under.b * from_under) / a,
            a,
        )
    }

    /// [`Self::with_alpha`] in 255ths, the step the hex form holds, so a default color is saved as
    /// hex and loads back the same.
    pub const fn with_alpha8(self, a: u8) -> Self {
        self.with_alpha(alpha_of_byte(a))
    }

    /// The relative luminance of the linear channels, as WCAG defines it
    /// (<https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum>): the weights of the
    /// Rec. 709 primaries. Alpha does not count.
    pub const fn luminance(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// The WCAG contrast ratio of the two colors' [luminances](Self::luminance), the lighter's
    /// over the darker's, each plus 0.05: from 1 for one color to 21 for black on white.
    pub const fn contrast_ratio(self, other: Self) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        let (light, dark) = if a > b { (a, b) } else { (b, a) };
        (light + 0.05) / (dark + 0.05)
    }

    /// Replace the alpha channel, preserving RGB (storage is straight alpha).
    pub const fn with_alpha(self, a: f32) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }

    /// Decode sRGB-encoded bytes; alpha is `a / 255`. `const`, so a hex literal can be a
    /// constant. Exact: a compile-time table lookup, so [`Self::to_srgba8`] returns every byte.
    pub const fn from_srgba8(bytes: SrgbaU8) -> Self {
        Self {
            r: srgb_transfer::DECODED_BYTES[bytes.r as usize],
            g: srgb_transfer::DECODED_BYTES[bytes.g as usize],
            b: srgb_transfer::DECODED_BYTES[bytes.b as usize],
            a: alpha_of_byte(bytes.a),
        }
    }

    /// Packed `0xRRGGBB` sRGB literal, opaque: `#3366CC` is `hex(0x3366CC)`.
    ///
    /// # Panics
    ///
    /// As [`SrgbaU8::hex`]: `rgb` is above `0xFFFFFF`.
    #[track_caller]
    pub const fn hex(rgb: u32) -> Self {
        Self::from_srgba8(SrgbaU8::hex(rgb))
    }

    /// Packed `0xRRGGBBAA` sRGB literal, alpha last as CSS orders it: [`SrgbaU8::hexa`],
    /// decoded.
    pub const fn hexa(rgba: u32) -> Self {
        Self::from_srgba8(SrgbaU8::hexa(rgba))
    }

    /// Inverts [`Self::from_srgba8`] exactly.
    pub const fn to_srgba8(self) -> SrgbaU8 {
        SrgbaU8 {
            r: srgb_transfer::encode_byte(self.r),
            g: srgb_transfer::encode_byte(self.g),
            b: srgb_transfer::encode_byte(self.b),
            a: num::unit_to_u8(self.a),
        }
    }
}

/// `color` times `tint`, channel by channel with alpha: the rule for mesh, image and stroke
/// tints.
#[inline]
pub const fn tinted(color: RgbaF32, tint: RgbaF32) -> RgbaF32 {
    RgbaF32 {
        r: color.r * tint.r,
        g: color.g * tint.g,
        b: color.b * tint.b,
        a: color.a * tint.a,
    }
}

/// The color channels multiplied by alpha, the form color blends interpolate in. Still an
/// `RgbaF32`; dividing alpha back out is the caller's.
#[inline]
pub const fn premultiplied(color: RgbaF32) -> RgbaF32 {
    RgbaF32 {
        r: color.r * color.a,
        g: color.g * color.a,
        b: color.b * color.a,
        a: color.a,
    }
}

impl From<SrgbaU8> for RgbaF32 {
    #[inline]
    fn from(bytes: SrgbaU8) -> Self {
        Self::from_srgba8(bytes)
    }
}

/// The wire format, which [`FromStr`](str::FromStr) reads back to the same value: CSS hex,
/// `#rrggbb` or `#rrggbbaa` below full alpha, for a color on the 8-bit sRGB grid; otherwise CSS
/// Color 4's `color(srgb-linear r g b)`, with ` / a` below full alpha, the stored linear channels
/// in the shortest digits that round-trip. Refused: hex alone, which moves every color off the
/// grid.
impl fmt::Display for RgbaF32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bytes = self.to_srgba8();
        if Self::from_srgba8(bytes) != *self {
            let Self { r, g, b, a } = *self;
            return if a == 1.0 {
                write!(f, "color(srgb-linear {r} {g} {b})")
            } else {
                write!(f, "color(srgb-linear {r} {g} {b} / {a})")
            };
        }
        let SrgbaU8 { r, g, b, a } = bytes;
        if a == 0xff {
            write!(f, "#{r:02x}{g:02x}{b:02x}")
        } else {
            write!(f, "#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

/// Through [`fmt::Display`], so a file and a format string write one form.
impl Serialize for RgbaF32 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for RgbaF32 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Cow::<'de, str>::deserialize(deserializer)?;
        parse(raw.trim()).map_err(D::Error::custom)
    }
}

/// The forms the wire format reads. Not trimmed, as the caller decides what whitespace means; a
/// file's string is, as a person writes it.
impl str::FromStr for RgbaF32 {
    type Err = ParseColorError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        parse(value)
    }
}

/// An 8-bit alpha as a straight alpha: the one conversion, so a color built from 255ths is on the
/// grid [`RgbaF32::from_srgba8`] reads.
const fn alpha_of_byte(a: u8) -> f32 {
    a as f32 / 255.0
}

/// A hex color, or `color(srgb-linear …)`.
fn parse(value: &str) -> Result<RgbaF32, ParseColorError> {
    match value.strip_prefix("color(") {
        Some(body) => parse_linear(body),
        None => parse_hex(value),
    }
}

/// Parse the body of `color(srgb-linear r g b)` or `color(srgb-linear r g b / a)` after its
/// `color(`: plain numbers, as [`Serialize`] writes them, every channel finite. CSS's
/// percentages and `none` are not read, nor any space but `srgb-linear`.
fn parse_linear(body: &str) -> Result<RgbaF32, ParseColorError> {
    let inner = body
        .strip_suffix(')')
        .and_then(|inner| inner.trim_start().strip_prefix("srgb-linear"))
        .filter(|channels| channels.starts_with(char::is_whitespace))
        .ok_or(ParseColorError::LinearForm)?;
    let (channels, alpha) = match inner.split_once('/') {
        Some((channels, alpha)) => (channels, Some(alpha)),
        None => (inner, None),
    };
    let [r, g, b] = linear_numbers(channels)?;
    let [a] = match alpha {
        Some(alpha) => linear_numbers(alpha)?,
        None => [1.0],
    };
    let color = RgbaF32::new(r, g, b, a);
    if is_color(color) {
        Ok(color)
    } else {
        Err(ParseColorError::Channel)
    }
}

/// Exactly `N` whitespace-separated numbers.
fn linear_numbers<const N: usize>(text: &str) -> Result<[f32; N], ParseColorError> {
    let mut words = text.split_whitespace();
    let mut values = [0.0; N];
    for value in &mut values {
        *value = words
            .next()
            .and_then(|word| word.parse().ok())
            .ok_or(ParseColorError::LinearForm)?;
    }
    match words.next() {
        Some(_) => Err(ParseColorError::LinearForm),
        None => Ok(values),
    }
}

/// Parse `#rrggbb` / `#rrggbbaa` (the `#` optional) into an sRGB [`RgbaF32`]. Input is untrusted,
/// so every rejection is an `Err`. Lengths select on bytes and digits are decoded by hand:
/// indexing the `str` would panic on a char boundary for 6- or 8-byte non-ASCII input (`"日本"`),
/// and `u8::from_str_radix` would accept a leading `+`.
fn parse_hex(value: &str) -> Result<RgbaF32, ParseColorError> {
    let body = value.strip_prefix('#').unwrap_or(value).as_bytes();
    let parse_byte = |idx: usize| -> Result<u8, ParseColorError> {
        Ok((hex_nibble(body[idx])? << 4) | hex_nibble(body[idx + 1])?)
    };
    match body.len() {
        6 => Ok(RgbaF32::from_srgba8(SrgbaU8::rgb(
            parse_byte(0)?,
            parse_byte(2)?,
            parse_byte(4)?,
        ))),
        8 => Ok(RgbaF32::from_srgba8(SrgbaU8::new(
            parse_byte(0)?,
            parse_byte(2)?,
            parse_byte(4)?,
            parse_byte(6)?,
        ))),
        _ => Err(ParseColorError::Length),
    }
}

/// One hex digit's value, either case; anything else is a rejection.
const fn hex_nibble(byte: u8) -> Result<u8, ParseColorError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(ParseColorError::Digit),
    }
}

#[cfg(test)]
mod tests;
