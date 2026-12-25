use crate::primitives::math::domain::MAX_LANE;
use crate::primitives::math::libm_ext::Libm;
use crate::primitives::packed::half_simd::{F16x4, arch};
use half::f16;

impl F16x4 {
    const fn from_bits(bits: [u16; 4]) -> Self {
        Self(bits)
    }
}

/// The SWAR sign test, checked exhaustively against the scalar form: all 65 536 patterns in each
/// lane position, beside neighbors at `-0.0` and at `0x7FFF`, which a carry out of a lane or a
/// sign read alone would flip.
#[test]
fn any_lane_negative_matches_the_scalar_test_for_every_pattern() {
    for neighbor in [0x8000u16, 0x7FFF, 0] {
        for bits in 0..=u16::MAX {
            let scalar = bits & 0x8000 != 0 && bits & 0x7FFF != 0;
            for lane in 0..4 {
                let mut lanes = [neighbor; 4];
                lanes[lane] = bits;
                assert_eq!(
                    F16x4::from_bits(lanes).any_lane_negative(),
                    scalar,
                    "neighbor={neighbor:#06x} bits={bits:#06x} lane={lane}",
                );
            }
        }
    }
}

/// The SWAR lane compare, checked exhaustively against the scalar form: all 65 536 f16 bit
/// patterns in each of four lane positions at both thresholds. A carry escaping into a
/// neighboring lane would show only for specific patterns.
#[test]
fn any_lane_above_matches_the_scalar_compare_for_every_pattern() {
    const F16_INFINITY: u16 = 0x7C00;

    for threshold in [F16_INFINITY, F16x4::EPS_BITS, 0, 0x7FFF] {
        for bits in 0..=u16::MAX {
            let scalar = (bits & 0x7FFF) > threshold;
            for lane in 0..4 {
                let mut lanes = [0u16; 4];
                lanes[lane] = bits;
                // Only `lane` is non-zero, so the answer must equal the scalar verdict (unless
                // the threshold is 0).
                assert_eq!(
                    F16x4::from_bits(lanes).any_lane_above(threshold),
                    scalar,
                    "threshold={threshold:#06x} bits={bits:#06x} lane={lane}",
                );
            }
        }
    }

    // `has_nan` is that sweep at the infinity threshold; pin it against real f16 semantics.
    for bits in 0..=u16::MAX {
        let want = f16::from_bits(bits).is_nan();
        for lane in 0..4 {
            let mut lanes = [0u16; 4];
            lanes[lane] = bits;
            assert_eq!(
                F16x4::from_bits(lanes).has_nan(),
                want,
                "bits={bits:#06x} lane={lane}",
            );
        }
    }

    // A saturated neighbor must not leak a carry into the lane under test.
    for lane in 0..4 {
        let mut lanes = [0x7FFFu16; 4];
        lanes[lane] = 0;
        assert!(
            F16x4::from_bits(lanes).any_lane_above(F16_INFINITY),
            "saturated neighbors must still report above",
        );
        let mut lanes = [0u16; 4];
        lanes[lane] = 0x7FFF;
        assert!(
            F16x4::from_bits(lanes).any_lane_above(F16_INFINITY),
            "lane {lane}"
        );
    }
    assert!(
        !F16x4::from_bits([0x7BFF; 4]).any_lane_above(F16_INFINITY),
        "the largest finite f16 is not above infinity",
    );
    assert!(
        !F16x4::from_bits([F16_INFINITY; 4]).any_lane_above(F16_INFINITY),
        "infinity itself is not *above* infinity — that boundary is \
         what makes the NaN test exact",
    );
}

/// The fused scale kernel must be bit-identical to decoding, multiplying and encoding in steps,
/// and with a limit to the same with each product clamped to it, swept over every f16 pattern in
/// a rotating lane arrangement against scale classes that could round differently (identity,
/// zero, sign flip, halving, overflow, non-terminating fraction). The sweep holds every infinity
/// and NaN, so the clamp's NaN handling is checked too.
#[test]
fn scaled_is_bit_identical_to_the_composed_round_trip() {
    let composed = |bits: [u16; 4], k: f32, limit: f32| {
        arch::from_f32x4(arch::to_f32x4(bits).map(|v| (v * k).clamp(-limit, limit)))
    };
    for hi in 0..=u16::MAX {
        // Rotate the pattern across lanes so a lane-index mistake cannot hide.
        let bits = [hi, hi ^ 0x3C00, hi.wrapping_add(0x1234), !hi];
        for k in [1.0f32, 0.0, -3.0, 0.5, 1.0e4, 1.0 / 3.0] {
            for limit in [f32::INFINITY, MAX_LANE] {
                assert_eq!(
                    arch::scaled(bits, k, limit),
                    composed(bits, k, limit),
                    "bits={bits:#06x?} k={k} limit={limit}",
                );
            }
            assert_eq!(
                F16x4::from_bits(bits).scaled_saturating(k).0,
                arch::scaled(bits, k, MAX_LANE),
            );
        }
    }
}

/// A saturating pack holds a value past the lane bound at ±65504, keeps one inside and lets NaN
/// through, where the exact pack of 65520 is infinite.
#[test]
fn a_saturating_pack_holds_past_the_lane_bound() {
    let max = f16::MAX.to_bits();
    assert_eq!(
        F16x4::from_lanes_saturating([1.0e6, -65520.0, 1.5, f32::NAN]).0[..3],
        [max, f16::MIN.to_bits(), f16::from_f32(1.5).to_bits()]
    );
    assert!(F16x4::from_lanes_saturating([0.0, 0.0, 0.0, f32::NAN]).has_nan());
    assert_eq!(arch::from_f32x4([65520.0; 4])[0], f16::INFINITY.to_bits());
}

/// Packing matches `half`'s scalar round-to-nearest-even bit for bit. Row one is exact in f16 so
/// it also unpacks to itself; 1.1 in row two has no f16 form.
#[test]
fn packing_matches_scalar_quantization() {
    for (src, exact) in [
        ([0.0f32, 1.0, -2.5, 0.125], true),
        ([1.1, 1.2, 1.3, 1.4], false),
    ] {
        let packed = F16x4::from_lanes(src);
        let expected = src.map(|x| f16::from_f32_const(x).to_bits());
        assert_eq!(packed.0, expected, "{src:?}");
        assert_eq!(packed.lanes() == src, exact, "{src:?} round trip");
        // The `u64` word is the four lanes' bytes in lane order.
        assert_eq!(
            packed.as_u64(),
            u64::from_ne_bytes(bytemuck::cast(expected)),
            "{src:?}"
        );
    }
}

/// Every f16 pattern, the subnormals, infinities and NaNs among them, decodes as `half`'s scalar
/// kernel decodes it, beside three other patterns, so no lane reads another's. `to_f32_const` is
/// that kernel: `to_f32` takes the hardware path under test.
#[test]
fn decoding_matches_the_scalar_kernel_for_every_pattern() {
    for bits in 0..=u16::MAX {
        let packed = [bits, bits ^ 0x3C00, !bits, 0];
        assert_eq!(
            arch::to_f32x4(packed).map(f32::to_bits),
            packed.map(|b| f16::from_bits(b).to_f32_const().to_bits()),
            "{packed:#06x?}",
        );
    }
}

/// Encoding matches `half`'s scalar kernel bit for bit: across magnitudes from below the least
/// subnormal to past the overflow to infinity, both signs, at every power of two and at 20 000 even
/// steps; and at the edges, where the NaN payloads, the ties at the overflow (65520) and at the
/// least subnormal (2⁻²⁵) and the least step above 1 round apart from a neighbor's.
#[test]
fn encoding_matches_the_scalar_kernel() {
    let check = |lanes: [f32; 4]| {
        assert_eq!(
            arch::from_f32x4(lanes),
            lanes.map(|v| f16::from_f32_const(v).to_bits()),
            "{lanes:?}"
        );
    };
    for sign in [1.0f32, -1.0] {
        for exp in -30i32..20 {
            let m = sign * 1.37 * 2.0f32.libm_powi(exp);
            check([m, m * 0.5, m * 255.0, 0.0]);
        }
    }
    for i in 0..20_000u32 {
        let step = i as f32 - 10_000.0;
        check([step * 7.3, step * 1.0e-8, -step * 7.3, 1.0]);
    }
    for lanes in [
        [
            f32::NAN,
            -f32::NAN,
            f32::from_bits(0x7FC0_1234),
            f32::INFINITY,
        ],
        [f32::NEG_INFINITY, -0.0, 65504.0, 65520.0],
        [
            f32::MIN_POSITIVE,
            5.960_464_5e-8,
            2.980_232_2e-8,
            1.0 + f32::EPSILON,
        ],
    ] {
        check(lanes);
    }
    let inf = arch::from_f32x4([1.0e6, -1.0e6, f32::INFINITY, 0.0]);
    let (inf_bits, neg_inf_bits) = (f16::INFINITY.to_bits(), f16::NEG_INFINITY.to_bits());
    assert_eq!(inf, [inf_bits, neg_inf_bits, inf_bits, 0]);
}

/// Over every f16 pattern, a lane is a no-op exactly when it is a number at most `EPS` (as f16
/// rounds it), every negative included, as `domain::is_invisible` reads an f32; NaN never is.
#[test]
fn lane_is_noop_matches_at_most_eps_exhaustively() {
    use crate::primitives::math::domain::EPS;

    let eps = f16::from_f32(EPS).to_f32();
    for b in 0..=u16::MAX {
        let v = f16::from_bits(b).to_f32();
        let want = !v.is_nan() && v <= eps;
        assert_eq!(
            F16x4::from_bits([0, 0, 0, b]).lane_is_noop(3),
            want,
            "bits = {b:#06x}, {v}"
        );
    }
}

/// The f16 precision contract every packed length holds, so a silent storage switch (as Q8.8)
/// trips here: integers are exact to 2048; past it the step is 2, then 4 from 4096, ties to
/// even: 2049 → 2048, 2051 → 2052, 4097 and 4098 → 4096, 4099 → 4100.
#[test]
fn integers_are_exact_to_2048_and_round_to_even_past_it() {
    for (value, stored) in [
        (1.0, 1.0),
        (2.0, 2.0),
        (3.0, 3.0),
        (2048.0, 2048.0),
        (2049.0, 2048.0),
        (2051.0, 2052.0),
        (4096.0, 4096.0),
        (4097.0, 4096.0),
        (4098.0, 4096.0),
        (4099.0, 4100.0),
    ] {
        assert_eq!(
            F16x4::from_lanes([value; 4]).lanes(),
            [stored; 4],
            "{value}"
        );
    }
}
