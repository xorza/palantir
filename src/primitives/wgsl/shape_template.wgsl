// The template a closed shape's vertex stage builds, the same for every pipeline that draws one:
// per corner a ring, per edge a band, and an interior fan (`palantir_template_vertex`), drawn
// indexed (`shape_template::TemplateIdxs`). Every includer's instance opens with the shape
// (`ShapeHeader`); its fragment stage reads `ANTIALIAS` and `COMPOSITE`.

const PALANTIR_REGION_INTERIOR: u32 = 0u;
const PALANTIR_REGION_BAND: u32 = 1u;
const PALANTIR_REGION_RING: u32 = 2u;

const PALANTIR_ARC_SEGMENTS: u32 = /*{ARC_SEGMENTS}*/;

const PALANTIR_POINT_OUTER: u32 = 0u;
const PALANTIR_POINT_INNER: u32 = 1u;
const PALANTIR_POINT_DEEP: u32 = 2u;

// A shape as its template reads it: a convex polygon of `n` corners, 3 or 4, in the quad's own
// frame, as the CPU describes it (`ShapeHeader::points`): sharp points clockwise on screen, a
// radius at each, and its inradius, the deepest any point lies inside every edge. Corner `i` is an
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

// Corner `i` of `s`: its arc's center lies its radius inside both edges' lines, along the
// bisector of their normals.
fn palantir_shape_corner(s: PalantirShape, i: u32) -> PalantirCorner {
    var k: PalantirCorner;
    k.normal_a = palantir_edge_normal(s, (i + s.n - 1u) % s.n);
    k.normal_b = palantir_edge_normal(s, i);
    k.r = select(select(s.radius.w, s.radius.z, i == 2u), select(s.radius.y, s.radius.x, i == 0u), i < 2u);
    k.c = palantir_shape_point(s, i) - k.r * (k.normal_a + k.normal_b) / (1.0 + dot(k.normal_a, k.normal_b));
    return k;
}

// A point of the template, in the quad's own frame. Every point is one vertex of the indexed
// template, so triangles that share it share its arithmetic.
//   - `PALANTIR_POINT_OUTER`, `j` in `0..=PALANTIR_ARC_SEGMENTS + 1`: the outer chain of corner
//     `outer`, `reach` past its arc. The ends lie on the two normals; between them the vertices of
//     the polygon that circumscribes the arc.
//   - `PALANTIR_POINT_INNER`, `j` in `0..=PALANTIR_ARC_SEGMENTS`: the inner chain, inscribed in
//     the arc of corner `inner` `depth` inside it, or the arc's center where the corner is not
//     that deep.
//   - `PALANTIR_POINT_DEEP`: where `inner`'s two edges' lines `depth` inside it meet, or the
//     medial axis where the shape is not that deep.
// The arc's directions are sums of unit vectors, normalized: `h` halves the sweep from `normal_a`
// to `normal_b`, and `normal_a + h` and `h + normal_b` halve each half, `2 cos(sweep / 4)` long, so
// the circumscribing vertex `reach / cos(sweep / 4)` out along one is that sum times `2 reach /
// |sum|²`. No trigonometry, which V3D runs as long polynomials in each vertex; `wgsl::ARC_SEGMENTS`
// is 2 for these forms.
fn palantir_template_point(
    inner: PalantirCorner,
    outer: PalantirCorner,
    inradius: f32,
    kind: u32,
    j: u32,
    depth: f32,
    reach: f32,
) -> vec2<f32> {
    // The sharp corner's direction from the arc's center, scaled so the corner sits a unit
    // depth past both edges' lines.
    let m = (inner.normal_a + inner.normal_b) / (1.0 + dot(inner.normal_a, inner.normal_b));
    if (kind == PALANTIR_POINT_DEEP) {
        return inner.c + max(inner.r - depth, inner.r - inradius) * m;
    }
    let h = normalize(inner.normal_a + inner.normal_b);
    if (kind == PALANTIR_POINT_INNER) {
        let dir = select(select(inner.normal_b, h, j == 1u), inner.normal_a, j == 0u);
        return inner.c + max(inner.r - depth, 0.0) * dir;
    }
    let out_r = outer.r + reach;
    if (j == 0u) {
        return outer.c + out_r * outer.normal_a;
    }
    if (j == PALANTIR_ARC_SEGMENTS + 1u) {
        return outer.c + out_r * outer.normal_b;
    }
    let h_out = normalize(outer.normal_a + outer.normal_b);
    let sum = select(h_out + outer.normal_b, outer.normal_a + h_out, j == 1u);
    return outer.c + (2.0 * out_r / dot(sum, sum)) * sum;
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
    let depth = o.depth;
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
        } else if (h == 2u || h == 5u || palantir_shape_corner(s, i).r >= depth) {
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
        kind = select(PALANTIR_POINT_DEEP, PALANTIR_POINT_INNER, palantir_shape_corner(s, i).r >= depth);
    }
    let k = palantir_shape_corner(s, i);
    out.pos = palantir_template_point(
        k,
        palantir_shape_corner(o.outer, i),
        s.inradius,
        kind,
        j,
        depth,
        o.reach,
    );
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

// The shape's coverage at a fragment: full in the interior, the edge's ramp at the shape's
// distance elsewhere.
fn palantir_template_coverage(region: u32, edge_coords: vec2<f32>, ring_r: f32) -> f32 {
    if (region == PALANTIR_REGION_INTERIOR) {
        return 1.0;
    }
    return palantir_edge_coverage(palantir_template_distance(region, edge_coords, ring_r));
}

// The coverage of what lies outside the shape, the complement of `palantir_template_coverage` on
// rings and bands: a halo's, which draws no interior.
fn palantir_template_outside_coverage(region: u32, edge_coords: vec2<f32>, ring_r: f32) -> f32 {
    return palantir_edge_coverage(-palantir_template_distance(region, edge_coords, ring_r));
}

// A box's straight `fill` under its border at a fragment, premultiplied: the fill alone in the
// interior, `palantir_composite` at the shape's distance elsewhere.
fn palantir_template_fill(
    region: u32,
    edge_coords: vec2<f32>,
    ring_r: f32,
    fill: vec4<f32>,
    border_color: vec4<f32>,
    border_width: f32,
) -> vec4<f32> {
    if (region == PALANTIR_REGION_INTERIOR) {
        return vec4<f32>(fill.rgb * fill.a, fill.a);
    }
    let d = palantir_template_distance(region, edge_coords, ring_r);
    return palantir_composite(d, fill, border_color, border_width);
}
