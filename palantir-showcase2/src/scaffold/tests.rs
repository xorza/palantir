//! The scaffold's knobs.

use crate::scaffold::knob::Knob;

/// A knob shows as many decimals as its step has, and no more: 1 and 50 none, 0.5 one, 0.05 and
/// 0.25 two.
#[test]
fn a_knob_shows_its_step_s_decimals() {
    let decimals = |step| {
        Knob {
            label: "",
            range: 0.0..=1.0,
            step,
            unit: "",
        }
        .decimals()
    };
    assert_eq!([1.0, 50.0, 0.5, 0.05, 0.25].map(decimals), [0, 0, 1, 2, 2]);
}
