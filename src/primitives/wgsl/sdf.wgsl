// The rounded rect's signed distance, per-corner radii fitted on the CPU.

// The signed distance of `p`, from the top-left of a rect of `size`, to that rect with a corner
// radius `(tl, tr, br, bl)` at each corner, negative inside. A corner's arc counts where `p` lies in
// its square, and the distance is the largest of the edges' and the arcs': a radius may pass half a
// side, so two opposite squares can overlap. Refused: the arc of the quadrant `p` lies in, which
// leaves an arc's end past the middle to a neighbor's.
fn palantir_sdf_rounded_rect(p: vec2<f32>, size: vec2<f32>, radius: vec4<f32>) -> f32 {
    let far = size - p;
    let qx = radius - vec4<f32>(p.x, far.x, far.x, p.x);
    let qy = radius - vec4<f32>(p.y, p.y, far.y, far.y);
    let edge = max(max(-p.x, -far.x), max(-p.y, -far.y));
    let arcs = select(vec4<f32>(edge), sqrt(qx * qx + qy * qy) - radius, min(qx, qy) > vec4<f32>(0.0));
    return max(edge, max(max(arcs.x, arcs.y), max(arcs.z, arcs.w)));
}
