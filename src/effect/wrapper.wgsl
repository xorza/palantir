
// Palantir's stages around `effect`. Every name here carries the `palantir_` prefix, which an
// effect's own text leaves to palantir.

// Every instance's parameters as 32-bit words; an instance reads from its own offset.
@group(/*{WORDS_GROUP}*/) @binding(0) var<storage, read> palantir_words: array<u32>;

// `EffectInstance::flags`'s bit for a material's box.
const PALANTIR_MATERIAL: u32 = /*{MATERIAL}*/;

// The shape form the pipeline draws (`ShapeForm`), pinned as a constant so the template's vertex
// decode folds its corner count: a triangle, three of the instance's points, or a box.
override PALANTIR_TRIANGLE: bool;

// Whether the pipeline draws a halo (`TemplateCover::Rim`), pinned as a constant: the template's
// rings and bands alone, out to the instance's reach, under the shape's outside coverage.
override PALANTIR_HALO: bool;

// One instance past its shape (`PalantirShapeIn`): its clock (`time`, `opacity`, `scale`), the
// word its parameters start at, a backdrop effect's backdrop, its flags, a material box's border
// width, and a halo's reach.
struct PalantirInstance {
    @location(6) clock: vec3<f32>,
    @location(7) params: u32,
    @location(8) backdrop_idx: u32,
    @location(9) flags: u32,
    @location(10) border_width: f32,
    @location(11) reach: f32,
}

struct PalantirVarying {
    @builtin(position) clip: vec4<f32>,
    // The shape's rect and radii, and its clock with its turn about the rect's center in `w`.
    @location(0) @interpolate(flat) rect: vec4<f32>,
    @location(1) @interpolate(flat) corners: vec4<f32>,
    @location(2) @interpolate(flat) clock: vec4<f32>,
    @location(3) @interpolate(flat) params: u32,
    @location(4) @interpolate(flat) backdrop_idx: u32,
    @location(5) @interpolate(flat) flags: u32,
    // The template region, distance and ring (`palantir_template_vertex`).
    @location(6) @interpolate(flat) region: u32,
    @location(7) edge_coords: vec2<f32>,
    @location(8) @interpolate(flat) ring_r: f32,
    @location(9) @interpolate(flat) chain: u32,
    // How deep the shape's deepest point lies inside every edge.
    @location(10) @interpolate(flat) inradius: f32,
}

struct PalantirOut {
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) under: vec4<f32>,
}

// The shape's template (`palantir_template_vertex`) as a quad's is drawn: a ring per corner, a
// band per edge and an interior, reaching the antialiasing reach past the shape.
@vertex
fn palantir_vs(@builtin(vertex_index) vertex_idx: u32, shape: PalantirShapeIn, instance: PalantirInstance) -> PalantirVarying {
    let pos = shape.rect.xy;
    let size = shape.rect.zw;
    let rotation = shape.inradius_rotation.y;
    let s = palantir_shape_of(shape, select(4u, 3u, PALANTIR_TRIANGLE));
    // A halo's outer chain lies its reach past the shape, a whole template's the antialiasing
    // reach.
    var outlines = palantir_fill_outlines(s, instance.border_width);
    if (PALANTIR_HALO) {
        outlines.reach = instance.reach;
    }
    let t = palantir_template_vertex(outlines, vertex_idx);
    return PalantirVarying(
        palantir_clip_from_px(palantir_turned(pos + t.pos, pos + size * 0.5, rotation)),
        shape.rect,
        shape.radius,
        vec4<f32>(instance.clock, rotation),
        instance.params,
        instance.backdrop_idx,
        instance.flags,
        t.region,
        t.edge_coords,
        t.ring_r,
        shape.chain,
        s.inradius,
    );
}

/*{PARAMS}*/
// The fragment's position in the shape's own frame, from its rect's top-left in physical px: the
// surface pixel turned back about the rect's center, exact where the shape is not turned, so a
// read of `effect_backdrop` at its own position reads the pixel it covers.
fn palantir_local(clip: vec4<f32>, rect: vec4<f32>, rotation: f32) -> vec2<f32> {
    return palantir_turned(palantir_frag_px(clip), rect.xy + rect.zw * 0.5, -rotation) - rect.xy;
}

// One stage for every draw of the effect: its color and what it keeps of what is under it, over
// its shape by the template's distance; for a material's box, palantir's material around what it
// shows.
@fragment
fn palantir_fs(v: PalantirVarying) -> PalantirOut {
    let local = palantir_local(v.clip, v.rect, v.clock.w);
    let scale = v.clock.z;
    // A triangle's corners are no rect's: its effect reads none.
    let corners = select(v.corners, vec4<f32>(0.0), PALANTIR_TRIANGLE);
    let input = EffectInput(local / scale, v.rect.zw / scale, corners / scale, v.clock.x, scale);
    /*{BACKDROP_SET}*/let out = /*{CALL}*/;
    /*{MATERIAL_BRANCH}*/var shape = palantir_template_coverage(v.region, v.edge_coords, v.ring_r, v.inradius);
    if (PALANTIR_HALO) {
        // What lies outside the shape, on the rings and bands a halo draws alone.
        shape = 1.0 - shape;
    }
    let coverage = v.clock.y * shape * palantir_clip_coverage(palantir_frag_px(v.clip), v.chain);
    return PalantirOut(out.color * coverage, vec4<f32>(1.0) - coverage * (vec4<f32>(1.0) - out.under));
}
