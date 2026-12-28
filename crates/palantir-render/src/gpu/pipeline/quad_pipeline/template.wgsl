// A box, a circle and a triangle drawn as the shape template (`shape_template.wgsl`) the vertex
// stage builds from the quad instance (`vs_template`), and its fragment (`fs_template`).

// What a template fragment reads (`vs_template`, `fs_template`), and nothing else: on an Apple
// GPU a fragment's cost follows the varyings its stage reads, so each form reads only its own.
struct TemplateOut {
    @builtin(position) clip: vec4<f32>,
    // The region the fragment's triangle lies in: `PALANTIR_REGION_INTERIOR`,
    // `PALANTIR_REGION_BAND` or `PALANTIR_REGION_RING`.
    @location(0) @interpolate(flat) region: u32,
    // A band's signed distance to its edge in `x`; a ring's position from its arc's center.
    @location(1) edge_coords: vec2<f32>,
    // A ring's arc radius.
    @location(2) @interpolate(flat) ring_r: f32,
    // The fill and the border's color, as the instance packs them: four f16 lanes two to a
    // `u32`, half the varyings of a `vec4<f32>`.
    @location(3) @interpolate(flat) fill_packed: vec2<u32>,
    @location(4) @interpolate(flat) border_color_packed: vec2<u32>,
    @location(5) @interpolate(flat) border_width: f32,
    // The quad's own frame, which a gradient reads.
    @location(6) local: vec2<f32>,
    @location(7) @interpolate(flat) fill_kind: u32,
    @location(8) @interpolate(flat) fill_lut_row: u32,
    @location(9) @interpolate(flat) fill_axis: vec4<f32>,
    @location(10) @interpolate(flat) inverse_size: vec2<f32>,
    @location(11) @interpolate(flat) chain: u32,
    // How deep the shape's deepest point lies inside it.
    @location(12) @interpolate(flat) inradius: f32,
};

// `vs` for a box, a circle or a triangle drawn as its template: the regions where the shape's
// distance has a closed form, so the fragment takes the fill alone inside, interpolates the
// distance across an edge's band, and measures one length across a corner's ring.
@vertex
fn vs_template(@builtin(vertex_index) vertex_idx: u32, shape: PalantirShapeIn, quad: QuadIn) -> TemplateOut {
    let q = quad_vertex(0u, shape, quad);
    let pos = shape.rect.xy;
    let size = shape.rect.zw;
    let rotation = shape.inradius_rotation.y;
    let s = palantir_shape_of(shape, select(4u, 3u, form_is_triangle()));
    let v = palantir_template_vertex(palantir_fill_outlines(s, quad.border_width), vertex_idx);
    var out: TemplateOut;
    out.region = v.region;
    out.edge_coords = v.edge_coords;
    out.ring_r = v.ring_r;
    out.fill_packed = quad.fill_packed;
    out.border_color_packed = quad.border_color_packed;
    out.border_width = q.border_width;
    out.local = v.pos;
    out.fill_kind = q.fill_kind;
    out.fill_lut_row = q.fill_lut_row;
    out.fill_axis = q.fill_axis;
    out.inverse_size = q.inverse_size;
    out.chain = shape.chain;
    out.inradius = s.inradius;
    out.clip = palantir_clip_from_px(palantir_turned(pos + v.pos, pos + size * 0.5, rotation));
    // A transparent solid fill paints nothing inside its border, so its interior collapses to
    // one point, a triangle of no area that the rasterizer drops before it reaches a tile.
    if (v.region == PALANTIR_REGION_INTERIOR && FILL_BRUSH != FILL_BRUSH_GRADIENT
        && fill_is_transparent(quad.fill_packed)) {
        out.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return out;
}

// Whether the packed straight-alpha fill's alpha, the high half of its second word, is zero of
// either sign, so the fill adds nothing over what is behind.
fn fill_is_transparent(fill_packed: vec2<u32>) -> bool {
    return (fill_packed.y & 0x7fff0000u) == 0u;
}

// A template fragment: what `template_color` draws, cut by the quad's rounded clips.
@fragment
fn fs_template(in: TemplateOut) -> @location(0) vec4<f32> {
    return template_color(in) * palantir_clip_coverage(palantir_frag_px(in.clip), in.chain);
}

// The quad's paint under its border over its template, composited as the reference's are.
fn template_color(in: TemplateOut) -> vec4<f32> {
    let fill = quad_paint(
        unpack_f16x4(in.fill_packed),
        in.local * in.inverse_size,
        in.fill_kind,
        in.fill_axis,
        in.fill_lut_row,
    );
    let border_color = unpack_f16x4(in.border_color_packed);
    return palantir_template_fill(
        in.region,
        in.edge_coords,
        in.ring_r,
        in.inradius,
        fill,
        border_color,
        in.border_width,
    );
}

// The interior of a large opaque solid box (`QuadDraw::Core`): of the varyings it reads the fill
// alone, as nothing cuts it and no edge reaches it.
@fragment
fn fs_core(@location(3) @interpolate(flat) fill_packed: vec2<u32>) -> @location(0) vec4<f32> {
    let fill = unpack_f16x4(fill_packed);
    return palantir_template_fill(
        PALANTIR_REGION_INTERIOR, vec2<f32>(), 0.0, 0.0, fill, vec4<f32>(), 0.0,
    );
}
