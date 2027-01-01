//! [`Face`]: the box a widget drew.

use palantir_core::{Border, Corners, RgbaF32, SrgbaU8};
use palantir_render::{Drawn, DrawnFill, DrawnPaint};

/// A box of one color with its corners and its border, the colors in the 8 bits a frame keeps
/// whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    pub(crate) corners: Corners,
    pub(crate) fill: SrgbaU8,
    pub(crate) border: SrgbaU8,
    pub(crate) border_width: f32,
}

impl Face {
    pub(crate) fn new(corners: Corners, fill: RgbaF32, border: Border) -> Self {
        Self {
            corners,
            fill: fill.to_srgba8(),
            border: border.color.to_srgba8(),
            border_width: border.width,
        }
    }

    /// The face `drawn` is, or `None` where it is no box of one color.
    pub(crate) fn read(drawn: &Drawn) -> Option<Self> {
        match drawn.paint {
            DrawnPaint::Box {
                corners,
                fill: DrawnFill::Solid(fill),
                border,
                ..
            } => Some(Self::new(corners, fill, border)),
            _ => None,
        }
    }
}
