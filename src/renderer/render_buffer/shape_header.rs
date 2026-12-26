//! [`ShapeHeader`]: the closed shape every template pipeline's instance opens with.

use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::paint::antialias::{self, AA_HALF_WIDTH};
use crate::renderer::render_buffer::clip_chain::ClipChain;
use bytemuck::{Pod, Zeroable};
use glam::Vec2;

/// A closed shape in physical px, as the shape template takes it, at the head of a quad's, an
/// image's and an effect's instance, so each pipeline reads it through one WGSL reader
/// (`PalantirShapeIn`, `palantir_shape_of`). Refused: the shape at other offsets in each
/// instance, three layouts and three readers that must agree by hand.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Pod, Zeroable)]
pub(crate) struct ShapeHeader {
    /// The shape's covering rect, unturned, moved by a turn about its pivot.
    pub(crate) rect: Rect,
    /// The sharp points from `rect.min`, clockwise on screen: a box's `(tl, tr, br, bl)`, a
    /// triangle's three points grown by its radius, its fourth unused. With `corners`' radii, the
    /// template's vertex stage builds the shape from them (`shape_template.wgsl`) with no branch.
    pub(crate) points: [Vec2; 4],
    /// A radius at each point, physical px.
    pub(crate) corners: Corners,
    /// The deepest any point lies inside the shape: [`Self::box_inradius`], or a triangle's own
    /// inradius plus its growth.
    pub(crate) inradius: f32,
    /// A paint animation's turn about `rect`'s center, in radians; `0` for none. `rect` and every
    /// lane stay in the shape's own unturned frame.
    pub(crate) rotation: f32,
    /// The rounded clips that cut the shape; [`ClipChain::NONE`] by default.
    pub(crate) clip: ClipChain,
}

impl ShapeHeader {
    /// A sharp box over `rect`, unturned and uncut.
    pub(crate) fn of_box(rect: Rect) -> Self {
        Self {
            rect,
            points: Self::box_points(rect.size),
            inradius: Self::box_inradius(rect.size, Corners::ZERO),
            ..Self::default()
        }
    }

    pub(crate) const fn box_points(size: Size) -> [Vec2; 4] {
        [
            Vec2::ZERO,
            Vec2::new(size.w, 0.0),
            Vec2::new(size.w, size.h),
            Vec2::new(0.0, size.h),
        ]
    }

    /// The deepest any point lies inside a box of `size` with `radii` fitted to it: inside its edges
    /// and its arcs. The largest circle inside touches either two opposite edges; a corner's arc and
    /// the two edges across from it; or the arcs of two opposite corners. The last two take a radius
    /// past half the shorter side.
    ///
    /// Refused: the edges alone, which reads a leaf as deeper than it is, so its interior turns
    /// inside out under a thick border.
    pub(crate) fn box_inradius(size: Size, radii: Corners) -> f32 {
        let edges = 0.5 * size.w.min(size.h);
        let [tl, tr, br, bl] = radii.to_array();
        if tl.max(tr).max(br).max(bl) <= edges {
            return edges;
        }
        // About the center `(w - ρ, h - ρ)` from the corner, `ρ` in from the edges across:
        // `(a - ρ)² + (b - ρ)² = (r - ρ)²`, whose larger root has its center in the corner's square.
        let of_corner = |r: f32| {
            let (a, b) = (size.w - r, size.h - r);
            if a >= r || b >= r {
                return f32::INFINITY;
            }
            let inradius = a + b - r + (2.0 * (r - a) * (r - b)).sqrt();
            if inradius >= a.max(b) {
                inradius
            } else {
                f32::INFINITY
            }
        };
        // Midway between the two arcs, on the line through their centers.
        let of_opposite = |r1: f32, r2: f32| {
            let between = Vec2::from(size) - Vec2::splat(r1 + r2);
            if between.max_element() < 0.0 {
                0.5 * (r1 + r2 - between.length())
            } else {
                f32::INFINITY
            }
        };
        [
            of_corner(tl),
            of_corner(tr),
            of_corner(br),
            of_corner(bl),
            of_opposite(tl, br),
            of_opposite(tr, bl),
        ]
        .into_iter()
        .fold(edges, f32::min)
    }

    /// Whether the header holds the box its rect and radii make.
    pub(crate) fn is_box(&self) -> bool {
        self.points == Self::box_points(self.rect.size)
            && self.inradius == Self::box_inradius(self.rect.size, self.corners)
    }

    /// The whole pixels a quad pipeline shades for a quad of this header, a fill's or a shadow's:
    /// `shaded_bounds` in `quad_pipeline/quad.wgsl` grows the rect to every pixel center within
    /// [`AA_HALF_WIDTH`]. A turned quad grows that far past each edge in its own frame, and shades
    /// the whole pixels around the result turned about the rect's center.
    pub(crate) fn shaded_rect(&self) -> Rect {
        let Self { rect, rotation, .. } = *self;
        if rotation == 0.0 {
            let grow = Vec2::splat(AA_HALF_WIDTH - 0.5);
            return Rect::from_min_max((rect.min - grow).floor(), (rect.max() + grow).ceil());
        }
        let turned = antialias::turned_reach(rect, rotation);
        Rect::from_min_max(turned.min.floor(), turned.max().ceil())
    }

    /// What [`Self::shaded_rect`] covers, in the quad's own unturned frame: a turned quad's rect
    /// grown by [`AA_HALF_WIDTH`], as its edges lie on no pixel there.
    pub(crate) fn own_shaded_rect(&self) -> Rect {
        if self.rotation == 0.0 {
            self.shaded_rect()
        } else {
            self.rect.inflated(AA_HALF_WIDTH)
        }
    }

    /// The bound of `surface`, a rect of the surface, in the quad's own unturned frame.
    pub(crate) fn in_own_frame(&self, surface: Rect) -> Rect {
        if self.rotation == 0.0 {
            surface
        } else {
            surface.turned_cover(self.rect.center(), -self.rotation)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::corners::Corners;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::size::Size;
    use crate::renderer::render_buffer::shape_header::ShapeHeader;

    /// How deep a box is, by hand: half its shorter side while no radius passes that. A half disk of
    /// 40 x 20 is still 10 deep, as the circle in its middle touches the flat side and the top. A
    /// quarter disk of 56 is `56 · (√2 - 1)`, from `(r - ρ)² = 2ρ²` about the center ρ in from both
    /// flat sides; an arc of 50 on a box of 68 x 64, whose straight ends are 18 and 14, is
    /// `18 + 14 - 50 + √(2 · 32 · 36) = 30`, whichever corner it rounds. A leaf of 56 is `(56 + 56 - 56·√2) / 2 = 56 · (1 - √2 / 2)`, midway between its
    /// two arcs; arcs of 40 and 24 on a box of 52 x 48, whose centers are (-12, -16) apart, 20, leave
    /// `(40 + 24 - 20) / 2 = 22`.
    #[test]
    fn a_box_is_as_deep_as_its_edges_and_arcs_let_it() {
        let root2 = 2f32.sqrt();
        for (size, radii, want) in [
            (Size::new(56.0, 20.0), Corners::ZERO, 10.0),
            (Size::new(56.0, 20.0), Corners::all(10.0), 10.0),
            (Size::new(40.0, 20.0), Corners::top(20.0), 10.0),
            (
                Size::new(56.0, 56.0),
                Corners::new(56.0, 0.0, 0.0, 0.0),
                56.0 * (root2 - 1.0),
            ),
            (
                Size::new(56.0, 56.0),
                Corners::new(0.0, 56.0, 0.0, 56.0),
                56.0 * (1.0 - root2 / 2.0),
            ),
            (
                Size::new(68.0, 64.0),
                Corners::new(50.0, 0.0, 0.0, 0.0),
                30.0,
            ),
            (
                Size::new(68.0, 64.0),
                Corners::new(0.0, 50.0, 0.0, 0.0),
                30.0,
            ),
            (
                Size::new(68.0, 64.0),
                Corners::new(0.0, 0.0, 50.0, 0.0),
                30.0,
            ),
            (
                Size::new(68.0, 64.0),
                Corners::new(0.0, 0.0, 0.0, 50.0),
                30.0,
            ),
            (
                Size::new(64.0, 68.0),
                Corners::new(50.0, 0.0, 0.0, 0.0),
                30.0,
            ),
            (
                Size::new(52.0, 48.0),
                Corners::new(40.0, 0.0, 24.0, 0.0),
                22.0,
            ),
            (
                Size::new(52.0, 48.0),
                Corners::new(0.0, 40.0, 0.0, 24.0),
                22.0,
            ),
        ] {
            let got = ShapeHeader::box_inradius(size, radii);
            assert!((got - want).abs() <= 1e-5, "{size:?} {radii:?}: {got}");
        }
    }

    /// A rect on pixel boundaries shades itself; otherwise every pixel its edges cross:
    /// (10.25, 3)..(20.5, 8) is columns 10..21, rows 3..8.
    #[test]
    fn a_quad_shades_the_pixels_its_edges_cross() {
        let shaded = |rect: Rect| {
            ShapeHeader {
                rect,
                ..ShapeHeader::default()
            }
            .shaded_rect()
        };
        let aligned = Rect::new(10.0, 3.0, 11.0, 5.0);
        assert_eq!(shaded(aligned), aligned);
        assert_eq!(shaded(Rect::new(10.25, 3.0, 10.25, 5.0)), aligned);
    }

    /// A turned quad shades the whole pixels around its turned bound, grown by the AA half width in
    /// its own frame even on whole-pixel edges. (10, 10)..(30, 20) grown 0.5 is 21 x 11, which
    /// turned 30° about its center (20, 15) reaches `10.5·cos + 5.5·sin = 11.84` across and
    /// `10.5·sin + 5.5·cos = 10.01` down, so (8.16, 4.99)..(31.84, 25.01), out to whole pixels
    /// (8, 4)..(32, 26). Without the growth it would be (8, 5)..(32, 25).
    #[test]
    fn a_turned_quad_shades_the_pixels_around_its_turned_bound() {
        let header = ShapeHeader {
            rect: Rect::new(10.0, 10.0, 20.0, 10.0),
            rotation: std::f32::consts::FRAC_PI_6,
            ..ShapeHeader::default()
        };
        assert_eq!(header.shaded_rect(), Rect::new(8.0, 4.0, 24.0, 22.0));
    }
}
