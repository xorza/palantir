// A gradient fill at a point of a shape's own 0..1 frame: the kind's parameter and the LUT's
// color times the fill. The includer includes `gradient_lut.wgsl`.

// Divide-by-zero guard on object-local axes (a quad's size, a radial radius).
// A gradient of anything smaller is degenerate.
const PALANTIR_ZERO_EPS: f32 = 1e-6;

// `fill_kind`'s tag field.
const PALANTIR_FILL_TAG_MASK: u32 = /*{FILL_TAG_MASK}*/;

// The gradient kinds' tags (`FillKind`), conic the one left when neither matches:
//   linear (sample LUT via `fill_axis = (dir.xy, t0, t1)`)
//   radial (sample LUT via `fill_axis = (cx, cy, rx, ry)`)
//   conic  (sample LUT via `fill_axis = (cx, cy, start_angle, _)`)
const PALANTIR_FILL_LINEAR:       u32 = /*{FILL_LINEAR}*/;
const PALANTIR_FILL_RADIAL:       u32 = /*{FILL_RADIAL}*/;

// The spread mode's field of `fill_kind`, `PALANTIR_SPREAD_SHIFT` up.
const PALANTIR_SPREAD_SHIFT: u32 = /*{SPREAD_SHIFT}*/;
const PALANTIR_SPREAD_MASK: u32 = /*{SPREAD_MASK}*/;

// Spread mode, a radial gradient's; `Pad` is the fallback below.
const PALANTIR_SPREAD_REPEAT:  u32 = /*{SPREAD_REPEAT}*/;
const PALANTIR_SPREAD_REFLECT: u32 = /*{SPREAD_REFLECT}*/;
const PALANTIR_TAU: f32 = 6.2831853;

// Apply the spread mode to a parametric `t`. The `Pad` clamp is kept here rather than left to the
// sampler's clamp addressing, so the contract holds whatever the sampler is set to.
fn palantir_apply_spread(t: f32, mode: u32) -> f32 {
    if (mode == PALANTIR_SPREAD_REPEAT) {
        return fract(t);
    }
    if (mode == PALANTIR_SPREAD_REFLECT) {
        return 1.0 - abs(fract(t * 0.5) - 0.5) * 2.0;
    }
    // Pad, the remaining mode.
    return clamp(t, 0.0, 1.0);
}

// A linear gradient's parameter at `local01`, `axis` its direction and the projections of its two
// ends. They span the box, so only the antialiased rim reads past them: it takes the end stop.
fn palantir_linear_t(local01: vec2<f32>, axis: vec4<f32>) -> f32 {
    return clamp((dot(local01, axis.xy) - axis.z) / (axis.w - axis.z), 0.0, 1.0);
}

// A radial gradient's parameter at `local01`, spread: 1 on the ellipse of center `axis.xy` and radii
// `axis.zw`. An ellipse of no area ends at its center, so every point lies past the last stop,
// whatever the spread, as SVG 2 paints a radius of 0.
fn palantir_radial_t(local01: vec2<f32>, axis: vec4<f32>, spread: u32) -> f32 {
    let radius = abs(axis.zw);
    if (any(radius <= vec2<f32>(PALANTIR_ZERO_EPS))) {
        return 1.0;
    }
    return palantir_apply_spread(length((local01 - axis.xy) / radius), spread);
}

// The gradient of `fill_kind` at `local01`, a point of the quad's own 0..1 frame, times `fill`.
fn palantir_gradient_fill(local01: vec2<f32>, fill_kind: u32, fill_axis: vec4<f32>, lut_row: u32, fill: vec4<f32>) -> vec4<f32> {
    let kind = fill_kind & PALANTIR_FILL_TAG_MASK;
    var t: f32;
    if (kind == PALANTIR_FILL_LINEAR) {
        t = palantir_linear_t(local01, fill_axis);
    } else if (kind == PALANTIR_FILL_RADIAL) {
        let spread = (fill_kind >> PALANTIR_SPREAD_SHIFT) & PALANTIR_SPREAD_MASK;
        t = palantir_radial_t(local01, fill_axis, spread);
    } else {
        // Conic, the remaining kind (`FillBrush::of`): clockwise on screen, as y points down.
        // `+ 1.0` lifts atan2's negative half before `fract`.
        let center      = fill_axis.xy;
        let start_angle = fill_axis.z;
        let p           = local01 - center;
        let theta       = atan2(p.y, p.x);
        t = fract((theta - start_angle) / PALANTIR_TAU + 1.0);
    }
    // `fill` multiplies the straight sample, channel by channel. It is white for every gradient,
    // with its alpha scaled by a paint animation's fade. See `BrushSource::gpu_fill`.
    return palantir_gradient_lut(t, lut_row) * fill;
}
