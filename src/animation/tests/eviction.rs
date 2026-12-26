//! Which rows the per-frame sweep drops.

use crate::animation::AnimationMap;
use crate::animation::animation_map_typed::AnimationClock;
use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_slot::AnimationSlot;
use crate::animation::animation_spec::AnimationSpec;
use crate::animation::pass_stamp::PassStamp;
use crate::animation::tests::support;
use crate::primitives::color::RgbaF32;
use crate::primitives::math::animatable::Animatable;
use glam::Vec2;

/// One tick of `slot` under `id` on render frame `frame`; the value it reads.
fn tick<T: Animatable>(
    map: &mut AnimationMap,
    frame: u64,
    id: &'static str,
    slot: &'static str,
    target: T,
) -> T {
    let mut request =
        AnimationRequest::new(support::widget_id(id), AnimationSlot::new(slot), target);
    let clock = AnimationClock {
        dt: 0.016,
        stamp: PassStamp::new(frame, 1),
    };
    let _ = map.animate(&mut request, AnimationSpec::FAST, clock);
    request.target
}

/// A sweep keeps exactly the rows its pass ticked, in every typed map: a slot its caller stops
/// asking for drops with its widget still recorded, a map that drains is dropped, and a row
/// ticked again after its eviction starts fresh at its target.
#[test]
fn a_sweep_keeps_the_rows_its_pass_ticked() {
    let mut map = AnimationMap::default();
    let rows = |m: &mut AnimationMap| {
        [
            m.row_count::<f32>(),
            m.row_count::<Vec2>(),
            m.row_count::<RgbaF32>(),
        ]
    };

    tick(&mut map, 1, "a", "x", 1.0_f32);
    tick(&mut map, 1, "a", "y", 2.0_f32);
    tick(&mut map, 1, "a", "x", Vec2::ONE);
    let red = RgbaF32::srgb(1.0, 0.0, 0.0);
    assert_eq!(tick(&mut map, 1, "a", "x", red), red, "a first tick snaps");
    tick(&mut map, 1, "b", "x", 9.0_f32);
    map.sweep(PassStamp::new(1, 1));
    assert_eq!(rows(&mut map), [3, 1, 1], "frame 1 ticked every row");

    tick(&mut map, 2, "a", "x", 1.0_f32);
    tick(&mut map, 2, "b", "x", 9.0_f32);
    map.sweep(PassStamp::new(2, 1));
    assert_eq!(
        rows(&mut map),
        [2, 0, 0],
        "`a`'s slot `y` and the two other maps drop"
    );

    map.sweep(PassStamp::new(3, 1));
    assert!(
        map.is_empty(),
        "frame 3 ticked nothing, so no typed map is kept"
    );

    // Kept, `y` would move from 2 toward 99. Evicted, its first tick snaps to 99.
    assert_eq!(tick(&mut map, 4, "a", "y", 99.0_f32), 99.0);
}

/// The pass that was shown decides: 500 at rest, then a frame whose first pass asks for 500 under a
/// moving spec and whose second lands on 0 at once. The row goes with that frame, so the next asks
/// for 0 and rests there; kept, it would jump back to 500 and slide.
#[test]
fn a_row_only_the_first_pass_ticked_does_not_outlive_the_second() {
    let mut map = AnimationMap::default();
    let tick = |map: &mut AnimationMap, stamp, target: f32, spec| {
        let mut request =
            AnimationRequest::new(support::widget_id("a"), AnimationSlot::new("x"), target);
        let settled = map.animate(&mut request, spec, AnimationClock { dt: 0.016, stamp });
        (request.target, settled)
    };
    let [first, second] = [1, 2].map(|pass| PassStamp::new(2, pass));
    let rest = PassStamp::new(1, 1);
    assert_eq!(
        tick(&mut map, rest, 500.0, AnimationSpec::FAST),
        (500.0, true)
    );
    map.sweep(rest);
    assert_eq!(
        tick(&mut map, first, 500.0, AnimationSpec::FAST),
        (500.0, true)
    );
    assert_eq!(
        tick(&mut map, second, 0.0, AnimationSpec::SNAP),
        (0.0, true)
    );
    map.sweep(second);
    assert!(map.is_empty());
    let next = PassStamp::new(3, 1);
    assert_eq!(tick(&mut map, next, 0.0, AnimationSpec::FAST), (0.0, true));
}
