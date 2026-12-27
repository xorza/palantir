//! Rounding, clamping, and the string round-trip every numeric variant takes.

use crate::widgets::axis_keys::Travel;
use crate::widgets::bound_num::{BoundNum, Num, StoreRule, TravelRule, round_to_decimals};

const INF: f64 = f64::INFINITY;

/// Type `text` into `value`, as an editor does: text that is no number changes nothing.
fn parse_into<'a>(value: impl Into<BoundNum<'a>>, text: &str, rule: StoreRule) -> bool {
    let mut value = value.into();
    value
        .parse(text)
        .is_some_and(|typed| value.commit_typed(typed, rule))
}

#[test]
fn round_to_decimals_snaps_and_formats_short() {
    // A long value snaps to its 3-decimal display and prints without a tail.
    let r = round_to_decimals(1.984_573_845_634_985_2, 3);
    assert_eq!(r, 1.985);
    assert_eq!(format!("{r:?}"), "1.985");
    assert_eq!(round_to_decimals(1.984_573_845_634_985_2, 2), 1.98);
    assert_eq!(round_to_decimals(1.984_573_845_634_985_2, 0), 2.0);
    assert_eq!(format!("{:?}", round_to_decimals(0.1 + 0.2, 1)), "0.3");
    assert_eq!(round_to_decimals(12.3456, 2), 12.35);
    assert_eq!(round_to_decimals(-1.6789, 1), -1.7);
}

/// Past 2^53 an `f64` has no fractional digits and the rounding shift overflows (`1e308` at 2
/// decimals): those magnitudes pass through unchanged.
#[test]
fn round_to_decimals_leaves_an_unshiftable_magnitude_alone() {
    for v in [1e308, -1e308, f64::MAX, 1e17, -1e17] {
        for decimals in [0, 2, 15] {
            assert_eq!(round_to_decimals(v, decimals), v, "{v} at {decimals}");
        }
    }
    // The shift is skipped only where there is nothing to round: 2^53 is whole-only, a half below it still rounds up.
    let whole_only = 9_007_199_254_740_992.0;
    assert_eq!(round_to_decimals(whole_only, 0), whole_only);
    assert_eq!(round_to_decimals(0.5, 0), 1.0);
    assert!(round_to_decimals(f64::NAN, 2).is_nan());
}

#[test]
fn commit_drag_snaps_rounds_clamps_and_reports_change() {
    // Float: snaps to `decimals`, unbounded is a no-op clamp; the same anchor and offset land on the same value twice.
    let mut f = 0.0_f64;
    let zero = Num::F64(0.0);
    assert!(BoundNum::from(&mut f).commit_drag(
        zero,
        1.984_573_845_634_985_2,
        StoreRule::new(-INF, INF, 3)
    ));
    assert_eq!(f, 1.985);
    assert!(!BoundNum::from(&mut f).commit_drag(
        zero,
        1.984_573_845_634_985_2,
        StoreRule::new(-INF, INF, 3)
    ));
    let mut f = 0.0_f64;
    assert!(BoundNum::from(&mut f).commit_drag(Num::F64(1.5), 0.25, StoreRule::new(-INF, INF, 2)));
    assert_eq!(f, 1.75);
    let mut f = 0.0_f64;
    assert!(BoundNum::from(&mut f).commit_value(50.0, StoreRule::new(0.0, 10.0, 2)));
    assert_eq!(f, 10.0);
    // A tiny negative wiggle at a 0.0 bound is stored as +0.0 (bit-exact) with no change report.
    let mut f = 0.0_f64;
    assert!(!BoundNum::from(&mut f).commit_value(-0.004, StoreRule::new(0.0, 1.0, 2)));
    assert_eq!(f.to_bits(), 0.0_f64.to_bits(), "-0.0 normalized to +0.0");
    let mut i = 0_i64;
    assert!(BoundNum::from(&mut i).commit_value(7.6, StoreRule::new(-INF, INF, 3)));
    assert_eq!(i, 8);
    assert!(!BoundNum::from(&mut i).commit_value(7.6, StoreRule::new(-INF, INF, 3)));
    let mut i = 0_i64;
    assert!(BoundNum::from(&mut i).commit_value(500.0, StoreRule::new(0.0, 100.0, 0)));
    assert_eq!(i, 100);
    // Int: a fractional bound closes in to the integers inside it (0.5..=10 holds no 0).
    let mut i = 5_i64;
    assert!(BoundNum::from(&mut i).commit_value(-3.0, StoreRule::new(0.5, 10.0, 0)));
    assert_eq!(i, 1);
    let mut i = -5_i64;
    assert!(BoundNum::from(&mut i).commit_value(3.0, StoreRule::new(-10.0, -0.5, 0)));
    assert_eq!(i, -1);
    // A range holding no integer clamps between the two either side.
    let mut i = 5_i64;
    assert!(BoundNum::from(&mut i).commit_value(5.0, StoreRule::new(0.2, 0.8, 0)));
    assert_eq!(i, 1);
}

/// A float drag at a magnitude with no room for `decimals` keeps the value it reached: the snap
/// is skipped, not overflowed.
#[test]
fn a_float_scrub_never_stores_an_infinite_value() {
    let mut f = 1e308_f64;
    assert!(!BoundNum::from(&mut f).commit_drag(
        Num::F64(1e308),
        0.0,
        StoreRule::new(-INF, INF, 2)
    ));
    assert_eq!(f, 1e308);
    // Moving further stays finite and the sum stands exactly.
    assert!(BoundNum::from(&mut f).commit_drag(
        Num::F64(1e308),
        1e307,
        StoreRule::new(-INF, INF, 2)
    ));
    assert_eq!(f, 1e308 + 1e307);
}

/// An integer scrub moves the exact anchor, so the whole `i64` domain survives; widening to `f64`
/// first would round values past 2^53.
#[test]
fn an_integer_scrub_moves_the_exact_anchor() {
    let mut i = 9_007_199_254_740_993_i64;
    let anchor = BoundNum::from(&mut i).read();
    assert_eq!(anchor, Num::I64(9_007_199_254_740_993));
    assert!(!BoundNum::from(&mut i).commit_drag(anchor, 0.0, StoreRule::new(-INF, INF, 2)));
    assert_eq!(i, 9_007_199_254_740_993);
    assert!(!BoundNum::from(&mut i).commit_drag(anchor, 0.4, StoreRule::new(-INF, INF, 2)));
    assert_eq!(i, 9_007_199_254_740_993);
    assert!(BoundNum::from(&mut i).commit_drag(anchor, 2.4, StoreRule::new(-INF, INF, 2)));
    assert_eq!(i, 9_007_199_254_740_995);
    // Travel the domain cannot hold saturates rather than wrapping.
    assert!(BoundNum::from(&mut i).commit_drag(anchor, INF, StoreRule::new(-INF, INF, 2)));
    assert_eq!(i, i64::MAX);
    let mut edge = i64::MIN;
    assert!(!BoundNum::from(&mut edge).commit_drag(
        Num::I64(i64::MIN),
        -3.0,
        StoreRule::new(-INF, INF, 2)
    ));
    assert_eq!(edge, i64::MIN);
}

/// A reversed pair is the same range; a degenerate pair collapses to its point; an infinite one
/// passes every finite value; a NaN bound reports the other end, so the clamp pins to a number.
#[test]
fn a_store_rule_orders_its_bounds_and_stays_usable() {
    for (min, max) in [(0.0, 10.0), (10.0, 0.0)] {
        for (value, want) in [
            (5.0, 5.0),
            (-1.0, 0.0),
            (11.0, 10.0),
            (0.0, 0.0),
            (10.0, 10.0),
        ] {
            assert_eq!(
                StoreRule::new(min, max, 2).clamp(value),
                want,
                "{min}..={max} at {value}"
            );
        }
    }
    assert_eq!(StoreRule::new(3.0, 3.0, 2).clamp(9.0), 3.0);
    let unbounded = StoreRule::new(-INF, INF, 2);
    assert_eq!(unbounded.clamp(-1.0e300), -1.0e300);
    assert_eq!(unbounded.clamp(1.0e300), 1.0e300);
    let nan_bound = StoreRule::new(f64::NAN, 4.0, 2);
    assert_eq!((nan_bound.lo, nan_bound.hi), (4.0, 4.0));
    assert_eq!(nan_bound.clamp(100.0), 4.0);
}

/// A non-finite float binding anchors a gesture at the neutral `0.0`, so a scrub of `+1.5` from
/// NaN stores `1.5` where it stored `-inf`, and from `+inf` stores `1.5` where it stuck at `+inf`;
/// [`BoundNum::stored`] still reads the bits a canceled edit writes back.
#[test]
fn bound_num_read_keeps_precision_and_anchors_a_non_finite_float_at_zero() {
    for bound in [f64::NAN, INF, -INF] {
        let mut f = bound;
        assert_eq!(BoundNum::from(&mut f).read(), Num::F64(0.0), "{bound}");
        let Num::F64(stored) = BoundNum::from(&mut f).stored() else {
            unreachable!("a float binding reads a float")
        };
        assert_eq!(stored.to_bits(), bound.to_bits(), "{bound}");
        let anchor = BoundNum::from(&mut f).read();
        assert!(BoundNum::from(&mut f).commit_drag(anchor, 1.5, StoreRule::new(-INF, INF, 2)));
        assert_eq!(f, 1.5, "{bound}");
    }

    let mut f = 2.5_f64;
    assert_eq!(BoundNum::from(&mut f).read(), Num::F64(2.5));
    let mut i = 5_i64;
    assert_eq!(BoundNum::from(&mut i).read(), Num::I64(5));
    // Widening is for visual quantities only and loses the low bit of an `i64` past 2^53.
    let mut i = 9_007_199_254_740_993_i64;
    assert_eq!(
        BoundNum::from(&mut i).read(),
        Num::I64(9_007_199_254_740_993)
    );
    assert_eq!(
        BoundNum::from(&mut i).read().widen(),
        9_007_199_254_740_992.0
    );
}

#[test]
fn bound_num_edit_text_and_parse_round_trip() {
    // Float keeps a trailing `.0` so it re-reads as a float; a fractional value survives verbatim.
    let mut f = 3.0_f64;
    assert_eq!(BoundNum::from(&mut f).edit_text().to_string(), "3.0");
    let mut f = 2.5_f64;
    let s = BoundNum::from(&mut f).edit_text().to_string();
    assert!(!parse_into(&mut f, &s, StoreRule::new(-INF, INF, 2)));
    assert_eq!(f, 2.5);

    let mut i = -42_i64;
    assert_eq!(BoundNum::from(&mut i).edit_text().to_string(), "-42");

    // Unparseable text leaves the value untouched.
    let mut i = 9_i64;
    assert!(!parse_into(&mut i, "12x", StoreRule::new(-INF, INF, 2)));
    assert_eq!(i, 9);
    assert!(parse_into(&mut i, "15", StoreRule::new(-INF, INF, 2)));
    assert_eq!(i, 15);

    // Non-finite parses are rejected even unbounded: a committed NaN would poison every scrub.
    let mut f = 7.5_f64;
    for bad in ["nan", "NaN", "inf", "-inf", "infinity"] {
        assert!(
            !parse_into(&mut f, bad, StoreRule::new(-INF, INF, 2)),
            "{bad}"
        );
        assert_eq!(f, 7.5, "{bad} must not land");
    }

    let mut i = 0_i64;
    assert!(parse_into(&mut i, "500", StoreRule::new(0.0, 100.0, 2)));
    assert_eq!(i, 100);
    let mut f = 0.0_f64;
    assert!(!parse_into(&mut f, "-3.5", StoreRule::new(0.0, 1.0, 2)));
    assert_eq!(f, 0.0);
    // A typed "-0.0" stores as +0.0.
    let mut f = 1.0_f64;
    assert!(parse_into(&mut f, "-0.0", StoreRule::new(-INF, INF, 2)));
    assert_eq!(f.to_bits(), 0.0_f64.to_bits());
}

/// The 32-bit targets share their wider twins' rules: an `i32` scrub past its range stops at
/// `i32::MAX` whatever the unbounded rule, a parse reads it back, and a store writes the
/// opening value; an `f32` snaps in `f64`, `0.1` at one decimal, then holds the nearest `f32`,
/// whose bits differ from the `f64`'s, and takes it back bit for bit.
#[test]
fn the_32_bit_targets_store_into_their_own_width() {
    let unbounded = StoreRule::new(-INF, INF, 1);
    let mut i = i32::MAX - 1;
    let opening = BoundNum::from(&mut i).stored();
    assert!(BoundNum::from(&mut i).commit_drag(opening, 10.0, unbounded));
    assert_eq!(i, i32::MAX);
    assert!(parse_into(&mut i, "-7", unbounded));
    assert_eq!(i, -7);
    assert!(BoundNum::from(&mut i).store(opening));
    assert_eq!(i, i32::MAX - 1);

    let mut f = 0.0_f32;
    assert!(BoundNum::from(&mut f).commit_value(0.123, unbounded));
    assert_eq!(f, 0.1_f32);
    assert_ne!(
        f64::from(f).to_bits(),
        0.1_f64.to_bits(),
        "an f32 holds no exact 0.1"
    );
    let snapped = BoundNum::from(&mut f).stored();
    assert_eq!(snapped, Num::F64(f64::from(0.1_f32)));
    assert!(BoundNum::from(&mut f).commit_value(2.0, unbounded));
    assert!(BoundNum::from(&mut f).store(snapped));
    assert_eq!(f.to_bits(), 0.1_f32.to_bits());
    assert_eq!(BoundNum::from(&mut f).edit_text().to_string(), "0.1");
}

/// A step grid runs from `min`, or from zero while `min` is unbounded, and stays inside the
/// bounds.
#[test]
fn a_step_grid_snaps_from_min_inside_the_bounds() {
    let grid = |min: f64, max: f64, step: f64| StoreRule::new(min, max, 2).step(Some(step));
    assert_eq!(grid(0.0, 100.0, 10.0).snapped(53.0), 50.0);
    assert_eq!(grid(0.0, 100.0, 10.0).snapped(57.0), 60.0);
    assert_eq!(grid(0.0, 100.0, 5.0).snapped(12.0), 10.0);
    assert_eq!(grid(0.0, 100.0, 5.0).snapped(13.0), 15.0);
    assert_eq!(grid(1.0, 100.0, 0.5).snapped(2.2), 2.0);
    assert_eq!(StoreRule::new(0.0, 100.0, 2).snapped(53.0), 53.0);

    // `0..=10` by 4 holds 0, 4 and 8, so 10 and 11 land on 8 (rounding alone gives 12) and -3
    // on 0; reversed, `10..=0` by 4 holds 10, 6 and 2.
    assert_eq!(grid(0.0, 10.0, 4.0).snapped(10.0), 8.0);
    assert_eq!(grid(0.0, 10.0, 4.0).snapped(11.0), 8.0);
    assert_eq!(grid(0.0, 10.0, 4.0).snapped(-3.0), 0.0);
    assert_eq!(grid(10.0, 0.0, 4.0).snapped(-1.0), 2.0);
    assert_eq!(grid(10.0, 0.0, 4.0).snapped(11.0), 10.0);
    // `0.3 / 0.1` divides to just under 3, and 0.3 is still the third step, not the second; the
    // point is the decimal 0.3, not `3.0 * 0.1 = 0.30000000000000004`. A step no decimals end
    // keeps all of its own digits.
    assert_eq!(grid(0.0, 0.3, 0.1).snapped(0.3), 0.3);
    assert_ne!(3.0 * 0.1, 0.3);
    assert_eq!(grid(0.0, 1.0, 1.0 / 3.0).snapped(0.3), 1.0 / 3.0);
    // The bound and the anchor round too, which a short span does not show: `4.6 - 4.2` is 0.4 less
    // seven ulps of it, still four steps of 0.1.
    assert_eq!(grid(4.2, 4.6, 0.1).snapped(9.0), 4.6);
    assert_eq!(grid(3.1, 4.1, 0.1).snapped(9.0), 4.1);
    assert_eq!(grid(4.6, 4.2, 0.1).snapped(0.0), 4.2);
    // That allowance is an ulp of the span, not of the count: half a step past `1e12` whole
    // steps is no whole count, so the last grid value is `1e12`, not `1e12 + 1` past the end.
    assert_eq!(grid(0.0, 1e12 + 0.5, 1.0).snapped(2e12), 1e12);

    // Unbounded below, the grid runs from zero: by 0.5, 1.3 lands on 1.5; under a max of 7 by
    // 2, 9 lands on 6, the last grid value inside.
    assert_eq!(grid(-INF, INF, 0.5).snapped(1.3), 1.5);
    assert_eq!(grid(-INF, 7.0, 2.0).snapped(9.0), 6.0);
    assert_eq!(grid(-INF, 7.0, 2.0).snapped(-9.2), -10.0);
    // So does one whose `min` swallows the step: `5.1 - f64::MIN` holds no 5.1.
    assert_eq!(grid(f64::MIN, f64::MAX, 0.5).snapped(5.1), 5.0);
    // Decimals reach 1e-15: a step under it keeps its sum, where rounding took each point to 0.
    assert_eq!(grid(0.0, 1e-18, 1e-19).snapped(3.2e-19), 3.0 * 1e-19);
}

/// A grid of whole numbers steps an integer exactly past 2^53, where an `f64` holds every other
/// number, and keeps the fraction of a move: by 4, 1.6 is nearer 0 and 2.4 nearer 4. Travel past
/// the domain stops at its last grid value.
#[test]
fn an_integer_on_a_whole_grid_is_exact() {
    const ODD: i64 = (1 << 53) + 1;
    let by_one = StoreRule::new(-INF, INF, 0).step(Some(1.0));
    for (offset, want) in [(1.0, ODD + 1), (-1.0, ODD - 1), (0.0, ODD), (0.4, ODD)] {
        let mut i = ODD;
        BoundNum::from(&mut i).commit_drag(Num::I64(ODD), offset, by_one);
        assert_eq!(i, want, "{offset}");
    }
    let mut i = 0_i64;
    assert!(parse_into(&mut i, "9007199254740993", by_one));
    assert_eq!(i, ODD);

    let by_four = StoreRule::new(0.0, 10.0, 0).step(Some(4.0));
    for (value, want) in [(1.6, 0), (2.4, 4), (9.9, 8), (-3.0, 0)] {
        let mut i = 4_i64;
        BoundNum::from(&mut i).commit_value(value, by_four);
        assert_eq!(i, want, "{value}");
    }

    let by_ten = StoreRule::new(-INF, INF, 0).step(Some(10.0));
    let mut i = 0_i64;
    for (offset, want) in [
        (INF, 9_223_372_036_854_775_800),
        (1e300, 9_223_372_036_854_775_800),
        (-1e300, -9_223_372_036_854_775_800),
    ] {
        BoundNum::from(&mut i).commit_drag(Num::I64(0), offset, by_ten);
        assert_eq!(i, want, "{offset}");
    }
    let mut narrow = 0_i32;
    assert!(parse_into(&mut narrow, "9000000000", by_ten));
    assert_eq!(narrow, 2_147_483_640, "an i32's own last grid value");
    BoundNum::from(&mut i).commit_drag(Num::I64(0), -1e300, by_one);
    assert_eq!(i, i64::MIN, "by 1 the domain's end is a grid value");

    // The whole domain as a range is no other grid: its `min`, -2^63, is too far off for an `f64`
    // to step from by 1.
    let domain = StoreRule::new(i64::MIN as f64, -(i64::MIN as f64), 0).step(Some(1.0));
    for (from, want) in [(5, 6), (ODD, ODD + 1), (i64::MIN, i64::MIN + 1)] {
        let mut i = from;
        BoundNum::from(&mut i).commit_drag(Num::I64(from), 1.0, domain);
        assert_eq!(i, want, "{from}");
    }
    // By 2^11 it is not, and -2^63 is a grid value an `i64` holds: from there to 2048 past it.
    let coarse = StoreRule::new(i64::MIN as f64, INF, 0).step(Some(2048.0));
    let mut i = i64::MIN;
    BoundNum::from(&mut i).commit_drag(Num::I64(i64::MIN), 2047.0, coarse);
    assert_eq!(i, i64::MIN + 2048);
}

/// Space around a typed number is dropped, as a cell copied from a table brings it, with a step
/// grid and without.
#[test]
fn a_parse_drops_the_space_around_a_number() {
    for step in [None, Some(4.0)] {
        let rule = StoreRule::new(-INF, INF, 2).step(step);
        for text in ["12 ", " 12", "\t12 "] {
            let (mut i, mut f) = (0_i64, 0.0_f64);
            assert!(parse_into(&mut i, text, rule), "{text:?}");
            assert!(parse_into(&mut f, text, rule), "{text:?}");
            assert_eq!((i, f), (12, 12.0), "{text:?} by {step:?}");
        }
    }
}

/// Every write lands on the grid: a scrub of an integer by 2.6 from 10 under a grid of 5 is
/// 12.6, nearest 15; a typed 23 is 25 and a typed 2.4 on a float is 2.5. No decimals round a
/// float off the grid.
#[test]
fn every_write_lands_on_the_step_grid() {
    let by_five = StoreRule::new(0.0, 100.0, 2).step(Some(5.0));
    let mut i = 10_i64;
    assert!(BoundNum::from(&mut i).commit_drag(Num::I64(10), 2.6, by_five));
    assert_eq!(i, 15);
    assert!(parse_into(&mut i, "23", by_five));
    assert_eq!(i, 25);
    assert!(
        !parse_into(&mut i, "2.5", by_five),
        "an integer parses whole"
    );
    assert_eq!(i, 25);

    // A step finer than the decimals keeps its point: by 0.125 at 2 decimals a scrub to 0.12
    // and a typed 0.13 both store 0.125, which rounding to 2 decimals took off the grid to 0.13.
    let by_eighth = StoreRule::new(0.0, 1.0, 2).step(Some(0.125));
    let mut fine = 0.0_f64;
    assert!(BoundNum::from(&mut fine).commit_drag(Num::F64(0.0), 0.12, by_eighth));
    assert_eq!(fine, 0.125);
    let mut fine_f32 = 0.0_f32;
    assert!(parse_into(&mut fine_f32, "0.13", by_eighth));
    assert_eq!(fine_f32, 0.125);

    let mut f = 0.0_f64;
    let by_half = StoreRule::new(-INF, INF, 2).step(Some(0.5));
    assert!(parse_into(&mut f, "2.4", by_half));
    assert_eq!(f, 2.5);
    assert!(!parse_into(&mut f, "nan", by_half));
    assert_eq!(f, 2.5);
}

/// A range outside the slot's own stores the slot's end nearest it, typed, asked for by an end key
/// or on a step grid: an `i32` over `3e9..=4e9` is its maximum and over the mirrored range its
/// minimum.
#[test]
fn a_range_outside_the_slot_stores_its_nearest_end() {
    for (min, max, want) in [(3e9, 4e9, i32::MAX), (-4e9, -3e9, i32::MIN)] {
        for step in [None, Some(10.0)] {
            let rule = StoreRule::new(min, max, 0).step(step);
            let mut i = 5_i32;
            assert!(parse_into(&mut i, "7", rule), "{min} by {step:?}");
            assert_eq!(i, want, "typed, {min} by {step:?}");
            i = 5;
            assert!(BoundNum::from(&mut i).commit_value(min, rule));
            assert_eq!(i, want, "Home, {min} by {step:?}");
        }
    }
    let mut f = 0.0_f32;
    let rule = StoreRule::new(1e300, 1e301, 0);
    assert!(BoundNum::from(&mut f).commit_value(1e300, rule));
    assert_eq!(f, f32::MAX);
}

/// A typed number past what the target holds is the nearest it does, where the parse of an integer
/// past `i64` and of a float past `f64` alike hold no number.
#[test]
fn a_typed_overflow_is_the_nearest_number_the_target_holds() {
    let rule = StoreRule::new(-INF, INF, 2);
    for (text, small, large) in [
        ("99999999999999999999", i32::MAX, i64::MAX),
        ("9223372036854775808", i32::MAX, i64::MAX),
        ("-99999999999999999999", i32::MIN, i64::MIN),
        ("-9223372036854775809", i32::MIN, i64::MIN),
    ] {
        let (mut i, mut j) = (0_i32, 0_i64);
        assert!(parse_into(&mut i, text, rule), "{text}");
        assert!(parse_into(&mut j, text, rule), "{text}");
        assert_eq!((i, j), (small, large), "{text}");
    }
    for (text, single, double) in [
        ("1e999", f32::MAX, f64::MAX),
        ("-1e999", f32::MIN, f64::MIN),
    ] {
        let (mut f, mut g) = (0.0_f32, 0.0_f64);
        assert!(parse_into(&mut f, text, rule), "{text}");
        assert!(parse_into(&mut g, text, rule), "{text}");
        assert_eq!((f, g), (single, double), "{text}");
    }
    let (mut f, mut g) = (0.0_f32, f64::MAX);
    assert!(parse_into(&mut f, "1e300", rule));
    assert_eq!(f, f32::MAX, "an f64 past an f32");
    assert!(!BoundNum::from(&mut g).commit_drag(Num::F64(f64::MAX), f64::MAX, rule));
    assert_eq!(g, f64::MAX, "a sum past an f64");
}

/// A step or a page goes the way it is asked or nowhere. With a last grid value short of the
/// bound, more from past it lies back: 255 over 0..=255 by 10 has 250 as its nearest, and 10 over
/// 0..=10 by 4 has 8. An integer's grid starts on its first whole number, 1 over 0.5..=10, so its
/// arrows move by 1 and stop there; a reversed range's starts on its first too, 10 over 10..=0.5.
#[test]
fn a_step_never_moves_a_value_the_wrong_way() {
    let step = |from: i64, min: f64, max: f64, by: f64, steps: i32| {
        let mut i = from;
        let keys = TravelRule {
            step: by,
            page: by,
            min,
            max,
        };
        let travel = Travel {
            steps,
            pages: 0,
            end: None,
        };
        let rule = StoreRule::new(min, max, 0).step(Some(by));
        let moved = BoundNum::from(&mut i).commit_travel(travel, keys, rule);
        assert_eq!(
            moved,
            i != from,
            "{from} over {min}..={max} by {by}, {steps}"
        );
        i
    };
    for (from, min, max, by, up, down) in [
        (255, 0.0, 255.0, 10.0, 255, 250),
        (250, 0.0, 255.0, 10.0, 250, 240),
        (10, 0.0, 10.0, 4.0, 10, 8),
        (2, 0.5, 10.0, 1.0, 3, 1),
        (1, 0.5, 10.0, 1.0, 2, 1),
        (10, 10.5, 0.5, 1.0, 10, 9),
        (1, 10.5, 0.5, 1.0, 2, 1),
    ] {
        assert_eq!(step(from, min, max, by, 1), up, "{from} over {min}..={max}");
        assert_eq!(
            step(from, min, max, by, -1),
            down,
            "{from} over {min}..={max}"
        );
    }
}

/// An arrow moves by the step whatever the decimals, at least 1 on an integer; with no step by
/// `free` in whole units of the last decimal, at least one, so 0.015 at two is 0.02 and a move back
/// ends where the first began.
#[test]
fn an_arrow_moves_by_the_step_or_a_unit() {
    let (mut i, mut f) = (0_i64, 0.0_f64);
    for (step, free, decimals, whole, real) in [
        (Some(0.001), 0.0, 2, 1.0, 0.001),
        (Some(0.5), 3.0, 0, 1.0, 0.5),
        (Some(2.5), 0.0, 2, 2.5, 2.5),
        (None, 0.0, 2, 1.0, 0.01),
        (None, 3.0, 2, 3.0, 3.0),
        (None, 0.015, 2, 1.0, 0.02),
        (None, 2.6, 0, 3.0, 3.0),
    ] {
        let of = |num: BoundNum<'_>| num.arrow_step(step, free, decimals);
        assert_eq!(of(BoundNum::from(&mut i)), whole, "{step:?} {free}");
        assert_eq!(of(BoundNum::from(&mut f)), real, "{step:?} {free}");
    }
}
