// The sky over a telescope that stands still: each star draws an arc about the pole, all by the
// same angle, over the seconds the page gives it. At `DRAW_S` they stop, and stay as they are.

struct Params {
    // Where the pole stands, 0 to 1 across and down the sky.
    pole: vec2<f32>,
    // Logical px between two rings of stars.
    spacing: f32,
    // How far across the sky the words reach, 0 to 1: the stars are faint behind them.
    words: f32,
    ink: vec4<f32>,
    cool: vec4<f32>,
    warm: vec4<f32>,
    accent: vec4<f32>,
}

const TURN: f32 = 6.2831853;
const DRAW_S: f32 = 8.0;
// The stars on one ring at most, and the ring whose first star is the accent's.
const STARS: u32 = 3u;
const ACCENT_RING: u32 = 11u;

// PCG's output permutation, as a value of 0 to 1 (Jarzynski and Olano, 2020).
fn hash(seed: u32) -> f32 {
    let state = seed * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967295.0;
}

fn effect(input: EffectInput, params: Params) -> EffectOutput {
    let p = input.pos - params.pole * input.size;
    let r = length(p);
    let angle = atan2(p.y, p.x);
    let ring = u32(r / params.spacing);
    // Fast at first and slower to the end, so the stop is no jolt.
    let left = 1.0 - saturate(input.time / DRAW_S);
    let drawn = 1.0 - left * left * left;
    let across = input.pos.x / input.size.x;
    let veil = mix(0.16, 1.0, smoothstep(params.words * 0.8, params.words * 1.15, across));

    var color = vec4<f32>(0.0);
    for (var star = 0u; star < STARS; star++) {
        let seed = (ring * STARS + star) * 8u;
        let is_accent = ring == ACCENT_RING && star == 0u;
        if hash(seed) > 0.62 && !is_accent {
            continue;
        }
        // Kept clear of the ring's edges, so no star is cut where the next ring begins.
        let radius = (f32(ring) + 0.25 + 0.5 * hash(seed + 1u)) * params.spacing;
        let half = select(0.5 + 0.5 * hash(seed + 2u), 1.6, is_accent);
        let sweep = drawn * select(0.35 + 0.55 * hash(seed + 3u), 0.7, is_accent);
        let start = select(hash(seed + 4u) * TURN, 3.6, is_accent);
        // The angle past the star's start, 0 to a turn, then px past the nearer end of its arc.
        let along = fract((angle - start) / TURN) * TURN;
        let past = min(max(along - sweep, 0.0), TURN - along) * radius;
        let distance = length(vec2<f32>(r - radius, select(0.0, past, along > sweep)));
        let cover = saturate((half - distance) * input.scale + 0.5);

        let hue = hash(seed + 5u);
        var tint = params.ink;
        if hue < 0.25 {
            tint = params.cool;
        } else if hue > 0.8 {
            tint = params.warm;
        }
        // Brighter toward the arc's head, as an eye follows it: 0 at its start, 1 at its head.
        let past_head = along - sweep < TURN - along;
        let head = select(along / max(sweep, 0.001), select(0.0, 1.0, past_head), along > sweep);
        let bright = (0.25 + 0.6 * hash(seed + 6u)) * mix(0.35, 1.0, head);
        let alpha = cover * veil * select(tint.a * bright, params.accent.a, is_accent);
        let rgb = select(tint.rgb, params.accent.rgb, is_accent);
        color = vec4<f32>(rgb * alpha, alpha) + (1.0 - alpha) * color;
    }
    return effect_over(color);
}
