//! Why raw pixels or a PNG cannot make an [`Image`](crate::Image).

use glam::UVec2;
use std::error;
use std::fmt::{self, Display, Formatter};

/// Why [`Image::from_srgba8`](crate::Image::from_srgba8) refused its pixels; they come from
/// decoders or files, so each flaw is an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageDataError {
    /// A dimension is zero.
    ZeroSize {
        /// The size given.
        size: UVec2,
    },
    /// The byte length of the size overflows the address space.
    LengthOverflow {
        /// The size given.
        size: UVec2,
    },
    /// The pixel buffer is not `size.x * size.y * 4` bytes long.
    LengthMismatch {
        /// The size given.
        size: UVec2,
        /// The byte length the size needs.
        expected: usize,
        /// The byte length given.
        actual: usize,
    },
}

impl Display for ImageDataError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::ZeroSize { size } => {
                write!(
                    f,
                    "RGBA8 dimensions must be non-zero, got {}x{}",
                    size.x, size.y
                )
            }
            Self::LengthOverflow { size } => write!(
                f,
                "RGBA8 dimensions {}x{} overflow addressable byte length",
                size.x, size.y
            ),
            Self::LengthMismatch {
                size,
                expected,
                actual,
            } => write!(
                f,
                "RGBA8 byte length {actual} does not match {}x{}x4 = {expected}",
                size.x, size.y
            ),
        }
    }
}

impl error::Error for ImageDataError {}

/// Why [`Image::from_png`](crate::Image::from_png) refused its bytes.
#[cfg(feature = "png")]
#[derive(Debug)]
pub enum DecodePngError {
    /// The bytes do not start as a PNG does.
    NotPng,
    /// A PNG that is broken or cut short.
    Broken(PngDecoderError),
    /// It takes more memory than a decode may: an image past 512 MiB, or metadata past 64 MiB.
    TooLarge,
}

#[cfg(feature = "png")]
impl Display for DecodePngError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPng => f.write_str("the bytes are not a PNG"),
            Self::Broken(_) => f.write_str("the PNG is broken"),
            Self::TooLarge => f.write_str("the PNG takes more memory than a decode may"),
        }
    }
}

#[cfg(feature = "png")]
impl error::Error for DecodePngError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Broken(source) => Some(source),
            Self::NotPng | Self::TooLarge => None,
        }
    }
}

/// A PNG decoder's failure kept whole but unnamed, so no decoder type reaches the published
/// surface.
#[cfg(feature = "png")]
#[derive(Debug)]
pub struct PngDecoderError(png::DecodingError);

#[cfg(feature = "png")]
impl PngDecoderError {
    pub(crate) const fn new(error: png::DecodingError) -> Self {
        Self(error)
    }
}

#[cfg(feature = "png")]
impl Display for PngDecoderError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

#[cfg(feature = "png")]
impl error::Error for PngDecoderError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        self.0.source()
    }
}
