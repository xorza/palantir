// Native parametric stroke pipeline (cubic beziers, circular arcs, polyline segments and join
// billboards). One `draw_indexed(96, instance_count)` per scissor group; each instance describes
// a sub-range of one stroke. A static index buffer builds 16 quads from 34 cross-section
// vertices, with no per-instance CPU tessellation.
//
// Basis kinds. `kind` selects how the geometry lanes are read: KIND_CUBIC evaluates the `p0..p3`
// cubic; KIND_ARC evaluates `p0 + p1.x * (cos θ, sin θ)` with `θ = mix(p2.x, p2.y, t)`, an exact
// circle; KIND_SEGMENT is a straight segment `p0 → p3` with the directions of the segments it joins
// in `p1`/`p2` and its own in `t_range`; KIND_JOIN_* expand to one billboard quad and fill the
// wedge between two segment end faces per fragment. The tags are `CurveKind`'s, substituted by
// `ShaderBody`.
//
// Polyline joint model. The two strips and the join of a joint P tile the plane, by tests at the
// pixel center: with `a` the pixel's distance from P along the direction into it and `b` along the
// direction out, the strip into P keeps `a ≤ 0` and `a + b ≤ 0`, the strip out of it `b > 0` and
// `a + b > 0`, and the join `a > 0` and `b ≤ 0`. All three take `a` and `b` from the same f32
// lanes, so a pixel is in exactly one region and a translucent stroke never blends twice. The
// plane `a + b = 0` is the angle bisector, the exact locus where both strips' lateral coverage is
// equal, and on a face the distance from P equals the strip's lateral distance, so coverage is
// continuous across each seam. A strip is drawn `JOINT_OVERDRAW` past its joint, so these tests
// decide its last pixels and not the rasterizer. The join's per-fragment metric is exact: radial
// distance from P (Round), radial ∧ bevel half-plane (Bevel), or max of the two centerline
// distances (Miter; sharp joints are downgraded to Bevel composer-side at the shared MITER_LIMIT).
//
// `SEGMENTS_PER_INSTANCE` is the const of the same name in
// `renderer/render_buffer/curve_instance.rs`: the composer derives the adaptive sub-instance
// count assuming the shader subdivides each instance into exactly this many chords.
//
// Ends. `caps` holds the stroke's one cap in its `CAP_MASK` bits, and `CAP_AT_START` /
// `CAP_AT_END` name the ends of this instance that are a stroke's ends (`CurveCaps`): the whole
// curve's, or a dash's. The outermost cross-section of each such end moves out along the tangent
// by the cap's reach and the antialiasing's, and `ends` carries the signed distance past each end.
// A butt or square end covers the pixel's share of the stroke's length as its sides cover their
// share of its width; a round end takes the distance from the endpoint.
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

// How far past its joint a segment's strip is drawn, px: more than the rounding of a position.
const JOINT_OVERDRAW: f32 = 1.0;

// `VsOut.ends` for an end this instance does not have: past any reach, so it cuts nothing.
const NO_END: f32 = -1.0e4;

// `VsOut.flags` bits: the per-instance predicates the fragment branches on, packed once in `vs`.
// The join looks are their own bits, so the fragment never depends on the join kinds being
// numbered consecutively.
const FLAG_ROUND_CAP: u32 = 1u;
const FLAG_RAMP_FILL: u32 = 2u;
const FLAG_JOINT_START: u32 = 4u;
const FLAG_JOINT_END: u32 = 8u;
const FLAG_JOIN: u32 = 16u;
const FLAG_JOIN_BEVEL: u32 = 32u;
const FLAG_JOIN_MITER: u32 = 64u;

struct VsIn {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) p2: vec2<f32>,
    @location(3) p3: vec2<f32>,
    // `(t0, t1)`: the sub-range of the parent curve this instance covers. KIND_SEGMENT: the
    // segment's unit direction, its range being all of it.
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
    // The signed distance past the stroke's start and past its end, along the tangent and negative
    // inside; `NO_END` for an end this instance does not have.
    @location(1) ends: vec2<f32>,
    // Half the stroke's own width, physical px; the strip reaches `PALANTIR_AA_HALF_WIDTH` past it.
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
    // How far the cap reaches past an end: 0 for butt, half the width for square and round.
    @location(7) @interpolate(flat) cap_reach: f32,
    // A segment's unit direction.
    @location(8) @interpolate(flat) dir: vec2<f32>,
    // A segment: the unit directions of the one before it and the one after it.
    // FLAG_JOIN: the directions into the joint and out of it.
    @location(9) @interpolate(flat) joined_dirs: vec4<f32>,
    // A segment: its two joints `(p0, p3)`. FLAG_JOIN: the joint in both halves.
    @location(10) @interpolate(flat) joints: vec4<f32>,
    @location(11) @interpolate(flat) chain: u32,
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

// The stroke's length from `pos`, its point at `t`, to its end at `end_t`: exact for an arc and a
// segment. A cubic's is its two chords through the middle, exact where the stroke is straight and
// never near zero for a loop that comes back to where it started, as the distance to the end is.
fn length_to_end(in: VsIn, t: f32, pos: vec2<f32>, end_t: f32) -> f32 {
    if (in.kind == KIND_ARC) {
        return in.p1.x * abs((in.p2.y - in.p2.x) * (end_t - t));
    }
    let end = stroke_pos_tan(in, end_t).pos;
    if (in.kind == KIND_SEGMENT) {
        return distance(pos, end);
    }
    let mid = stroke_pos_tan(in, 0.5 * (t + end_t)).pos;
    return distance(pos, mid) + distance(mid, end);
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
    out.ends = vec2<f32>(NO_END);
    out.curve_t = 0.0;
    out.cap_reach = 0.0;
    out.dir = vec2<f32>(0.0);
    out.joined_dirs = vec4<f32>(in.p1, in.p2);
    out.joints = vec4<f32>(in.p0, in.p3);
    out.color = premultiply(in.color0.rgb, in.color0.a);
    var flags = select(0u, FLAG_RAMP_FILL, (in.fill_kind & PALANTIR_FILL_TAG_MASK) == PALANTIR_FILL_RAMP);
    var pos_physical: vec2<f32>;

    if (in.kind >= KIND_JOIN_ROUND) {
        // Join billboards: tile the strip's 16 quads across one billboard around P = p0. The quad
        // only has to cover the wedge: `half_w` for round/bevel, the clamped miter extent for
        // miter.
        let p = in.p0;
        var r_bbox = half_w + 1.0;
        if (in.kind == KIND_JOIN_MITER) {
            flags |= FLAG_JOIN_MITER;
            // The sum of the two unit directions is 2·cos(half turn) long.
            let cos_half = 0.5 * length(in.p1 + in.p2);
            r_bbox = half_w * min(1.0 / max(cos_half, 1.0e-4), MITER_LIMIT) + 1.0;
        } else if (in.kind == KIND_JOIN_BEVEL) {
            flags |= FLAG_JOIN_BEVEL;
        }
        let section_t = f32(section) * INVERSE_SEGMENT_COUNT;
        pos_physical = p + vec2<f32>(mix(-r_bbox, r_bbox, section_t), side * r_bbox);
        out.joints = vec4<f32>(p, p);
        flags |= FLAG_JOIN;
    } else {
        let is_segment = in.kind == KIND_SEGMENT;
        let range = select(in.t_range, vec2<f32>(0.0, 1.0), is_segment);
        var t = mix(range.x, range.y, f32(section) * INVERSE_SEGMENT_COUNT);
        let point = stroke_pos_tan(in, t);
        let tan_n = normalize(point.tan);

        let cap = in.caps & CAP_MASK;
        if (cap == CAP_ROUND) {
            flags |= FLAG_ROUND_CAP;
        }
        let cap_reach = select(core_half, 0.0, cap == CAP_BUTT);
        let at_start = (in.caps & CAP_AT_START) != 0u;
        let at_end = (in.caps & CAP_AT_END) != 0u;
        // How far the outermost cross-sections move out along the tangent: over a stroke's end by
        // its cap and its ramp, and over a joint far enough that the fragment decides its pixels.
        let over_end = cap_reach + PALANTIR_AA_HALF_WIDTH;
        let over_joint = select(0.0, JOINT_OVERDRAW, is_segment);
        var shift = 0.0;
        if (section == 0u) {
            shift = -select(over_joint, over_end, at_start);
        } else if (section == SEGMENTS_PER_INSTANCE) {
            shift = select(over_joint, over_end, at_end);
        }
        if (at_start) {
            out.ends.x = -length_to_end(in, t, point.pos, range.x) - shift;
        }
        if (at_end) {
            out.ends.y = shift - length_to_end(in, t, point.pos, range.y);
        }
        if (is_segment) {
            out.dir = in.t_range;
            flags |= select(FLAG_JOINT_START, 0u, at_start) | select(FLAG_JOINT_END, 0u, at_end);
            // Past a joint the color runs on, so it is the joint's own at the joint.
            if ((section == 0u && !at_start) || (section == SEGMENTS_PER_INSTANCE && !at_end)) {
                t += shift / distance(in.p0, in.p3);
            }
        }

        let offset = side * half_w;
        pos_physical = point.pos + perp(tan_n) * offset + tan_n * shift;
        out.offset = offset;
        out.cap_reach = cap_reach;
        out.curve_t = t;
        // Premultiplied, so a fade to transparent keeps the stroke's own hue.
        out.color = mix(
            premultiply(in.color0.rgb, in.color0.a),
            premultiply(in.color1.rgb, in.color1.a),
            t,
        );
    }

    out.flags = flags;
    out.clip = palantir_clip_from_px(pos_physical);
    out.chain = in.chain;
    return out;
}

// Which piece of a joint covers the pixel `x` from it, with `d_a` the unit direction into the joint
// and `d_b` out of it: the regions are disjoint and cover the plane.
const PIECE_IN: u32 = 0u;
const PIECE_OUT: u32 = 1u;
const PIECE_JOIN: u32 = 2u;

fn in_joint_piece(x: vec2<f32>, d_a: vec2<f32>, d_b: vec2<f32>, piece: u32) -> bool {
    let a = dot(x, d_a);
    let b = dot(x, d_b);
    if (piece == PIECE_JOIN) {
        return a > 0.0 && b <= 0.0;
    }
    if (piece == PIECE_IN) {
        return a <= 0.0 && a + b <= 0.0;
    }
    // A line that turns straight back has no bisector: the strip out lies on the strip in, and
    // both paint.
    return b > 0.0 && (a + b > 0.0 || all(d_a + d_b == vec2<f32>(0.0)));
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let px = palantir_frag_px(in.clip);
    let d_a = in.joined_dirs.xy;
    let d_b = in.joined_dirs.zw;
    var coverage: f32;
    if ((in.flags & FLAG_JOIN) != 0u) {
        let from_joint = px - in.joints.xy;
        if (!in_joint_piece(from_joint, d_a, d_b, PIECE_JOIN)) {
            return vec4<f32>(0.0);
        }
        // Exact per-kind distance metric around P.
        var r = length(from_joint);
        if ((in.flags & FLAG_JOIN_MITER) != 0u) {
            // Miter: filled out to where either centerline distance reaches the stroke edge.
            r = max(abs(perp_dot(d_a, from_joint)), abs(perp_dot(d_b, from_joint)));
        }
        coverage = palantir_shape_coverage(r - in.core_half, in.core_half);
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
        if ((in.flags & FLAG_JOINT_START) != 0u
            && !in_joint_piece(px - in.joints.xy, d_a, in.dir, PIECE_OUT)) {
            return vec4<f32>(0.0);
        }
        if ((in.flags & FLAG_JOINT_END) != 0u
            && !in_joint_piece(px - in.joints.zw, in.dir, d_b, PIECE_IN)) {
            return vec4<f32>(0.0);
        }
        if ((in.flags & FLAG_ROUND_CAP) != 0u) {
            // The distance from the centerline, which ends at the endpoints.
            let r = length(vec2<f32>(max(max(in.ends.x, in.ends.y), 0.0), in.offset));
            coverage = palantir_shape_coverage(r - in.core_half, in.core_half);
        } else {
            // The share of the pixel's width in the stroke's times the share of its length: what
            // each end leaves of it, less the whole they count twice.
            let along = palantir_edge_coverage(in.ends.x - in.cap_reach)
                + palantir_edge_coverage(in.ends.y - in.cap_reach) - 1.0;
            coverage = palantir_shape_coverage(abs(in.offset) - in.core_half, in.core_half)
                * max(along, 0.0);
        }
    }
    var rgba = palantir_unpremultiply(in.color);
    if ((in.flags & FLAG_RAMP_FILL) != 0u) {
        // The stroke color multiplies the sample per channel, as a mesh tint does. See
        // `GpuFill::curve`.
        rgba = palantir_gradient_lut(in.curve_t, in.lut_row) * rgba;
    }
    let a = rgba.a * coverage * palantir_clip_coverage(px, in.chain);
    return premultiply(rgba.rgb, a);
}
