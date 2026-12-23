// The image paint: the texel an image shows at a fragment's uv, filtered as its flags ask, times
// its tint. The includer binds the image as `texture` and its sampler as `texture_sampler`.

// Bits of `flags`, substituted from `ImageFlags` by `ShaderBody`.
const FLAG_TILED:       u32 = /*{IMG_FLAG_TILED}*/;
const FLAG_MIN_NEAREST: u32 = /*{IMG_FLAG_MIN_NEAREST}*/;
const FLAG_MAG_NEAREST: u32 = /*{IMG_FLAG_MAG_NEAREST}*/;
const FLAG_TAPS_MEAN:   u32 = /*{IMG_FLAG_TAPS_MEAN}*/;
const FLAG_TAPS_PEAK:   u32 = /*{IMG_FLAG_TAPS_PEAK}*/;
const FLAG_CLAMP_TO_UV: u32 = /*{IMG_FLAG_CLAMP_TO_UV}*/;

// Taps per axis at the widest footprint. Each tap is a bilinear 2×2, so coverage is complete out
// to an 8-texel footprint (8× minification) and an evenly spread sample past that. The cap
// bounds the cost: covering every footprint would read the whole texture per frame, a mip build
// done the expensive way.
//
// Cheaper than the fetch count suggests: at 9 taps (5× minification) the image batch runs 1.8×
// the same draw with taps off, not 9×, as neighboring taps overlap in the texture cache
// (`image_pipeline` bench, `minified_*`, a high-end NVIDIA laptop GPU, Vulkan). Both reductions
// measure the same, which is what the branchless accumulate below is for.
const MAX_TAPS_PER_AXIS: i32 = 4;

// Squared footprint below which the tap grid collapses to `n = 1`, a single tap at the
// fragment's own UV, as the plain path does. Two texels squared, as each tap spans two.
const MIN_TAPPED_FOOTPRINT_SQUARED: f32 = 4.0;

// One bilinear tap. Every sampling path goes through here rather than `textureSample`: the
// texture has one mip level, so the LOD is always 0, and taking it explicitly frees the tap loop
// from WGSL's uniform-control-flow rule, as `flags` is flat-interpolated and nothing downstream
// of it is uniform.
//
// A tiled draw filters itself, because `ClampToEdge` cannot express a repeat and the sampler is
// shared with the gradient LUT. Wrapping the coordinate is not enough: at a seam the filter's
// neighbor texel clamps to the edge instead of continuing into the next repeat, so the last
// half-texel of every tile blends with itself. The wrap has to reach each fetched texel, which
// only a hand-written filter can do: four point fetches, on the tiled path alone.
fn tap(uv: vec2<f32>, tiled: bool) -> vec4<f32> {
    if (!tiled) {
        return textureSampleLevel(texture, texture_sampler, uv, 0.0);
    }
    let dims = vec2<i32>(textureDimensions(texture));
    // Texel space as the sampler sees it: uv `(i + 0.5) / n` is the center of texel `i`.
    let t = fract(uv) * vec2<f32>(dims) - 0.5;
    let base = floor(t);
    let f = t - base;
    let i0 = vec2<i32>(base);
    let lo = vec2<i32>(wrap_texel(i0.x, dims.x), wrap_texel(i0.y, dims.y));
    let hi = vec2<i32>(wrap_texel(i0.x + 1, dims.x), wrap_texel(i0.y + 1, dims.y));
    let c00 = textureLoad(texture, lo, 0);
    let c10 = textureLoad(texture, vec2<i32>(hi.x, lo.y), 0);
    let c01 = textureLoad(texture, vec2<i32>(lo.x, hi.y), 0);
    let c11 = textureLoad(texture, hi, 0);
    // `f32` weights, not the sampler's fixed point: the one thing this path gains for its fetches.
    return mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
}

// The texel at `texel`, a floored texel-space coordinate, unfiltered: what a nearest filter
// promises. Not the sampler at the texel's center, which computes `uv · n − 0.5` in fixed point
// with as few as four bits below the texel and so blends in a neighbor (V3D reads 2 steps of it
// at a seam). Wrapped on a tiled draw and clamped otherwise, as `tap` and `ClampToEdge` do.
fn nearest_texel(texel: vec2<f32>, tiled: bool) -> vec4<f32> {
    let dims = vec2<i32>(textureDimensions(texture));
    let i = vec2<i32>(texel);
    var at = clamp(i, vec2<i32>(0), dims - 1);
    if (tiled) {
        at = vec2<i32>(wrap_texel(i.x, dims.x), wrap_texel(i.y, dims.y));
    }
    return textureLoad(texture, at, 0);
}

// `i` brought into `[0, n)`; WGSL's `%` keeps the sign of the dividend.
fn wrap_texel(i: i32, n: i32) -> i32 {
    return ((i % n) + n) % n;
}

// A grid of taps tiling the fragment's source footprint, the parallelogram spanned by the UV
// derivatives, combined by average or by brightest.
//
// This stops fine detail scintillating under a pan: one bilinear tap reads a shifting sample of
// each pixel's footprint, while enough taps to cover it have nothing left to shift between.
fn footprint_taps(
    uv: vec2<f32>,
    uv_dx: vec2<f32>,
    uv_dy: vec2<f32>,
    footprint: f32,
    flags: u32,
) -> vec4<f32> {
    let peak = (flags & FLAG_TAPS_PEAK) != 0u;
    // The taps step off the base UV by up to half the footprint, so a tiled draw's leave [0,1)
    // and `tap` wraps each fetch; the flag has to reach it, as a Cover crop must not wrap.
    let tiled = (flags & FLAG_TILED) != 0u;
    // Each tap spans 2 texels, so a footprint that wide needs half as many.
    let n = clamp(i32(ceil(footprint * 0.5)), 1, MAX_TAPS_PER_AXIS);
    let step = 1.0 / f32(n);
    var sum = vec4<f32>(0.0);
    var best = vec4<f32>(0.0);
    var best_luma = -1.0;
    for (var j = 0; j < n; j++) {
        for (var i = 0; i < n; i++) {
            // (k + 0.5)/n - 0.5 walks tap centers across -0.5..0.5 of the derivative span.
            let t = (vec2<f32>(f32(i), f32(j)) + 0.5) * step - 0.5;
            let p = uv + uv_dx * t.x + uv_dy * t.y;
            // Premultiplied, which makes both modes correct over alpha: averaging straight color
            // lets a transparent texel drag an opaque one's rgb toward black, and ranking by
            // straight luma lets a near-invisible bright texel outrank a solid one.
            let s = tap(p, tiled);
            sum += s;
            // Branchless so both modes cost the same walk. The whole tap wins, not a per-channel
            // `max`, so a colored point source keeps its hue.
            let luma = dot(s.rgb, PALANTIR_LUMA);
            let brighter = luma > best_luma;
            best = select(best, s, brighter);
            best_luma = select(best_luma, luma, brighter);
        }
    }
    return select(sum / f32(n * n), best, peak);
}

// The paint at `uv_in`, inside `uv_rect`, `(min, max)`, filtered as `flags` ask, times `tint`, all
// premultiplied. Called in uniform control flow, as it takes the uv's derivatives.
fn image_paint(uv_in: vec2<f32>, uv_rect: vec4<f32>, flags: u32, tint: vec4<f32>) -> vec4<f32> {
    // `flags` is non-uniform across a draw, so the derivatives are taken here, in uniform control
    // flow, though only the filtered paths consume them.
    let uv_dx = dpdx(uv_in);
    let uv_dy = dpdy(uv_in);

    // `ImagePaint::tile` ships UVs spanning [0, repeats]; `tap` wraps per fetched texel. Other
    // fits keep UVs in [0,1], and a wrap would take a Cover crop's far edge round to its near
    // one, so it stays gated.
    //
    // Wrapped here as well, as the nearest snap below works in texel space, where a UV twenty
    // repeats along has that many fewer bits left for the half-texel it adds.
    let tiled = (flags & FLAG_TILED) != 0u;
    var uv = uv_in;
    if (tiled) {
        uv = fract(uv_in);
    }

    // Outside the branch below on purpose: gating the descriptor read costs the nearest path more
    // than it saves the bilinear one (`image_pipeline` bench, 24-layer overdraw).
    let dims = vec2<f32>(textureDimensions(texture));
    // Zero filter bits is the common case (plain images and GpuView); the footprint measurement
    // stays out of the bilinear path.
    var s: vec4<f32>;
    let filtered = flags
        & (FLAG_MIN_NEAREST | FLAG_MAG_NEAREST | FLAG_TAPS_MEAN | FLAG_TAPS_PEAK);
    if (filtered == 0u) {
        if ((flags & FLAG_CLAMP_TO_UV) != 0u) {
            // Inset by half a texel, so the bilinear filter reaches no texel past the rect.
            let half_texel = 0.5 / dims;
            uv = clamp(uv, uv_rect.xy + half_texel, uv_rect.zw - half_texel);
        }
        s = tap(uv, tiled);
    } else {
        let texel_dx = uv_dx * dims;
        let texel_dy = uv_dy * dims;
        let footprint_squared = max(dot(texel_dx, texel_dx), dot(texel_dy, texel_dy));
        let minifying = footprint_squared > 1.0;

        // Snap the UV to the texel center for the active scale direction. No outer
        // `nearest != 0u` guard: the branch cost more than the `select` it skipped.
        let nearest = filtered & (FLAG_MIN_NEAREST | FLAG_MAG_NEAREST);
        let filter_flag = select(FLAG_MAG_NEAREST, FLAG_MIN_NEAREST, minifying);
        let snapped = (nearest & filter_flag) != 0u;
        var texel = vec2<f32>(0.0);
        if (snapped) {
            texel = floor(uv * dims);
            uv = (texel + vec2<f32>(0.5)) / dims;
        }

        // Only a footprint worth covering earns the loop; under two texels the grid is one tap at
        // this UV.
        let taps = filtered & (FLAG_TAPS_MEAN | FLAG_TAPS_PEAK);
        if (taps != 0u && footprint_squared > MIN_TAPPED_FOOTPRINT_SQUARED) {
            s = footprint_taps(uv, uv_dx, uv_dy, sqrt(footprint_squared), flags);
        } else if (snapped) {
            s = nearest_texel(texel, tiled);
        } else {
            s = tap(uv, tiled);
        }
    }

    // `s` is premultiplied already; the tint is premultiplied here.
    return s * premultiply(tint.rgb, tint.a);
}
