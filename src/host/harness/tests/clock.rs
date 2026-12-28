//! The two clocks, and the step sizes that would silently clamp.

use std::cell;

use crate::driver::agent_window::AgentWindow;
use crate::host::harness::tests::support::{self, INSIDE, SURFACE};
use crate::host::harness::*;
use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::input::test_internals::Heard;
use crate::internals::panic_probe;
use crate::internals::recorded_app;
use crate::ui::internals::Ui;
use crate::ui::resources::UiResources;

#[test]
fn one_clock_stamps_both_frames_and_input() {
    // Time is frozen unless advanced, so two clicks at one point are a double-click until
    // `advance` separates them.
    const LEFT: PointerButton = PointerButton::Left;
    const ONCE: [Heard; 2] = [Heard::Press(LEFT, 1), Heard::Click(LEFT, 1)];
    const AGAIN: [Heard; 3] = [Heard::Press(LEFT, 2), Heard::Click(LEFT, 2), Heard::Double];
    let mut harness = Harness::acting(SURFACE);
    harness.prime(2, support::heard);

    harness.click(INSIDE);
    assert_eq!(harness.acts(support::heard), ONCE);
    harness.click(INSIDE);
    assert_eq!(harness.acts(support::heard), AGAIN, "the clock is frozen");

    harness.advance_past_double_click();
    harness.click(INSIDE);
    assert_eq!(harness.acts(support::heard), ONCE, "the run restarts");

    // An advance reaches input timing with no frame to publish it.
    harness.advance(DOUBLE_CLICK_INTERVAL * 2);
    harness.click(INSIDE);
    assert_eq!(harness.acts(support::heard), ONCE);

    let parked = harness.time + DOUBLE_CLICK_INTERVAL * 2;
    harness.set_time(parked).frame(support::heard);
    assert_eq!(harness.time, parked, "set_time parks the clock absolutely");
    harness.click(INSIDE);
    assert_eq!(harness.acts(support::heard), ONCE);

    // One call plays the same run two clicks do.
    harness.advance_past_double_click();
    harness.double_click(INSIDE);
    assert_eq!(harness.acts(support::heard), [&ONCE[..], &AGAIN].concat());

    // Set back, the clock still moves past the press that lies ahead of it.
    harness.set_time(Duration::ZERO).advance_past_double_click();
    harness.click(INSIDE);
    assert_eq!(harness.acts(support::heard), ONCE);
}

/// The interval of a reduced frame rate holds the next frame of a clock that stands still, and not
/// of one parked before the last frame.
#[test]
fn a_clock_set_back_runs_its_frame_there() {
    use crate::primitives::reduction::{Reduction, Reductions};

    let mut harness = Harness::mono(SURFACE);
    harness
        .set_refresh_millihertz(NonZeroU32::new(60_000))
        .set_system_reductions(Reductions {
            power: Reduction::Reduced,
            ..Reductions::NONE
        })
        .set_time(Duration::from_secs(10));
    harness.frame(support::button);
    let held = harness.earliest_repaint_at.expect("a reduced frame rate");
    assert!(held > Duration::from_secs(10));
    harness.frame(support::button);
    assert_eq!(harness.time, held);
    harness.set_time(Duration::from_secs(5));
    harness.frame(support::button);
    assert_eq!(harness.time, Duration::from_secs(5));
    assert_eq!(harness.ui().now(), Duration::from_secs(5));
}

#[test]
fn advance_frames_rejects_a_step_that_would_be_clamped() {
    // Animation dt clamps to MAX_ANIMATION_DT per frame; a larger step silently under-integrates.
    let mut harness = Harness::mono(SURFACE);
    harness.advance_frames(3, Duration::from_millis(16), support::button);
    assert_eq!(harness.time, Duration::from_millis(48));

    panic_probe::assert_panics_with("an animation integrates", || {
        Harness::mono(SURFACE).advance_frames(1, Duration::from_millis(500), support::button);
    });
    panic_probe::assert_panics_with("an animation integrates", || {
        Harness::builder(SURFACE)
            .frame_dt(Duration::from_millis(500))
            .build()
    });
}

#[test]
fn settle_counts_the_frames_a_motion_takes() {
    use crate::animation::animation_request::AnimationRequest;
    use crate::animation::animation_slot::AnimationSlot;
    use crate::animation::animation_spec::AnimationSpec;
    use crate::animation::easing::Easing;

    // 50 ms linear tween: the retarget frame spends nothing, 16/32/48 ms are in flight, 64 ms
    // passes the end.
    let slot = AnimationSlot::new("idle-count");
    let tween = AnimationSpec::duration(Duration::from_millis(50), Easing::Linear);
    let tick = Duration::from_millis(16);
    let mut harness = Harness::builder(SURFACE).mono().frame_dt(tick).build();
    let to = cell::Cell::new(0.0_f32);
    let mut record = |ui: &mut Ui| {
        let _ = ui.animate(
            AnimationRequest::new(support::target(), slot, to.get()),
            tween,
        );
        support::button(ui);
    };
    harness.frame(&mut record);
    to.set(1.0);
    harness.frame(&mut record);
    assert_eq!(harness.session(&mut recorded_app(record)).settle(), Ok(4));
    assert_eq!(harness.time, tick * 4);
}

/// A host's double-click time reaches every window it tells, and each press reads it: two clicks
/// 300 ms apart are a double click under the 500 ms default and two clicks under a 200 ms platform
/// setting, the one the winit host would set.
#[test]
fn every_window_reads_the_hosts_double_click_time() {
    let gap = Duration::from_millis(300);
    let double_after_gap = |harness: &mut Harness<Heard>| {
        harness.prime(2, support::heard);
        harness.click(INSIDE);
        harness.frame(support::heard);
        harness.advance(gap);
        harness.click(INSIDE);
        harness.acts(support::heard).contains(&Heard::Double)
    };

    let mut stock = Harness::acting(SURFACE);
    assert_eq!(stock.ui().double_click_interval(), DOUBLE_CLICK_INTERVAL);
    assert!(double_after_gap(&mut stock), "300 ms is inside 500 ms");

    let shared = UiResources::isolated_mono();
    let mut first = Harness::acting_over(shared.clone(), SURFACE);
    let mut second = Harness::acting_over(shared, SURFACE);
    for harness in [&mut first, &mut second] {
        harness.set_double_click_interval(Duration::from_millis(200));
        assert_eq!(
            harness.ui().double_click_interval(),
            Duration::from_millis(200)
        );
    }
    assert!(!double_after_gap(&mut first), "300 ms is past 200 ms");
}

/// A double-click time reported between two presses, with no frame between it and the second, is
/// what the second goes by.
#[test]
fn a_press_ahead_of_the_frame_that_shows_a_report_counts_by_it() {
    let (short, long) = (Duration::from_millis(200), Duration::from_millis(500));
    // (the time held at the first press, the one reported, whether 300 ms chain)
    for (held, reported, doubles) in [(long, short, false), (short, long, true)] {
        let mut harness = Harness::acting(SURFACE);
        harness.set_double_click_interval(held);
        harness.prime(2, support::heard);
        harness.click(INSIDE);
        harness.frame(support::heard);
        harness.advance(Duration::from_millis(300));
        harness.set_double_click_interval(reported);
        harness.click(INSIDE);
        let acts = harness.acts(support::heard);
        assert_eq!(
            acts.contains(&Heard::Double),
            doubles,
            "{held:?} to {reported:?}"
        );
    }
}
