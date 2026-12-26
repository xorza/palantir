//! The spring transition: closed-form agreement, independence from frame
//! partitioning, and row settling.

use crate::animation::animation_key::AnimationKey;
use crate::animation::animation_map_typed::{AnimationClock, AnimationMapTyped};
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationMotion;
use crate::animation::animation_spec::AnimationSpec;
use crate::animation::easing::Easing;
use crate::animation::pass_stamp::PassStamp;
use crate::animation::spring::Spring;
use crate::animation::tests::support::{self, Release, SLOT};
use crate::primitives::color::RgbaF32;
use crate::primitives::math::animatable::Animatable;
use crate::primitives::math::domain;
use crate::primitives::math::libm_ext::Libm;

/// Accepted springs stay finite and settle on the step the closed form names. Step
/// 0 is the change's frame.
#[test]
fn validated_springs_remain_finite_and_settle() {
    let cases = [
        ("minimum-decay", AnimationSpec::spring(1.0, 2.0), 488),
        ("default", AnimationSpec::SPRING, 39),
        (
            "stiff, critically damped",
            AnimationSpec::spring(1_000_000.0, 2_000.0),
            2,
        ),
    ];
    let dts = [0.1, 1.0 / 60.0, 0.0042, 0.033];

    for (label, spec, expected) in cases {
        let AnimationMotion::Spring(spring) = spec.motion else {
            unreachable!("every case is a spring");
        };
        let release = Release {
            spring,
            distance: 500.0,
            eps: 1e-4,
        };
        assert_eq!(
            release.settle_step(|n| dts[n as usize % dts.len()]),
            expected,
            "{label}: closed form",
        );
        let mut map = AnimationMapTyped::<f32>::default();
        let id = support::widget_id(label);
        let _ = map.step(AnimationRequest::new(id, SLOT, 400.0), spec, dts[0]);
        let mut settled_at = None;
        for i in 0..4_000_u32 {
            let result = map.step(
                AnimationRequest::new(id, SLOT, -100.0),
                spec,
                dts[i as usize % dts.len()],
            );
            let row = &map.rows[&(id, SLOT)];
            if result.settled {
                assert_eq!(result.value, -100.0, "{label} did not snap to target");
                assert!(row.motion.is_none(), "{label} retained its motion");
                settled_at = Some(i);
                break;
            }
            let velocity = *support::spring_velocity(row);
            assert!(
                result.value.is_finite() && velocity.is_finite(),
                "{label} became non-finite at step {i}: {row:?}",
            );
        }
        assert_eq!(settled_at, Some(expected), "{label}");
    }
}

/// The three damping regimes against an independent solution of `x'' + c·x' + k·x =
/// 0`, plus a stiff overdamped corner where a textbook `e^(-h·t)·cosh(ψ·t)`
/// overflows `f64`. Released from rest at `x₀ = 1`; expected values are
/// hand-evaluated per regime.
#[test]
fn closed_form_matches_the_analytic_solution_in_every_damping_regime() {
    let cases = [
        ("underdamped", 5.0, 2.0, 0.976_682_66, -0.449_408_62),
        ("critically damped", 100.0, 20.0, 0.735_758_9, -3.678_794_4),
        ("overdamped", 4.0, 5.0, 0.983_009_9, -0.312_689_84),
        (
            "stiff overdamped",
            1.0e6,
            20_000.0,
            0.006_670_589,
            -0.334_367_46,
        ),
        (
            "slow root of 1/s",
            1.0e17,
            1.0e17,
            0.904_837_4,
            -0.904_837_4,
        ),
    ];
    for (label, stiffness, damping, expect_pos, expect_velocity) in cases {
        let spring = Spring { stiffness, damping };
        assert!(
            spring.is_valid(),
            "{label}: fixture must be an accepted spring",
        );
        let step = spring.step(&1.0_f32, &0.0, 0.1);
        assert!(!step.settled, "{label}: a unit displacement is not settled");
        domain::test_internals::assert_close(
            step.offset,
            expect_pos,
            1e-6,
            "f32 transition coefficients against the analytic position",
        );
        domain::test_internals::assert_close(
            step.velocity,
            expect_velocity,
            1e-5,
            "f32 transition coefficients against the analytic velocity, \
             which the stiffness scales",
        );
    }
}

/// For a held target, travel over an interval is independent of how frames
/// partition it; a substepped Euler integrator fails this.
#[test]
fn travel_does_not_depend_on_how_the_frames_partition_it() {
    let spring = Spring::DEFAULT;
    let travel = |steps: u32| {
        let dt = 0.1 / steps as f32;
        let mut cur = 300.0_f32;
        let mut velocity = 0.0_f32;
        for _ in 0..steps {
            let step = spring.step(&cur, &velocity, dt);
            assert!(
                !step.settled,
                "fixture must stay in flight for the whole 0.1s"
            );
            cur = step.offset;
            velocity = step.velocity;
        }
        cur
    };
    let once = travel(1);
    // `(170, 26)` has ψ = 1: 300 px becomes ≈ 187 px after 0.1 s, still in flight.
    assert!((185.0..190.0).contains(&once), "fixture sanity: got {once}");
    for steps in [2, 10, 100] {
        let split = travel(steps);
        domain::test_internals::assert_close(
            split,
            once,
            0.01,
            "each step rounds its f32 coefficients, so the products drift \
             by a few ulps per step at 187 px",
        );
    }
}

/// Critical damping is the `ψ = 0` point of the exponential branch, so the
/// transition is continuous across `damping = 2√stiffness` with no epsilon-wide
/// seam.
#[test]
fn the_critically_damped_boundary_has_no_seam() {
    let stiffness = 100.0_f32;
    let at = |damping: f32| {
        Spring { stiffness, damping }
            .step(&1.0_f32, &0.0, 0.1)
            .offset
    };
    let critical = at(20.0);
    for offset in [1e-3, 1e-4, 1e-5] {
        let under = at(20.0 - offset);
        let over = at(20.0 + offset);
        // Near critical, x(0.1) moves about 0.0061 per unit of damping; a seam
        // would hold its width as the offset shrinks.
        let bound = 0.007 * f64::from(offset) + 6e-8;
        let why = "the damping offset times the slope, plus an ulp";
        domain::test_internals::assert_close(under, critical, bound, why);
        domain::test_internals::assert_close(over, critical, bound, why);
    }
}

#[test]
fn spring_parameters_change_trajectory() {
    let mut default_map = AnimationMapTyped::<f32>::default();
    let mut custom_map = AnimationMapTyped::<f32>::default();
    let id = support::widget_id("spring-parameters");
    let custom = AnimationSpec::spring(100.0, 15.0);
    let _ = default_map.step(
        AnimationRequest::new(id, SLOT, 0.0),
        AnimationSpec::SPRING,
        0.016,
    );
    let _ = custom_map.step(AnimationRequest::new(id, SLOT, 0.0), custom, 0.016);
    let _ = default_map.step(
        AnimationRequest::new(id, SLOT, 1.0),
        AnimationSpec::SPRING,
        0.016,
    );
    let _ = custom_map.step(AnimationRequest::new(id, SLOT, 1.0), custom, 0.016);
    let default = default_map
        .step(
            AnimationRequest::new(id, SLOT, 1.0),
            AnimationSpec::SPRING,
            0.016,
        )
        .value;
    let custom = custom_map
        .step(AnimationRequest::new(id, SLOT, 1.0), custom, 0.016)
        .value;
    assert_ne!(default, custom);
}

/// `MAX_ANIMATION_DT` must not throw the value past its endpoints: one Euler step at `dt = 0.1`
/// with `(170, 26)` overshoots negative, which a `Sizing::fixed` refuses.
#[test]
fn spring_step_at_max_dt_stays_bounded() {
    let mut map = AnimationMapTyped::<f32>::default();
    let id = support::widget_id("a");
    let _ = map.step(
        AnimationRequest::new(id, SLOT, 400.0),
        AnimationSpec::SPRING,
        0.016,
    );
    let r = map.step(
        AnimationRequest::new(id, SLOT, 80.0),
        AnimationSpec::SPRING,
        0.1,
    );
    assert_eq!(r.value, 400.0);
    let r = map.step(
        AnimationRequest::new(id, SLOT, 80.0),
        AnimationSpec::SPRING,
        0.1,
    );
    // Released 320 px out, `(170, 26)` has h = 13, ω = 1: `80 + 320·e^(-1.3)(cos
    // 0.1 + 13 sin 0.1)` ≈ 279.96.
    let t = f64::from(0.1f32);
    let expected = 80.0 + 320.0 * (-13.0 * t).libm_exp() * (t.libm_cos() + 13.0 * t.libm_sin());
    domain::test_internals::assert_close(r.value, expected, 1e-4, "a few f32 ulps at 280");
}

/// A frame may run `build` twice; the integrator advances once a frame.
/// A pass B retarget still takes effect without another `dt`.
#[test]
fn second_tick_in_same_frame_does_not_double_advance() {
    let mut map = AnimationMapTyped::<f32>::default();
    let id = support::widget_id("a");
    let frame = 42;

    let _ = map.ticked(
        AnimationRequest::new(id, SLOT, 0.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame - 2, 1),
        },
    );

    let from_rest_a = map.ticked(
        AnimationRequest::new(id, SLOT, 1.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame - 1, 1),
        },
    );
    let from_rest_b = map.ticked(
        AnimationRequest::new(id, SLOT, 1.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame - 1, 2),
        },
    );
    assert_eq!((from_rest_a.value, from_rest_b.value), (0.0, 0.0));

    let pass_a = map.ticked(
        AnimationRequest::new(id, SLOT, 1.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame, 1),
        },
    );
    let eased = Easing::OutCubic.apply(0.016 / 0.12);
    assert_eq!(pass_a.value, eased, "FAST: 16 ms of 120 ms, out-cubic");
    let pass_a_cur = pass_a.value;
    let pass_a_elapsed = support::duration_motion(&map.rows[&(id, SLOT)]).elapsed;

    let pass_b = map.ticked(
        AnimationRequest::new(id, SLOT, 1.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame, 2),
        },
    );
    assert_eq!(
        pass_b.value, pass_a_cur,
        "pass B of one frame must not advance current",
    );
    assert_eq!(
        support::duration_motion(&map.rows[&(id, SLOT)]).elapsed,
        pass_a_elapsed,
        "pass B of one frame must not advance elapsed",
    );

    let pass_b_retarget = map.ticked(
        AnimationRequest::new(id, SLOT, 5.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame, 2),
        },
    );
    assert_eq!(
        pass_b_retarget.value, pass_a_cur,
        "retargeting in pass B updates segment but doesn't re-step",
    );
    assert_eq!(map.rows[&(id, SLOT)].target, 5.0);
    assert_eq!(
        *support::duration_motion(&map.rows[&(id, SLOT)]).start_offset,
        pass_a_cur - 5.0
    );

    let next = map.ticked(
        AnimationRequest::new(id, SLOT, 5.0),
        AnimationSpec::FAST,
        AnimationClock {
            dt: 0.016,
            stamp: PassStamp::new(frame + 1, 1),
        },
    );
    assert_eq!(
        next.value,
        pass_a_cur + (5.0 - pass_a_cur) * eased,
        "next frame eases 16 ms toward 5.0 from pass A's current",
    );
}

/// A retarget keeps the velocity, along the motion or against it, so the value moves on
/// without a kink; zeroing an opposing one would stop it dead for a frame.
#[test]
fn spring_retarget_keeps_its_velocity() {
    let mut map = AnimationMapTyped::<f32>::default();
    for (label, new_target) in [("along", 2.0), ("against", -1.0)] {
        let id = support::widget_id(label);
        let _ = map.step(
            AnimationRequest::new(id, SLOT, 0.0),
            AnimationSpec::SPRING,
            0.016,
        );
        for _ in 0..3 {
            let _ = map.step(
                AnimationRequest::new(id, SLOT, 1.0),
                AnimationSpec::SPRING,
                0.016,
            );
        }
        let before = *support::spring_velocity(&map.rows[&(id, SLOT)]);
        assert!(before > 0.0, "{label}: precondition, moving toward 1.0");
        let _ = map.step(
            AnimationRequest::new(id, SLOT, new_target),
            AnimationSpec::SPRING,
            0.0,
        );
        assert_eq!(
            *support::spring_velocity(&map.rows[&(id, SLOT)]),
            before,
            "{label}"
        );
    }
}

/// The settle bound is the spring's energy `x² + v²/k` in the type's own tolerance:
/// no later swing can leave it.
///
/// - `f32` settles at 1e-4: 0.5e-4 displacement is in; speed `√170·0.9e-4` swings
///   0.9e-4, in; `1.1e-4` out; 0.8e-4 plus a 0.8e-4 swing is `0.8² + 0.8² = 1.28 >
///   1`, out.
/// - `RgbaF32` settles at 2^-14 ≈ 6.10e-5 in motion space, so 5e-5 is in on a color and
///   8e-5 is out on a color, in on an `f32`. A color crossing its target at 0.05/s swings
///   `0.05/√300 ≈ 2.9e-3` and stays out.
#[test]
fn settling_waits_for_the_swing_to_fall_under_the_type_tolerance() {
    // The bound reads the stiffness alone.
    let spring = |stiffness| Spring {
        stiffness,
        damping: 26.0,
    };
    let k = 170.0_f32;
    for (label, x, v, settled) in [
        ("small offset", 0.5e-4, 0.0, true),
        ("small swing", 0.0, k.sqrt() * 0.9e-4, true),
        ("large swing", 0.0, k.sqrt() * 1.1e-4, false),
        ("both near", 0.8e-4, k.sqrt() * 0.8e-4, false),
        ("f32 past a color's tolerance", 8e-5, 0.0, true),
    ] {
        assert_eq!(spring(k).within_settle_eps(&x, &v), settled, "{label}");
    }
    let red = |r: f32| RgbaF32::new(r, 0.0, 0.0, 0.0);
    assert!(
        spring(k).within_settle_eps(&red(5e-5), &red(0.0)),
        "a color at 5e-5"
    );
    assert!(
        !spring(k).within_settle_eps(&red(8e-5), &red(0.0)),
        "a color at 8e-5"
    );
    assert!(
        !spring(300.0).within_settle_eps(&red(0.0), &red(0.05)),
        "a bouncy color crossing its target",
    );
}

/// A spring stepped at a 240 Hz frame's delta settles exactly on its target on the closed form's
/// step. Near 400 an f32 ulp is 3e-5, so feeding the rounded value back stalled ~3e-4 short; the
/// row steps its offset from the target instead, so the frame clock spends every delta whole.
#[test]
fn a_spring_at_a_short_frame_settles_on_its_target() {
    const DT: f32 = 1.0 / 240.0;
    let mut map = AnimationMapTyped::<f32>::default();
    let id = support::widget_id("substep");
    let _ = map.step(
        AnimationRequest::new(id, SLOT, 80.0),
        AnimationSpec::SPRING,
        DT,
    );
    let mut settled_at = None;
    for step in 0..600 {
        let r = map.step(
            AnimationRequest::new(id, SLOT, 400.0),
            AnimationSpec::SPRING,
            DT,
        );
        if r.settled {
            assert_eq!(r.value, 400.0);
            settled_at = Some(step);
            break;
        }
    }
    let release = Release {
        spring: Spring::DEFAULT,
        distance: 320.0,
        eps: 1e-4,
    };
    let step = release.settle_step(|_| DT);
    assert_eq!(settled_at, Some(step));
}

#[test]
fn color_spring_converges_to_target() {
    let mut map = AnimationMapTyped::<RgbaF32>::default();
    let id = support::widget_id("a");
    let start = RgbaF32::srgb(0.0, 0.0, 0.0);
    let target = RgbaF32::srgb(1.0, 0.5, 0.25);
    let _ = map.step(
        AnimationRequest::new(id, SLOT, start),
        AnimationSpec::SPRING,
        0.016,
    );
    let mut last = start;
    let mut settled_at = None;
    for i in 0..600 {
        let r = map.step(
            AnimationRequest::new(id, SLOT, target),
            AnimationSpec::SPRING,
            0.016,
        );
        last = r.value;
        if r.settled {
            settled_at = Some(i);
            break;
        }
    }
    let distance = f64::from(
        target
            .to_motion()
            .sub(&start.to_motion())
            .magnitude_squared(),
    )
    .sqrt();
    let step = Release {
        spring: Spring::DEFAULT,
        distance,
        eps: 1.0 / 16384.0,
    }
    .settle_step(|_| 0.016);
    assert_eq!(step, 59);
    assert_eq!(settled_at, Some(step));
    assert_eq!(last, target, "a settled spring snaps to its target");
}

#[test]
fn solid_brush_spring_matches_color_trajectory() {
    use crate::primitives::brush::Brush;

    let mut color_map = AnimationMapTyped::<RgbaF32>::default();
    let mut brush_map = AnimationMapTyped::<Brush>::default();
    let color_id = support::widget_id("solid-color-trajectory");
    let brush_id = support::widget_id("solid-brush-trajectory");
    let start = RgbaF32::srgba(0.1, 0.2, 0.3, 0.4);
    let target = RgbaF32::srgba(0.9, 0.7, 0.5, 0.8);
    let _ = color_map.step(
        AnimationRequest::new(color_id, SLOT, start),
        AnimationSpec::SPRING,
        0.0,
    );
    let _ = brush_map.step(
        AnimationRequest::new(brush_id, SLOT, Brush::Solid(start)),
        AnimationSpec::SPRING,
        0.0,
    );

    let mut settled_at = None;
    for i in 0..600 {
        let color = color_map.step(
            AnimationRequest::new(color_id, SLOT, target),
            AnimationSpec::SPRING,
            0.016,
        );
        let brush = brush_map.step(
            AnimationRequest::new(brush_id, SLOT, Brush::Solid(target)),
            AnimationSpec::SPRING,
            0.016,
        );
        assert_eq!(brush.value.as_solid(), Some(color.value));
        assert_eq!(brush.settled, color.settled);
        if brush.settled {
            settled_at = Some(i);
            break;
        }
    }
    let distance = f64::from(
        target
            .to_motion()
            .sub(&start.to_motion())
            .magnitude_squared(),
    )
    .sqrt();
    let step = Release {
        spring: Spring::DEFAULT,
        distance,
        eps: 1.0 / 16384.0,
    }
    .settle_step(|_| 0.016);
    // A color springs in motion space, so the distance is between the premultiplied Oklab colors.
    assert_eq!(step, 58);
    assert_eq!(settled_at, Some(step), "both settle on the same frame");
}

/// A target that a later pass of a row's first frame moves is where the row starts, as no frame
/// showed the one before it: 0 then 1 in one frame rests on 1. A change in the next frame is a
/// motion, which shows the 1 it leaves.
#[test]
fn a_row_moved_in_its_first_frame_starts_there() {
    let mut map = AnimationMapTyped::<f32>::default();
    let id = support::widget_id("first-frame");
    for (render_frame_idx, target, want) in [
        (1, 0.0, (0.0, true)),
        (1, 1.0, (1.0, true)),
        (1, 1.0, (1.0, true)),
        (2, 2.0, (1.0, false)),
        (2, 3.0, (1.0, false)),
    ] {
        let got = map.ticked(
            AnimationRequest::new(id, SLOT, target),
            AnimationSpec::FAST,
            AnimationClock {
                dt: 0.016,
                stamp: PassStamp::new(render_frame_idx, 1),
            },
        );
        assert_eq!(
            (got.value, got.settled),
            want,
            "frame {render_frame_idx}, target {target}"
        );
    }

    // The row takes the last pass's key too: a new target under that key is followed at rest.
    let id = support::widget_id("first-frame-key");
    for (render_frame_idx, key, target) in [(1, 1_u8, 0.0), (1, 2, 1.0), (2, 2, 5.0)] {
        let got = map.ticked(
            AnimationRequest::new(id, SLOT, target).with_key(AnimationKey::of(key)),
            AnimationSpec::FAST,
            AnimationClock {
                dt: 0.016,
                stamp: PassStamp::new(render_frame_idx, 1),
            },
        );
        assert_eq!((got.value, got.settled), (target, true), "key {key}");
    }
}
