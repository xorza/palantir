// An image clipped to a shape: the shape template (`shape_template.wgsl`) the vertex stage builds
// from the instance, and the image paint (`image_paint`) its fragment covers it with, faded past
// the image's own rect where the shape reaches beyond it.

// What a shaped image's fragment reads (`shaped_vertex`, `fs_shaped`).
struct ShapedOut {
    @builtin(position) clip: vec4<f32>,
    // The template region, distance and ring, as `TemplateOut` carries them.
    @location(0) @interpolate(flat) region: u32,
    @location(1) edge_coords: vec2<f32>,
    @location(2) @interpolate(flat) ring_r: f32,
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) uv_rect: vec4<f32>,
    @location(5) @interpolate(flat) tint: vec4<f32>,
    @location(6) @interpolate(flat) flags: u32,
    // The point in the shape's own frame, which the decal fade reads.
    @location(7) local: vec2<f32>,
    @location(8) @interpolate(flat) decal: vec4<f32>,
    @location(9) @interpolate(flat) chain: u32,
    // How deep the shape's deepest point lies inside every edge.
    @location(10) @interpolate(flat) inradius: f32,
};

// A box's template (`ShapeForm::Box`).
@vertex
fn vs_box(@builtin(vertex_index) vertex_idx: u32, shape: PalantirShapeIn, in: VsIn) -> ShapedOut {
    return shaped_vertex(vertex_idx, shape, in, 4u);
}

// A triangle's template (`ShapeForm::Triangle`), three of the instance's points.
@vertex
fn vs_triangle(@builtin(vertex_index) vertex_idx: u32, shape: PalantirShapeIn, in: VsIn) -> ShapedOut {
    return shaped_vertex(vertex_idx, shape, in, 3u);
}

// Vertex `vertex_idx` of the template of the instance's shape of `n` corners, a constant of each
// entry.
fn shaped_vertex(vertex_idx: u32, shape: PalantirShapeIn, in: VsIn, n: u32) -> ShapedOut {
    let rect_min = shape.rect.xy;
    let rect_size = shape.rect.zw;
    // No border: the image covers the whole shape.
    let v = palantir_template_vertex(palantir_fill_outlines(palantir_shape_of(shape, n), 0.0), vertex_idx);
    var out: ShapedOut;
    out.region = v.region;
    out.edge_coords = v.edge_coords;
    out.ring_r = v.ring_r;
    out.uv = in.uv.xy + v.pos / max(rect_size, vec2<f32>(1e-6)) * in.uv.zw;
    out.uv_rect = vec4<f32>(in.uv.xy, in.uv.xy + in.uv.zw);
    out.tint = in.tint;
    out.flags = in.flags;
    out.local = v.pos;
    out.decal = in.decal;
    out.chain = shape.chain;
    out.inradius = shape.inradius_rotation.x;
    out.clip = palantir_clip_from_px(palantir_turned(rect_min + v.pos, rect_min + rect_size * 0.5, shape.inradius_rotation.y));
    return out;
}

// The image within its decal, faded at its template's edge as a quad's is, and cut by its rounded
// clips.
@fragment
fn fs_shaped(in: ShapedOut) -> @location(0) vec4<f32> {
    let e = max(in.decal.xy - in.local, in.local - in.decal.zw);
    let half_decal = 0.5 * (in.decal.zw - in.decal.xy);
    return image_paint(in.uv, in.uv_rect, in.flags, in.tint)
        * palantir_shape_coverage(e.x, half_decal.x) * palantir_shape_coverage(e.y, half_decal.y)
        * palantir_template_coverage(in.region, in.edge_coords, in.ring_r, in.inradius)
        * palantir_clip_coverage(palantir_frag_px(in.clip), in.chain);
}
