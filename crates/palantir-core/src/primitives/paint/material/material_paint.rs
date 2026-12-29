//! [`MaterialPaint`]: a box's paint over the material it wears.

use crate::primitives::paint::error::PaintError;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::paint::Paint;

/// What covers a box that wears a material: its [`Paint`] over a [`Material`], as CSS pairs
/// `backdrop-filter` with `background-color`, `border` and `box-shadow`. A rect, a circle and a
/// triangle take it ([`Recorder::add_shape`](crate::widget::Recorder::add_shape)); [`Paint::with_material`] makes
/// one, and a [`Material`] alone paints as one with [`Paint::NONE`].
///
/// Bottom to top: a drop shadow; the material over the whole box, the border band included, as
/// CSS's backdrop filter covers the border box; the fill over the whole box too, which the
/// material shows through by the fill's alpha; an inset shadow inside the border; the border
/// inside the edge, over the fill.
///
/// A node wears a material as a shape of its own: a box that pads or clips draws it in a node
/// around the one that does, as a node's shapes paint inside its padding's clip.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct MaterialPaint {
    /// The fill, border and shadow, the fill over the material.
    pub paint: Paint,
    /// The backdrop effect under the fill.
    pub material: Material,
}

impl MaterialPaint {
    /// Whether the paint and the material hold their kinds: one branch-free test, the broken rule
    /// sought on the cold path alone, as [`Chrome`](crate::Chrome)'s.
    #[inline]
    pub(crate) const fn validate(&self) -> Result<(), PaintError> {
        if self.paint.is_valid() & self.material.is_valid() {
            Ok(())
        } else {
            Err(self.broken())
        }
    }

    #[cold]
    #[inline(never)]
    const fn broken(&self) -> PaintError {
        if self.paint.is_valid() {
            self.material.broken()
        } else {
            self.paint.broken()
        }
    }
}

impl From<Material> for MaterialPaint {
    fn from(material: Material) -> Self {
        Paint::NONE.with_material(material)
    }
}
