// The template a closed shape's vertex stage builds, the same for every pipeline that draws one:
// per corner a ring, per edge a band, and an interior fan (`palantir_template_vertex`), drawn
// indexed (`shape_template::TemplateIdxs`). Every includer's instance opens with the shape
// (`ShapeHeader`); its fragment stage reads `ANTIALIAS` and `COMPOSITE`.

const PALANTIR_REGION_INTERIOR: u32 = 0u;
const PALANTIR_REGION_BAND: u32 = 1u;
const PALANTIR_REGION_RING: u32 = 2u;

const PALANTIR_ARC_SEGMENTS: u32 = /*{ARC_SEGMENTS}*/;

// The kinds of a template's points, each one vertex of the indexed template, so triangles that
// share it share its arithmetic: `palantir_outer_point`, `palantir_inner_point` and
// `palantir_corner_deep`.
const PALANTIR_POINT_OUTER: u32 = 0u;
const PALANTIR_POINT_INNER: u32 = 1u;
const PALANTIR_POINT_DEEP: u32 = 2u;

// A shape as its template reads it: a convex polygon of `n` corners, 3 or 4, in the quad's own
// frame, as the CPU describes it (`ShapeHeader::points`): sharp points clockwise on screen, a
// radius at each, and its inradius, the deepest any point lies inside it. Corner `i` is an
// arc of radius `r` about `c`, swept from `normal_a`, the outward normal of the edge before it, to
// `normal_b`, the normal of the edge from corner `i` to corner `i + 1`; a sharp corner has radius
// 0. Every kind of shape takes the one path: each corner is worked out on its own from the
// instance, with no array a vertex indexes, which the Apple compiler spilled to memory.
struct PalantirShape {
    n: u32,
    p0: vec2<f32>,
    p1: vec2<f32>,
    p2: vec2<f32>,
    p3: vec2<f32>,
    radius: vec4<f32>,
    inradius: f32,
};

// The shape every template instance opens with (`ShapeHeader`, `shape_template::HEADER_ATTRS`): its
// rect `(min, size)`, sharp points from `min` two to a lane, a radius at each, the inradius beside
// the turn about the rect's center in radians, and the rounded clips that cut it (`ClipChain`).
struct PalantirShapeIn {
    @location(0) rect: vec4<f32>,
    @location(1) points01: vec4<f32>,
    @location(2) points23: vec4<f32>,
    @location(3) radius: vec4<f32>,
    @location(4) inradius_rotation: vec2<f32>,
    @location(5) chain: u32,
};

fn palantir_shape_of(shape: PalantirShapeIn, n: u32) -> PalantirShape {
    var s: PalantirShape;
    s.n = n;
    s.p0 = shape.points01.xy;
    s.p1 = shape.points01.zw;
    s.p2 = shape.points23.xy;
    s.p3 = shape.points23.zw;
    s.radius = shape.radius;
    s.inradius = shape.inradius_rotation.x;
    return s;
}

struct PalantirCorner {
    c: vec2<f32>,
    r: f32,
    normal_a: vec2<f32>,
    normal_b: vec2<f32>,
};

fn palantir_shape_point(s: PalantirShape, i: u32) -> vec2<f32> {
    return select(select(s.p3, s.p2, i == 2u), select(s.p1, s.p0, i == 0u), i < 2u);
}

// The outward normal of edge `e`, from point `e` to point `e + 1`: clockwise on screen, its
// direction turned a quarter to the left of the pixel grid's y-down frame.
fn palantir_edge_normal(s: PalantirShape, e: u32) -> vec2<f32> {
    let d = palantir_shape_point(s, (e + 1u) % s.n) - palantir_shape_point(s, e);
    return vec2<f32>(d.y, -d.x) / length(d);
}

fn palantir_shape_radius(s: PalantirShape, i: u32) -> f32 {
    return select(select(s.radius.w, s.radius.z, i == 2u), select(s.radius.y, s.radius.x, i == 0u), i < 2u);
}

// Corner `i` of `s`: its arc's center lies its radius inside both edges' lines, along the
// bisector of their normals.
fn palantir_shape_corner(s: PalantirShape, i: u32) -> PalantirCorner {
    var k: PalantirCorner;
    k.normal_a = palantir_edge_normal(s, (i + s.n - 1u) % s.n);
    k.normal_b = palantir_edge_normal(s, i);
    k.r = palantir_shape_radius(s, i);
    k.c = palantir_shape_point(s, i) - k.r * (k.normal_a + k.normal_b) / (1.0 + dot(k.normal_a, k.normal_b));
    return k;
}

// Whether, `depth` inside `s`, the arc of corner `i` runs past the edge across its neighbor `j`: a
// box's radius may pass half a side, so an arc may end at a neighbor too sharp to be `depth` deep.
// A triangle's corners are of one radius, so there none does. The edge ends at `j`'s deep point,
// `depth` from `j`'s other side, or further in by the sagitta of the arc of `o`, across `s`, where
// that one runs past the side.
//
// The ring then ends on the line from the sharp corner to its deep point, where the points as near
// to the arc as to the edge lie on a parabola: a pixel between the two takes the arc's distance,
// which shows at the inner tip of a border about half as wide as the shape is deep, and nowhere
// else. Refused: the edge's distance in the ring's fragment too, whose lanes every quad's fragment
// would carry.
fn palantir_arc_meets(s: PalantirShape, i: u32, j: u32, depth: f32) -> bool {
    let r = palantir_shape_radius(s, i);
    if (s.n != 4u || r <= depth || palantir_shape_radius(s, j) >= depth) {
        return false;
    }
    let o = (i + 2u) % 4u;
    let at = palantir_shape_point(s, j);
    let ro = palantir_shape_radius(s, o) - depth;
    let past = ro + 2.0 * depth - distance(palantir_shape_point(s, o), at);
    let sagitta = select(0.0, ro - sqrt(max(ro * ro - past * past, 0.0)), ro > 0.0 && past > 0.0);
    return r + depth + sagitta > distance(palantir_shape_point(s, i), at);
}

// The deep point of corner `j`, which is not `depth` deep: where the lines `depth` inside its two
// edges meet, or, where a neighbor's arc runs past one (`palantir_arc_meets`), that arc `depth` in
// instead of the line. `depth` is at most the inradius, past which the two do not meet.
fn palantir_corner_deep(s: PalantirShape, j: u32, depth: f32) -> vec2<f32> {
    let k = palantir_shape_corner(s, j);
    let at = k.c + (k.r - depth) * (k.normal_a + k.normal_b) / (1.0 + dot(k.normal_a, k.normal_b));
    let a = (j + s.n - 1u) % s.n;
    let b = (j + 1u) % s.n;
    let meets_a = palantir_arc_meets(s, a, j, depth);
    let meets_b = palantir_arc_meets(s, b, j, depth);
    if (!meets_a && !meets_b) {
        return at;
    }
    let from_a = palantir_shape_corner(s, a);
    let from_b = palantir_shape_corner(s, b);
    let ra = from_a.r - depth;
    let rb = from_b.r - depth;
    if (meets_a && meets_b) {
        // Of the two points the arcs share, the one toward `j`.
        let between = from_b.c - from_a.c;
        let d = length(between);
        let along = between / d;
        let to_chord = 0.5 * (d + (ra * ra - rb * rb) / d);
        let across = vec2<f32>(-along.y, along.x);
        let half_chord = sqrt(max(ra * ra - to_chord * to_chord, 0.0));
        return from_a.c + to_chord * along
            + select(-half_chord, half_chord, dot(at - from_a.c, across) > 0.0) * across;
    }
    // The arc lies its sagitta inside the line at `at`, `half_chord` along the edge from where the
    // two touch.
    let r = select(rb, ra, meets_a);
    let c = select(from_b.c, from_a.c, meets_a);
    let normal = select(k.normal_b, k.normal_a, meets_a);
    let toward = at - c;
    let half_chord = toward - dot(toward, normal) * normal;
    return at - (r - sqrt(max(r * r - dot(half_chord, half_chord), 0.0))) * normal;
}

// An end of corner `i`'s inner chain, on the edge to its neighbor `j`, whose normal is `normal`:
// where its arc `depth` in, or its center where it is not that deep, touches the edge's line, or
// the neighbor's deep point where the arc runs past it.
fn palantir_inner_end(s: PalantirShape, i: u32, j: u32, k: PalantirCorner, normal: vec2<f32>, depth: f32) -> vec2<f32> {
    if (palantir_arc_meets(s, i, j, depth)) {
        return palantir_corner_deep(s, j, depth);
    }
    return k.c + max(k.r - depth, 0.0) * normal;
}

// Point `j` in `0..=PALANTIR_ARC_SEGMENTS` of the inner chain of corner `i`, `k`: its two ends, and
// between them the point of the arc halfway along what the ends leave of it.
fn palantir_inner_point(s: PalantirShape, i: u32, k: PalantirCorner, j: u32, depth: f32) -> vec2<f32> {
    let before = (i + s.n - 1u) % s.n;
    let after = (i + 1u) % s.n;
    if (j == 0u) {
        return palantir_inner_end(s, i, before, k, k.normal_a, depth);
    }
    if (j == PALANTIR_ARC_SEGMENTS) {
        return palantir_inner_end(s, i, after, k, k.normal_b, depth);
    }
    let r = max(k.r - depth, 0.0);
    var halfway = k.normal_a + k.normal_b;
    if (palantir_arc_meets(s, i, before, depth) || palantir_arc_meets(s, i, after, depth)) {
        halfway = palantir_inner_end(s, i, before, k, k.normal_a, depth)
            + palantir_inner_end(s, i, after, k, k.normal_b, depth) - 2.0 * k.c;
    }
    return k.c + r * normalize(halfway);
}

// Point `j` in `0..=PALANTIR_ARC_SEGMENTS + 1` of the outer chain of corner `k`, `reach` past its
// arc: the ends lie on the two normals, and between them the vertices of the polygon that
// circumscribes the arc.
//
// The arc's directions are sums of unit vectors, normalized: `h` halves the sweep from `normal_a`
// to `normal_b`, and `normal_a + h` and `h + normal_b` halve each half, `2 cos(sweep / 4)` long, so
// the circumscribing vertex `reach / cos(sweep / 4)` out along one is that sum times `2 reach /
// |sum|²`. No trigonometry, which V3D runs as long polynomials in each vertex; `wgsl::ARC_SEGMENTS`
// is 2 for these forms.
fn palantir_outer_point(k: PalantirCorner, j: u32, reach: f32) -> vec2<f32> {
    let r = k.r + reach;
    if (j == 0u) {
        return k.c + r * k.normal_a;
    }
    if (j == PALANTIR_ARC_SEGMENTS + 1u) {
        return k.c + r * k.normal_b;
    }
    let h = normalize(k.normal_a + k.normal_b);
    let sum = select(h + k.normal_b, k.normal_a + h, j == 1u);
    return k.c + (2.0 * r / dot(sum, sum)) * sum;
}

// The two outlines a template lies between: its inner chain `depth` inside `inner`, its outer
// chain `reach` outside `outer`. The two share their corners' normals, so the strip between the
// chains tiles the region. A region's distance is measured from `inner`'s corners; outlines that
// do not share their corners' centers, a shadow's, leave it unread.
struct PalantirTemplateOutlines {
    inner: PalantirShape,
    depth: f32,
    outer: PalantirShape,
    reach: f32,
};

// The outlines of `s`'s fill under a border `border_width` wide: the inner chain past the border
// and the antialiasing reach, the outer chain the antialiasing reach past the edge.
fn palantir_fill_outlines(s: PalantirShape, border_width: f32) -> PalantirTemplateOutlines {
    return PalantirTemplateOutlines(s, border_width + PALANTIR_AA_HALF_WIDTH, s, PALANTIR_AA_HALF_WIDTH);
}

// The template's triangles, drawn indexed over its points, each point of a region one vertex
// (`shape_template::indices` holds the triangles):
//   - per corner, its ring's outer chain, `PALANTIR_ARC_SEGMENTS + 2` points, then its inner
//     chain, `PALANTIR_ARC_SEGMENTS + 1`;
//   - per edge, its band's hexagon `[O_e, O_next, I_next, D_next, D_e, I_e]`: `O` an outer end,
//     `I` an inner end and `D` a deep point, which is the inner end where its corner is deep
//     enough;
//   - the interior fan's points, every corner's inner chain, or its deep point where the corner
//     is not deep enough.
const PALANTIR_RING_POINTS: u32 = 2u * PALANTIR_ARC_SEGMENTS + 3u;
const PALANTIR_BAND_POINTS: u32 = 6u;

struct PalantirTemplateVertex {
    region: u32,
    pos: vec2<f32>,
    edge_coords: vec2<f32>,
    ring_r: f32,
};

fn palantir_template_vertex(o: PalantirTemplateOutlines, u: u32) -> PalantirTemplateVertex {
    let s = o.inner;
    // Past the inradius the inner chain would turn inside out.
    let depth = min(o.depth, s.inradius);
    let rings = s.n * PALANTIR_RING_POINTS;
    let bands = s.n * PALANTIR_BAND_POINTS;
    var out: PalantirTemplateVertex;
    var kind = PALANTIR_POINT_OUTER;
    var i = 0u;
    var j = 0u;
    var edge = 0u;
    if (u < rings) {
        out.region = PALANTIR_REGION_RING;
        i = u / PALANTIR_RING_POINTS;
        let p = u % PALANTIR_RING_POINTS;
        let inner = p >= PALANTIR_ARC_SEGMENTS + 2u;
        kind = select(PALANTIR_POINT_OUTER, PALANTIR_POINT_INNER, inner);
        j = select(p, p - (PALANTIR_ARC_SEGMENTS + 2u), inner);
    } else if (u < rings + bands) {
        out.region = PALANTIR_REGION_BAND;
        edge = (u - rings) / PALANTIR_BAND_POINTS;
        let h = (u - rings) % PALANTIR_BAND_POINTS;
        let next = (edge + 1u) % s.n;
        let first = h == 1u || h == 2u || h == 3u;
        i = select(edge, next, first);
        if (h <= 1u) {
            kind = PALANTIR_POINT_OUTER;
            j = select(PALANTIR_ARC_SEGMENTS + 1u, 0u, first);
        } else if (h == 2u || h == 5u || palantir_shape_radius(s, i) >= depth) {
            kind = PALANTIR_POINT_INNER;
            j = select(PALANTIR_ARC_SEGMENTS, 0u, first);
        } else {
            kind = PALANTIR_POINT_DEEP;
        }
    } else {
        out.region = PALANTIR_REGION_INTERIOR;
        let fan = u - rings - bands;
        i = fan / (PALANTIR_ARC_SEGMENTS + 1u);
        j = fan % (PALANTIR_ARC_SEGMENTS + 1u);
        kind = select(PALANTIR_POINT_DEEP, PALANTIR_POINT_INNER, palantir_shape_radius(s, i) >= depth);
    }
    let k = palantir_shape_corner(s, i);
    if (kind == PALANTIR_POINT_OUTER) {
        out.pos = palantir_outer_point(palantir_shape_corner(o.outer, i), j, o.reach);
    } else if (kind == PALANTIR_POINT_INNER) {
        out.pos = palantir_inner_point(s, i, k, j, depth);
    } else {
        out.pos = palantir_corner_deep(s, i, depth);
    }
    out.ring_r = k.r;
    if (out.region == PALANTIR_REGION_RING) {
        out.edge_coords = out.pos - k.c;
    } else if (out.region == PALANTIR_REGION_BAND) {
        let e = palantir_shape_corner(s, edge);
        out.edge_coords = vec2<f32>(dot(out.pos - e.c, e.normal_b) - e.r, 0.0);
    } else {
        out.edge_coords = vec2<f32>(0.0);
    }
    return out;
}

// The shape's signed distance at a fragment of a band or a ring: a band's interpolated distance,
// a ring's length to its arc.
fn palantir_template_distance(region: u32, edge_coords: vec2<f32>, ring_r: f32) -> f32 {
    if (region == PALANTIR_REGION_RING) {
        return length(edge_coords) - ring_r;
    }
    return edge_coords.x;
}

// The shape's coverage at a fragment: full in the interior, the edges' ramps at the shape's
// distance elsewhere, its deepest point `inradius` inside it.
fn palantir_template_coverage(region: u32, edge_coords: vec2<f32>, ring_r: f32, inradius: f32) -> f32 {
    if (region == PALANTIR_REGION_INTERIOR) {
        return 1.0;
    }
    return palantir_shape_coverage(palantir_template_distance(region, edge_coords, ring_r), inradius);
}

// A box's straight `fill` under its border at a fragment, premultiplied: the fill alone in the
// interior, `palantir_composite` at the shape's distance elsewhere.
fn palantir_template_fill(
    region: u32,
    edge_coords: vec2<f32>,
    ring_r: f32,
    inradius: f32,
    fill: vec4<f32>,
    border_color: vec4<f32>,
    border_width: f32,
) -> vec4<f32> {
    if (region == PALANTIR_REGION_INTERIOR) {
        return vec4<f32>(fill.rgb * fill.a, fill.a);
    }
    let d = palantir_template_distance(region, edge_coords, ring_r);
    return palantir_composite(d, inradius, fill, border_color, border_width);
}
