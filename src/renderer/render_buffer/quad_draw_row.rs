//! The quad stream's rows: each instance beside the key of the pipeline it draws through.

use crate::primitives::brush::fill_kind::FillKind;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::urect::URect;
use crate::primitives::packed::fill_axis::FillAxis;
use crate::renderer::render_buffer::fill_form::FillForm;
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::shape_header::ShapeHeader;
use crate::renderer::row_table::lut_row::LutRow;
use bytemuck::{Pod, Zeroable};
use palantir_derive::Soa;

/// One quad of the stream. SoA storage lets the backend upload `rows.instance()` in one write.
#[derive(Soa, Clone, Copy, Debug)]
#[soa(QuadDrawRows)]
pub(crate) struct QuadDrawRow {
    pub(crate) key: QuadKey,
    /// The clip in force where the composer drew the quad, then, once its group closes, the
    /// scissor of the run it draws in, `None` for none: what the composer joins and lists quad
    /// runs by. The backend reads the run's.
    pub(crate) scissor: Option<URect>,
    /// A fill's [`QuadInstance`], or a shadow's [`ShadowInstance`](crate::renderer::render_buffer::shadow_instance::ShadowInstance)
    /// in a quad's bytes, as `key` says.
    pub(crate) instance: QuadInstance,
}

/// What a quad of the stream draws: a fill through its form, or a shadow, whose entry the backend
/// picks from the cutout plan it alone holds. Refused: the key as bits of the instance's paint
/// word, which the backend read back at upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QuadKey {
    Fill(FillForm),
    Shadow,
}

impl QuadKey {
    /// Whether a quad of `header` holds the shape its pipeline draws: a box's points and inradius
    /// are its rect's and radii's; a triangle holds its own, and a shadow draws no template.
    pub(crate) fn holds_shape(self, header: &ShapeHeader) -> bool {
        match self {
            Self::Fill(form) => form.shape() == ShapeForm::Triangle || header.is_box(),
            Self::Shadow => true,
        }
    }
}

/// Per-instance quad data, read through `QUAD_INSTANCE_ATTRS` (backend), which takes each field's
/// offset; no tail padding, as vertex strides need only 4-byte alignment.
///
/// **Solid fill:** `fill_kind` is [`FillKind::SOLID`], `fill` is the color, `fill_lut_row` and
/// `fill_axis` are ignored.
///
/// **Linear-gradient fill:** `fill_kind` is [`FillKind::LINEAR`], `fill_lut_row` indexes the
/// gradient row, `fill_axis = (dir_x, dir_y, t0, t1)` gives the projection axis and range; `fill`
/// is white, the shader's multiplier on the ramp, so its alpha carries a fade.
///
/// **Border** is inline `border_color` and `border_width` so the user `Border` can carry non-`Pod`
/// sources; gradient borders are unsupported.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, Pod, Zeroable)]
pub(crate) struct QuadInstance {
    /// The shape, its turn and its rounded clips, as every template pipeline's instance opens.
    pub(crate) header: ShapeHeader,
    /// Linear-RGB fill as four `f16` (8 B), straight alpha; the shader premultiplies at output.
    pub(crate) fill: RgbaF16,
    pub(crate) border_color: RgbaF16,
    pub(crate) border_width: f32,
    /// Packed brush metadata; see [`FillKind`].
    pub(crate) fill_kind: FillKind,
    /// Gradient row when `fill_kind` is a gradient tag; solid quads write and ignore the
    /// magenta fallback `LutRow::FALLBACK` (0).
    pub(crate) fill_lut_row: LutRow,
    pub(crate) fill_axis: FillAxis,
}

impl QuadInstance {
    /// A box over `rect`, every other lane at its default.
    pub(crate) fn of_rect(rect: Rect) -> Self {
        Self {
            header: ShapeHeader::of_box(rect),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::corners::Corners;
    use crate::primitives::geometry::rect::Rect;
    use crate::renderer::render_buffer::fill_form::{FillBrush, FillForm};
    use crate::renderer::render_buffer::quad_draw_row::QuadKey;
    use crate::renderer::render_buffer::shape_form::ShapeForm;
    use crate::renderer::render_buffer::shape_header::ShapeHeader;

    /// A box fill holds its shape where its points and inradius are its rect's; a triangle and a
    /// shadow hold theirs whatever the header's points.
    #[test]
    fn a_quad_holds_its_shape_by_its_key() {
        let rect = Rect::new(0.0, 0.0, 4.0, 2.0);
        let boxed = ShapeHeader::of_box(rect);
        let bare = ShapeHeader {
            rect,
            ..ShapeHeader::default()
        };
        let fill = QuadKey::Fill(FillForm::BOX_SOLID);
        let triangle = QuadKey::Fill(FillForm::new(ShapeForm::Triangle, FillBrush::Solid));
        assert!(fill.holds_shape(&boxed));
        assert!(!fill.holds_shape(&bare));
        assert!(triangle.holds_shape(&bare));
        assert!(QuadKey::Shadow.holds_shape(&bare));
        // 32 deep by its edges, 30 by its arc of 50.
        let arc = |inradius: f32| {
            let rect = Rect::new(0.0, 0.0, 68.0, 64.0);
            ShapeHeader {
                rect,
                points: ShapeHeader::box_points(rect.size),
                corners: Corners::new(50.0, 0.0, 0.0, 0.0),
                inradius,
                ..ShapeHeader::default()
            }
        };
        assert!(fill.holds_shape(&arc(30.0)));
        assert!(!fill.holds_shape(&arc(32.0)));
    }
}
