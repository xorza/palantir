// Antialiased coverage of an edge, which every palantir shader takes from a signed distance.

// See `AA_HALF_WIDTH` in `primitives::paint::antialias`: the half-width of the box filter every
// edge is antialiased with.
const PALANTIR_AA_HALF_WIDTH: f32 = /*{AA_HALF_WIDTH}*/;

// Coverage, at a pixel centered `d` outside an edge (negative inside), of
// the side the edge bounds: zero from `PALANTIR_AA_HALF_WIDTH` out, full from
// `PALANTIR_AA_HALF_WIDTH` in.
fn palantir_edge_coverage(d: f32) -> f32 {
    return clamp((PALANTIR_AA_HALF_WIDTH - d) / (2.0 * PALANTIR_AA_HALF_WIDTH), 0.0, 1.0);
}

// Coverage, at a pixel centered `d` outside the nearest edge of a shape, of the shape, whose
// deepest point lies `half_width` inside its edges: what the near edge leaves of the pixel and what
// the far one, `2 · half_width` across, leaves of it, less the whole they count twice. So a shape
// narrower than the filter covers no more than its own width, and one of a negative width nothing.
fn palantir_shape_coverage(d: f32, half_width: f32) -> f32 {
    return max(palantir_edge_coverage(d) + palantir_edge_coverage(-2.0 * half_width - d) - 1.0, 0.0);
}
