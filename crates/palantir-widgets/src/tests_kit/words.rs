//! [`Words`]: a text a widget drew.

use palantir_core::{GlyphFont, Rect, SrgbaU8};
use palantir_render::{Drawn, DrawnPaint};

/// A text with the box it fills, its color in the 8 bits a frame keeps whole.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Words {
    pub(crate) text: String,
    pub(crate) rect: Rect,
    pub(crate) font: GlyphFont,
    pub(crate) color: SrgbaU8,
}

impl Words {
    /// The text `drawn` is, or `None` where it is no text.
    pub(crate) fn read(drawn: &Drawn) -> Option<Self> {
        match &drawn.paint {
            DrawnPaint::Text {
                text, font, color, ..
            } => Some(Self {
                text: text.clone(),
                rect: drawn.rect,
                font: *font,
                color: color.to_srgba8(),
            }),
            _ => None,
        }
    }
}
