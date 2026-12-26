//! App-supplied triangle geometry: the GPU vertex, the indexed mesh an app builds, and the screens
//! that keep a malformed one from the renderer.

use crate::common::content_hash::ContentHash;
use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::rect::aabb::Aabb;
use crate::primitives::math::domain::vec2;
use crate::primitives::math::float_hash::FloatHash;
use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use std::hash::Hasher as _;

/// One vertex of a user-supplied mesh: 12 B (pos 8 + color 4), no padding, castable straight into
/// a wgpu vertex buffer.
///
/// `pos` is in owner-local logical px (origin at the owner-rect top-left, after `local_rect.min`);
/// the composer bakes in the transform and DPI scale.
///
/// `color` is sRGB-encoded bytes with straight alpha: a hex color survives exactly, any other
/// lands within half a display step. The shader decodes it per vertex, so the rasterizer
/// interpolates linear light, and premultiplies at output.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct MeshVertex {
    pub(crate) pos: Vec2,
    pub(crate) color: SrgbaU8,
}

impl MeshVertex {
    /// Construct at `pos`, `color` encoded to sRGB bytes, as a gradient stop stores its color.
    pub(crate) const fn new(pos: Vec2, color: RgbaF32) -> Self {
        Self {
            pos,
            color: color.to_srgba8(),
        }
    }
}

/// User-side mesh builder. The framework copies the slices into the active `Tree`'s arena at
/// `add_shape`, so the `Mesh` need only outlive that call.
///
/// Indices are `u32` (`wgpu::IndexFormat::Uint32`). Winding is conventionally CCW but the pipeline
/// does not cull.
#[derive(Default, Clone, Debug)]
pub struct Mesh {
    /// Private, as the hashes and the bounds follow every push: a write past the mutators would
    /// leave them stale.
    vertices: Vec<MeshVertex>,
    idxs: Vec<u32>,
    /// The vertices hashed as they are pushed, and the indices beside them: each mutator only
    /// appends, so a retained mesh hashes nothing per frame. Path-independent: one vertex at a
    /// time and one triangle at a time, two writes each, however they came in.
    vertex_hash: Hasher,
    idx_hash: Hasher,
    /// The owner-local AABB of the vertices, grown as each is pushed; `None` while empty.
    bounds: Option<Aabb>,
}

impl Mesh {
    /// An empty mesh, allocating nothing.
    #[inline]
    pub const fn new() -> Self {
        Self {
            vertices: Vec::new(),
            idxs: Vec::new(),
            vertex_hash: Hasher::new(),
            idx_hash: Hasher::new(),
            bounds: None,
        }
    }

    /// [`Self::new`] with both buffers reserved.
    #[inline]
    pub fn with_capacity(vertices: usize, idxs: usize) -> Self {
        Self {
            vertices: Vec::with_capacity(vertices),
            idxs: Vec::with_capacity(idxs),
            vertex_hash: Hasher::new(),
            idx_hash: Hasher::new(),
            bounds: None,
        }
    }

    /// Drop the contents, keeping capacity.
    #[inline]
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.idxs.clear();
        self.vertex_hash = Hasher::new();
        self.idx_hash = Hasher::new();
        self.bounds = None;
    }

    /// Non-paintable: no vertices, or indices not forming whole triangles. Mirrors
    /// `DrawMeshPayload::is_noop`.
    #[inline]
    pub const fn is_noop(&self) -> bool {
        self.vertices.is_empty() || self.idxs.len() < 3 || !self.idxs.len().is_multiple_of(3)
    }

    pub(crate) const fn vertices(&self) -> &[MeshVertex] {
        self.vertices.as_slice()
    }

    pub(crate) const fn idxs(&self) -> &[u32] {
        self.idxs.as_slice()
    }

    /// Stable hash of vertices and indices, the same however the mesh was built. A vertex hashes
    /// exactly, as a fit may scale any step of it to one that shows.
    pub fn content_hash(&self) -> ContentHash {
        let mut h = self.vertex_hash.clone();
        h.write_usize(self.vertices.len());
        h.write_usize(self.idxs.len());
        h.write_u64(self.idx_hash.finish());
        ContentHash::finish(&h)
    }

    /// Push `vertex`, hashing it and growing the bounds.
    #[inline]
    fn push_vertex(&mut self, vertex: MeshVertex) {
        self.hash_vertex(vertex);
        match &mut self.bounds {
            Some(bounds) => bounds.push(vertex.pos),
            None => self.bounds = Some(Aabb::at(vertex.pos)),
        }
        self.vertices.push(vertex);
    }

    #[inline]
    fn hash_vertex(&mut self, vertex: MeshVertex) {
        vertex.pos.hash_eq(&mut self.vertex_hash);
        self.vertex_hash.write_u32(vertex.color.to_u32());
    }

    /// Push a triangle's indices, hashing them in two writes.
    #[inline]
    fn push_triangle(&mut self, [a, b, c]: [u32; 3]) {
        self.idx_hash.write_u64(Word::new().u32(a).u32(b).get());
        self.idx_hash.write_u32(c);
        self.idxs.extend_from_slice(&[a, b, c]);
    }

    /// Push a vertex; returns its index for [`Self::add_triangle`].
    ///
    /// # Panics
    ///
    /// Panics unless `pos` is an [offset](crate::widget::domain::is_offset) and `color` a
    /// [color](crate::widget::domain::is_color), or if the new vertex index cannot be represented
    /// by `u32`.
    #[inline]
    #[track_caller]
    pub fn add_vertex(&mut self, pos: Vec2, color: impl Into<RgbaF32>) -> u32 {
        let color = color.into();
        color.validate();
        let idx = checked_vertex_idx(self.vertices.len());
        self.push_vertex(MeshVertex::new(vec2::offset(pos), color));
        idx
    }

    /// Push three indices (CCW by convention).
    ///
    /// # Panics
    ///
    /// Panics if an index does not refer to an existing vertex: one comparison per triangle, as
    /// a wrong value never draws quietly.
    #[inline]
    #[track_caller]
    pub fn add_triangle(&mut self, a: u32, b: u32, c: u32) {
        assert!(
            (a.max(b).max(c) as usize) < self.vertices.len(),
            "mesh triangle indices [{a}, {b}, {c}] exceed vertex count {}",
            self.vertices.len(),
        );
        self.push_triangle([a, b, c]);
    }

    /// Append another mesh, offsetting its indices into this mesh's vertex space.
    ///
    /// # Panics
    ///
    /// Panics if the combined vertex indices cannot be represented by `u32`.
    #[track_caller]
    pub fn append(&mut self, other: &Self) {
        if other.vertices.is_empty() {
            return;
        }
        let combined_vertex_count = self
            .vertices
            .len()
            .checked_add(other.vertices.len())
            .expect("combined mesh vertex count overflowed usize");
        checked_vertex_idx(combined_vertex_count - 1);
        let base = checked_vertex_idx(self.vertices.len());
        for &vertex in &other.vertices {
            self.hash_vertex(vertex);
        }
        self.vertices.extend_from_slice(&other.vertices);
        let other_bounds = other.bounds.expect("a mesh with vertices has bounds");
        self.bounds = Some(
            self.bounds
                .map_or(other_bounds, |bounds| bounds.union(other_bounds)),
        );
        self.idxs.reserve(other.idxs.len());
        let (triangles, rest) = other.idxs.as_chunks::<3>();
        debug_assert!(rest.is_empty(), "a mesh holds whole triangles");
        for &[a, b, c] in triangles {
            // Not a `map`, whose closure would report its own line.
            self.push_triangle([
                checked_rebased_idx(base, a),
                checked_rebased_idx(base, b),
                checked_rebased_idx(base, c),
            ]);
        }
    }

    /// Owner-local AABB of `vertices`; empty gives `Rect::ZERO`.
    pub const fn bbox(&self) -> Rect {
        match self.bounds {
            Some(bounds) => bounds.finish(),
            None => Rect::ZERO,
        }
    }

    /// Filled convex polygon (fan around the first vertex).
    /// A non-convex polygon renders wrong.
    ///
    /// # Panics
    ///
    /// As [`Self::add_vertex`].
    #[track_caller]
    pub fn filled_polygon(points: &[Vec2], color: impl Into<RgbaF32>) -> Self {
        if points.len() < 3 {
            return Self::new();
        }
        let color = color.into();
        let mut m = Self::with_capacity(points.len(), (points.len() - 2) * 3);
        let i0 = m.add_vertex(points[0], color);
        let mut prev = m.add_vertex(points[1], color);
        for &p in &points[2..] {
            let next = m.add_vertex(p, color);
            m.add_triangle(i0, prev, next);
            prev = next;
        }
        m
    }
}

#[inline]
#[track_caller]
fn checked_vertex_idx(idx: usize) -> u32 {
    u32::try_from(idx).expect("mesh vertex index exceeds u32 range")
}

#[inline]
#[track_caller]
const fn checked_rebased_idx(base: u32, idx: u32) -> u32 {
    base.checked_add(idx)
        .expect("appended mesh index exceeds u32 range")
}

#[cfg(test)]
mod tests;
