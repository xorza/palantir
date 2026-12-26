//! Composited image draw records.

use crate::primitives::color::rgba_f16::RgbaF16;
use crate::primitives::identity::texture_id::TextureId;
use crate::renderer::render_buffer::image_flags::ImageFlags;
use crate::renderer::render_buffer::shape_form::ShapeForm;
use crate::renderer::render_buffer::shape_header::ShapeHeader;
use glam::Vec2;
use palantir_derive::Soa;

/// One image draw row. SoA storage lets the backend upload `rows.instance()` in one write; `id` is
/// the registration id behind an `ImageHandle`.
#[derive(Soa, Clone, Copy, Debug, PartialEq)]
#[soa(ImageDrawRows)]
pub(crate) struct ImageDrawRow {
    pub(crate) id: TextureId,
    /// The geometry the draw takes, which picks its pipeline.
    pub(crate) key: ShapeForm,
    pub(crate) instance: ImageInstance,
}

/// Per-image GPU state. The shader samples at `uv_min + corner * uv_size` and multiplies by
/// `tint`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ImageInstance {
    /// The quad the image draws over, physical px, its turn and its rounded clips; and for an
    /// image of a box's or a triangle's [`ShapeForm`], the shape that clips it, which a plain
    /// image leaves unread.
    pub(crate) header: ShapeHeader,
    /// Top-left, in 0..1 texture coords, of the part of the texture the image shows, or of its
    /// repeats where tiled.
    pub(crate) uv_min: Vec2,
    /// Extent of that part: `(1, 1)` for the whole texture, smaller for a crop, `> 1` for repeats.
    pub(crate) uv_size: Vec2,
    /// Linear-RGBA tint, premultiplied in the shader.
    pub(crate) tint: RgbaF16,
    /// Tile wrap, the clamp to the UV rect ([`ImageFlags::CLAMP_TO_UV`]), min/mag nearest sampling
    /// and minification tap mode.
    pub(crate) flags: ImageFlags,
    /// The image's own rect relative to `header.rect.min`, past which a shaped image shows
    /// nothing. An edge on the shape's, within the composer's slack, or past it is out of reach
    /// (`f32::MAX`), so it fades with the shape's.
    pub(crate) decal_min: Vec2,
    pub(crate) decal_max: Vec2,
}
