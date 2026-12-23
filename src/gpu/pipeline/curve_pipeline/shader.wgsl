// Native parametric stroke pipeline (cubic beziers, circular arcs, polyline segments and join
// billboards). One `draw_indexed(96, instance_count)` per scissor group; each instance describes
// a sub-range of one stroke. A static index buffer builds 16 quads from 34 cross-section
// vertices, with no per-instance CPU tessellation.
//
// Basis kinds. `kind` selects how the geometry lanes are read: KIND_CUBIC evaluates the `p0..p3`
// cubic; KIND_ARC evaluates `p0 + p1.x * (cos θ, sin θ)` with `θ = mix(p2.x, p2.y, t)`, an exact
// circle; KIND_SEGMENT is a straight segment `p0 → p3` whose joint ends are butt-faced and
// fragment-clipped at the composer-supplied bisector planes in `p1`/`p2`; KIND_JOIN_* expand to
// one billboard quad and fill the wedge between two segment end faces per fragment. The tags are
// `CurveKind`'s, substituted by `ShaderBody`.
//
// Polyline joint model ("clip partition"). Adjacent segment strips are rectangles that stop at
// their own perpendicular end face through the joint point P; their concave overlap is resolved
// by clipping each strip at the angle bisector of the two centerlines, the exact locus where
// both strips' lateral coverage is equal, so the seam is invisible and every fragment is covered
// once (no double blend on translucent strokes). The convex wedge between the two faces is
// filled by a join instance whose per-fragment metric is exact: radial distance from P (Round),
// radial ∧ bevel half-plane (Bevel), or max of the two centerline distances (Miter; sharp
// joints are downgraded to Bevel composer-side at the shared MITER_LIMIT). On a face plane the
// radial distance from P equals the strip's lateral distance, so seams carry identical coverage
// on both sides.
//
// `SEGMENTS_PER_INSTANCE` is the const of the same name in
// `renderer/render_buffer/curve_instance.rs`: the composer derives the adaptive sub-instance
// count assuming the shader subdivides each instance into exactly this many chords.
//
// Caps. `caps` holds the stroke's one cap in its `CAP_MASK` bits, and `CAP_AT_START` /
// `CAP_AT_END` name the ends of this instance that are a stroke's ends (`CurveCaps`): the whole
// curve's, or a dash's. An instance shifts the outermost vertices of each such end by `half_w`
// along the tangent for non-Butt caps; interior sub-instances don't extend. `cap_t` (signed
// tangential distance past the endpoint) rides as a varying: the fragment uses it for the
// round-cap SDF; butt never extends; square keeps full coverage in the extension zone.
//
// Shader contract: straight-alpha linear in, premultiplied linear out, as
// mesh_pipeline/shader.wgsl and quad_pipeline/quad.wgsl. The pipeline uses
// PREMULTIPLIED_ALPHA_BLENDING.

// A ramp fill reads the gradient LUT (`gradient_lut.wgsl`); the curve's `t` is already in [0, 1],
// so a ramp has no spread.

const SEGMENTS_PER_INSTANCE: u32 = /*{SEGMENTS_PER_INSTANCE}*/;
const INVERSE_SEGMENT_COUNT: f32 = 1.0 / f32(SEGMENTS_PER_INSTANCE);

// Pinned against `shape::stroke_bounds::MITER_LIMIT`; the composer downgrades sharper miters to
// bevel, so this only bounds the miter billboard extent.
const MITER_LIMIT: f32 = /*{MITER_LIMIT}*/;

const CAP_MASK: u32 = /*{CAP_MASK}*/;
const CAP_AT_START: u32 = /*{CAP_AT_START}*/;
const CAP_AT_END: u32 = /*{CAP_AT_END}*/;
// `Square` is what a cap that is neither Butt nor Round means, so it has no constant.
const CAP_BUTT: u32 = /*{CAP_BUTT}*/;
const CAP_ROUND: u32 = /*{CAP_ROUND}*/;

// `Cubic` is the basis `stroke_pos_tan` falls through to.
const KIND_ARC: u32 = /*{KIND_ARC}*/;
const KIND_SEGMENT: u32 = /*{KIND_SEGMENT}*/;
const KIND_JOIN_ROUND: u32 = /*{KIND_JOIN_ROUND}*/;
const KIND_JOIN_BEVEL: u32 = /*{KIND_JOIN_BEVEL}*/;
const KIND_JOIN_MITER: u32 = /*{KIND_JOIN_MITER}*/;

// Solid is the fill this falls through to, so only the ramp tag is pinned.
const PALANTIR_FILL_TAG_MASK: u32 = /*{FILL_TAG_MASK}*/;
const PALANTIR_FILL_RAMP: u32 = /*{FILL_RAMP}*/;

// `VsOut.flags` bits: the per-instance predicates the fragment branches on, packed once in `vs`.
// The join looks are their own bits, so the fragment never depends on the join kinds being
// numbered consecutively.
const FLAG_ROUND_CAP: u32 = 1u;
const FLAG_RAMP_FILL: u32 = 2u;
const FLAG_CLIP: u32 = 4u;
const FLAG_JOIN: u32 = 8u;
const FLAG_JOIN_BEVEL: u32 = 16u;
const FLAG_JOIN_MITER: u32 = 32u;

struct VsIn {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) p2: vec2<f32>,
    @location(3) p3: vec2<f32>,
    // `(t0, t1)`: the sub-range of the parent curve this instance covers.
    @location(4) t_range: vec2<f32>,
    @location(5) width: f32,
    @location(6) color0: vec4<f32>,
    @location(7) color1: vec4<f32>,
    @location(8) caps: u32,
    @location(9) fill_kind: u32,
    @location(10) fill_lut_row: u32,
    // One of the KIND_* constants.
    @location(11) kind: u32,
    // The rounded clips that cut the stroke (`ClipChain`).
    @location(12) chain: u32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    // Signed perpendicular offset across the strip in physical px; the fragment uses |offset|.
    @location(0) offset: f32,
    // Signed tangential distance past the nearest endpoint: positive in the cap zone, negative
    // into the cap segment's body (so the lerp zeroes at the endpoint cross-section), 0 elsewhere.
    @location(1) cap_t: f32,
    // Half the stroke's own width, physical px, for `band_coverage`; the strip reaches
    // `PALANTIR_AA_HALF_WIDTH` past it.
    @location(2) @interpolate(flat) core_half: f32,
    // Stroke color, premultiplied, lerped `color0 → color1` along `t`. Multiplies the ramp sample
    // under `FLAG_RAMP_FILL`, once both are straight.
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) flags: u32,
    // Gradient row; ignored without `FLAG_RAMP_FILL`. Carried as the row, not a resolved `v`,
    // because `v` needs the atlas height, which only the fragment stage can query.
    @location(5) @interpolate(flat) lut_row: u32,
    // Curve parameter `t` ∈ [0, 1] for LUT sampling; constant along a cross-section.
    @location(6) curve_t: f32,
    // Fragment position in physical px, for the per-fragment clip and join metrics.
    @location(7) pos_physical: vec2<f32>,
    // FLAG_CLIP: two keep-half-plane normals `(n0, n1)`, pre-oriented so "keep" is
    // `dot(pos_physical - anchor, n) <= 0`; zero normal = pass.
    // FLAG_JOIN: `(-d_a, d_b)`, the face planes of the two segments (d_a into the joint, d_b out
    // of it), same convention.
    @location(8) @interpolate(flat) plane_normals: vec4<f32>,
    // FLAG_CLIP: the two plane anchors `(a0, a1)` (segment endpoints).
    // FLAG_JOIN: the joint point `P` in both halves.
    @location(9) @interpolate(flat) plane_anchors: vec4<f32>,
    @location(10) @interpolate(flat) chain: u32,
};

struct PosTan { pos: vec2<f32>, tan: vec2<f32> };

fn perp(v: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(-v.y, v.x);
}

fn perp_dot(a: vec2<f32>, b: vec2<f32>) -> f32 {
    return a.x * b.y - a.y * b.x;
}

// Fused cubic position + tangent at `t`. Shares `u*u`, `u*t`, `t*t` by hand, as CSE isn't
// guaranteed through the WGSL→SPIR-V→native chain.
fn cubic_pos_tan(p0: vec2<f32>, p1: vec2<f32>, p2: vec2<f32>, p3: vec2<f32>, t: f32) -> PosTan {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let ut = u * t;
    var out: PosTan;
    out.pos = (uu * u) * p0
            + (3.0 * uu * t) * p1
            + (3.0 * u * tt) * p2
            + (tt * t) * p3;
    out.tan = (3.0 * uu) * (p1 - p0)
            + (6.0 * ut) * (p2 - p1)
            + (3.0 * tt) * (p3 - p2);
    // Where the first derivative vanishes, at a cusp or an end whose handle has no length, the
    // curve leaves `t` along the second (`bend`, a sixth of it) and arrives there against it: the
    // way it leaves in its first half, as from its start, and arrives in its second, as at its end.
    // Then the chord p0→p3, exact where three control points meet; a fully degenerate curve
    // projects along +x.
    if (dot(out.tan, out.tan) < 1.0e-8) {
        let bend = u * (p2 - 2.0 * p1 + p0) + t * (p3 - 2.0 * p2 + p1);
        out.tan = select(-bend, bend, t < 0.5);
    }
    if (dot(out.tan, out.tan) < 1.0e-8) {
        let chord = p3 - p0;
        out.tan = select(vec2<f32>(1.0, 0.0), chord, dot(chord, chord) >= 1.0e-8);
    }
    return out;
}

// Circular-arc position + tangent at `t`. Lanes: p0 = center, p1.x = radius, p2 = (a0, a1). The
// tangent's *sign* must follow the sweep direction so cap extension points outward at both ends.
// `select` instead of `sign()`: a degenerate a0 == a1 must not zero the tangent.
fn arc_pos_tan(center: vec2<f32>, radius: f32, a0: f32, a1: f32, t: f32) -> PosTan {
    let angle = mix(a0, a1, t);
    let cos_sin = vec2<f32>(cos(angle), sin(angle));
    var out: PosTan;
    out.pos = center + radius * cos_sin;
    let dir = select(-1.0, 1.0, a1 >= a0);
    out.tan = dir * vec2<f32>(-cos_sin.y, cos_sin.x);
    return out;
}

// Evaluates the instance's basis at `t`. Join kinds never come through here (billboard path).
fn stroke_pos_tan(in: VsIn, t: f32) -> PosTan {
    if (in.kind == KIND_ARC) {
        return arc_pos_tan(in.p0, in.p1.x, in.p2.x, in.p2.y, t);
    }
    if (in.kind == KIND_SEGMENT) {
        var out: PosTan;
        out.pos = mix(in.p0, in.p3, t);
        out.tan = in.p3 - in.p0;
        return out;
    }
    return cubic_pos_tan(in.p0, in.p1, in.p2, in.p3, t);
}

@vertex
fn vs(in: VsIn, @builtin(vertex_index) vertex_idx: u32) -> VsOut {
    let section = vertex_idx / 2u;
    let side = select(-1.0, 1.0, (vertex_idx & 1u) != 0u);
    let core_half = max(in.width * 0.5, 0.0);
    let half_w = core_half + PALANTIR_AA_HALF_WIDTH;

    var out: VsOut;
    out.core_half = core_half;
    out.lut_row = in.fill_lut_row;
    out.offset = 0.0;
    out.cap_t = 0.0;
    out.curve_t = 0.0;
    out.plane_normals = vec4<f32>(0.0);
    out.plane_anchors = vec4<f32>(0.0);
    out.color = premultiply(in.color0.rgb, in.color0.a);
    var flags = select(0u, FLAG_RAMP_FILL, (in.fill_kind & PALANTIR_FILL_TAG_MASK) == PALANTIR_FILL_RAMP);
    var pos_physical: vec2<f32>;

    if (in.kind >= KIND_JOIN_ROUND) {
        // Join billboards: tile the strip's 16 quads across one billboard around P = p0. The
        // composer ships the face-plane normals pre-oriented in the neighbor lanes (`p1 = -d_a`,
        // `p2 = d_b`, both unit), passed straight to the clip varyings. The quad only has to
        // cover the wedge: `half_w` for round/bevel, the clamped miter extent for miter.
        let p = in.p0;
        var r_bbox = half_w + 1.0;
        if (in.kind == KIND_JOIN_MITER) {
            flags |= FLAG_JOIN_MITER;
            // p2 - p1 = d_a + d_b, whose length is 2·cos(half turn).
            let cos_half = 0.5 * length(in.p2 - in.p1);
            r_bbox = half_w * min(1.0 / max(cos_half, 1.0e-4), MITER_LIMIT) + 1.0;
        } else if (in.kind == KIND_JOIN_BEVEL) {
            flags |= FLAG_JOIN_BEVEL;
        }
        let section_t = f32(section) * INVERSE_SEGMENT_COUNT;
        pos_physical = p + vec2<f32>(mix(-r_bbox, r_bbox, section_t), side * r_bbox);
        out.plane_normals = vec4<f32>(in.p1, in.p2);
        out.plane_anchors = vec4<f32>(p, p);
        flags |= FLAG_CLIP | FLAG_JOIN;
    } else {
        let local_t = f32(section) * INVERSE_SEGMENT_COUNT;
        let t = mix(in.t_range.x, in.t_range.y, local_t);
        let point = stroke_pos_tan(in, t);
        let pos = point.pos;
        let tan_n = normalize(point.tan);
        let normal = perp(tan_n);

        let cap = in.caps & CAP_MASK;
        if (cap == CAP_ROUND) {
            flags |= FLAG_ROUND_CAP;
        }
        let extended = cap != CAP_BUTT;
        let has_start_cap = extended && (in.caps & CAP_AT_START) != 0u;
        let has_end_cap = extended && (in.caps & CAP_AT_END) != 0u;
        var cap_shift: f32 = 0.0;
        // `cap_t` must lerp to zero exactly at the endpoint cross-section, so a cap segment's
        // body edge carries -chord: -s is then exact across the fused cap+body quad.
        var cap_t: f32 = 0.0;
        if (has_start_cap) {
            if (section == 0u) {
                cap_shift = -half_w;
                cap_t = half_w;
            } else if (section == 1u) {
                let lead = stroke_pos_tan(in, in.t_range.x);
                cap_t = -distance(pos, lead.pos);
            }
        }
        if (has_end_cap) {
            if (section == SEGMENTS_PER_INSTANCE) {
                cap_shift = half_w;
                cap_t = half_w;
            } else if (section == SEGMENTS_PER_INSTANCE - 1u) {
                let trail = stroke_pos_tan(in, in.t_range.y);
                cap_t = -distance(pos, trail.pos);
            }
        }

        let offset = side * half_w;
        pos_physical = pos + normal * offset + tan_n * cap_shift;
        out.offset = offset;
        out.cap_t = cap_t;
        out.curve_t = t;
        // Premultiplied, so a fade to transparent keeps the stroke's own hue.
        out.color = mix(
            premultiply(in.color0.rgb, in.color0.a),
            premultiply(in.color1.rgb, in.color1.a),
            t,
        );

        if (in.kind == KIND_SEGMENT
            && (any(in.p1 != vec2<f32>(0.0)) || any(in.p2 != vec2<f32>(0.0)))) {
            // Bisector clip at joint ends. The composer ships the keep-plane normals in the
            // neighbor lanes (zero = cap end, no clip) as exact negations of the same sum for
            // adjacent segments, so the clip partitions their overlap bit-exactly.
            flags |= FLAG_CLIP;
            out.plane_normals = vec4<f32>(in.p1, in.p2);
            out.plane_anchors = vec4<f32>(in.p0, in.p3);
        }
    }

    out.flags = flags;
    out.pos_physical = pos_physical;
    out.clip = palantir_clip_from_px(pos_physical);
    out.chain = in.chain;
    return out;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    var coverage: f32;
    if ((in.flags & FLAG_JOIN) != 0u) {
        // Exact per-kind distance metric around P; the face-plane clip below restricts it to
        // the wedge.
        let d_a = -in.plane_normals.xy;
        let d_b = in.plane_normals.zw;
        let from_joint = in.pos_physical - in.plane_anchors.xy;
        var r = length(from_joint);
        if ((in.flags & FLAG_JOIN_MITER) != 0u) {
            // Miter: filled out to where either centerline distance reaches the stroke edge.
            r = max(abs(perp_dot(d_a, from_joint)), abs(perp_dot(d_b, from_joint)));
        }
        coverage = band_coverage(in.core_half, r);
        if ((in.flags & FLAG_JOIN_BEVEL) != 0u) {
            // Bevel: cut the round base at the line through the two strip core corners, at
            // distance `core·cos_half` from P along the convex bisector `s·normal_sum/len`, with
            // `cos_half = len/2`.
            let normal_sum = perp(d_a) + perp(d_b);
            let len = length(normal_sum);
            let s = select(1.0, -1.0, perp_dot(d_a, d_b) > 0.0);
            let d_bevel = s * dot(from_joint, normal_sum) / len
                - in.core_half * (0.5 * len);
            coverage = min(coverage, palantir_edge_coverage(d_bevel));
        }
    } else {
        // Body (cap_t == 0) and Square cap (cap_t > 0) use the cross-strip distance; a Round cap
        // swaps in the distance to the endpoint. cap_t > 0 is the projected cap zone, which Butt
        // never sees as it doesn't extend.
        var r = abs(in.offset);
        if (in.cap_t > 0.0 && (in.flags & FLAG_ROUND_CAP) != 0u) {
            r = length(vec2<f32>(in.cap_t, r));
        }
        coverage = band_coverage(in.core_half, r);
    }
    if ((in.flags & FLAG_CLIP) != 0u) {
        // Keep-half-plane tests (bisector clip for segments, face planes for joins). Hard cut:
        // the planes partition fragments between primitives exactly and both sides carry
        // identical coverage at the seam, so no AA is needed.
        let s0 = dot(in.pos_physical - in.plane_anchors.xy, in.plane_normals.xy);
        let s1 = dot(in.pos_physical - in.plane_anchors.zw, in.plane_normals.zw);
        if (max(s0, s1) > 0.0) {
            coverage = 0.0;
        }
    }
    var rgba = palantir_unpremultiply(in.color);
    if ((in.flags & FLAG_RAMP_FILL) != 0u) {
        // The stroke color multiplies the sample per channel, as a mesh tint does. See
        // `GpuFill::curve`.
        rgba = palantir_gradient_lut(in.curve_t, in.lut_row) * rgba;
    }
    let a = rgba.a * coverage * palantir_clip_coverage(palantir_frag_px(in.clip), in.chain);
    return premultiply(rgba.rgb, a);
}
