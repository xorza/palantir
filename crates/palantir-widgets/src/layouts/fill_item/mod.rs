//! The one `Sizing::fill` distributor, shared by stack Fill children and grid Fill tracks: each
//! weighted item gets a proportional share of a budget, clamped to `[floor, cap]`, and freed room is
//! re-divided. Freezing follows CSS Flexbox §9.7: each pass clamps unfrozen items, sums the
//! adjustments, and freezes only violators whose adjustment has the total's sign. Freezing all
//! violators would pin an item at its floor before a later cap frees room; freezing one per pass
//! makes the answer depend on push order.

/// What one item asks of a Fill distribution: its weight, and the extents its share is clamped to.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FillDemand {
    pub(crate) weight: f32,
    /// Least extent this item accepts; a floor above `cap` resolves to `cap`.
    pub(crate) floor: f32,
    pub(crate) cap: f32,
}

/// One participant in a Fill distribution; `idx` is the child's or the track's, carried
/// through untouched.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FillItem {
    pub(crate) idx: usize,
    pub(crate) size: f32,
    demand: FillDemand,
    /// How far the last clamp moved `size` off the share: positive at the floor, negative at the cap.
    violation: f32,
    frozen: bool,
}

impl FillItem {
    pub(crate) const fn new(idx: usize, demand: FillDemand) -> Self {
        Self {
            idx,
            size: 0.0,
            demand,
            violation: 0.0,
            frozen: false,
        }
    }

    pub(crate) const fn floor(&self) -> f32 {
        self.demand.floor.min(self.demand.cap)
    }

    /// Share `budget` by weight. One under zero stands, as free space may be negative in CSS: an item
    /// a negative margin pulls out takes less than nothing. Refused: a floor at zero, which hands
    /// the other items the room it gives back a second time.
    pub(crate) fn distribute(items: &mut [Self], budget: f32) {
        let mut remaining = budget;
        let mut active_weight: f64 = items.iter().map(|item| f64::from(item.demand.weight)).sum();
        loop {
            let mut total_violation = 0.0_f64;
            let mut any_active = false;
            for item in items.iter_mut() {
                if item.frozen {
                    continue;
                }
                any_active = true;
                // f64 because `active_weight` sheds a term per freeze and an f32 total drifts. Zero total weight
                // gives a zero share, which clamps every item onto its own floor.
                let share = if active_weight > 0.0 {
                    (f64::from(remaining) * f64::from(item.demand.weight) / active_weight) as f32
                } else {
                    0.0
                };
                item.size = share.clamp(item.floor(), item.demand.cap);
                // An infinite budget gives an uncapped item an infinite share; `INF - INF` would stall the sign test.
                item.violation = if item.size == share {
                    0.0
                } else {
                    item.size - share
                };
                total_violation += f64::from(item.violation);
            }
            if !any_active {
                return;
            }
            // A zero or NaN total (mixed infinities) freezes everything and ends the solve.
            let sign = if total_violation > 0.0 {
                1.0
            } else if total_violation < 0.0 {
                -1.0
            } else {
                0.0
            };
            for item in items.iter_mut() {
                if item.frozen || (sign != 0.0 && item.violation * sign <= 0.0) {
                    continue;
                }
                item.frozen = true;
                remaining -= item.size;
                active_weight -= f64::from(item.demand.weight);
            }
        }
    }
}

#[cfg(test)]
mod tests;
