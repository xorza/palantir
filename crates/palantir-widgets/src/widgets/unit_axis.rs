//! How a key moves a color coordinate, which runs from 0 to 1.

use palantir_core::widget::Travel;

/// A step: half a percent.
pub(crate) const STEP: f32 = 0.005;
/// A page: a tenth.
const PAGE: f32 = 0.1;

/// Where `travel` sends a coordinate now at `at`. Unclamped: a step past an end is the caller's to
/// clamp or wrap.
pub(crate) fn moved(at: f32, travel: Travel) -> f32 {
    match travel {
        Travel::Steps(steps) => at + steps as f32 * STEP,
        Travel::Pages(pages) => at + pages as f32 * PAGE,
        Travel::Start => 0.0,
        Travel::End => 1.0,
    }
}
