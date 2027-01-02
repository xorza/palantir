//! [`AxisShare`]: one axis shared among siblings: Fill floors are set aside, Hug items share the
//! rest ([`HugItem::share`]), Fill items divide what remains ([`FillItem::distribute`]). CSS Grid's
//! order, so a Hug sibling never squeezes Fill below its floor; grid tracks and stack children both
//! solve here.
//!
//! - **Hug shrink is the auto table-column interpolation** (CSS 2.1 §17.5.2.2): short of max-content, each Hug item gets its min-content plus a share of the space past the mins in proportion to its max − min. Refused: CSS Flexbox §9.7's scaled shrink, which weighs by the base size and lets a wide item give up more than its slack.
//! - **Fill grow is WPF star sizing**: what remains splits by weight, above each Fill floor.
//! - **Overflow aligns to the leading edge**: content past the slot starts at the start edge, as WPF and CSS block layout place it.

use crate::layouts::fill_item::FillItem;
use crate::layouts::hug_item::HugItem;

/// The children of a stack or the tracks of a grid axis as they share it, each by its index. Kept
/// for its capacity.
#[derive(Debug, Default)]
pub(crate) struct AxisShare {
    /// The ones that give way, toward a floor.
    pub(crate) hugs: Vec<HugItem>,
    pub(crate) fills: Vec<FillItem>,
}

impl AxisShare {
    pub(crate) fn clear(&mut self) {
        self.hugs.clear();
        self.fills.clear();
    }

    /// What the Fill items hold at their least.
    pub(crate) fn fill_floors(&self) -> f32 {
        self.fills.iter().map(FillItem::floor).sum()
    }

    /// Share `budget` (the axis less gaps and fixed extents) among the items, writing each `size`.
    ///
    /// A budget under zero is read as it stands: an item a negative margin pulls out takes less
    /// than nothing.
    pub(crate) fn solve(&mut self, budget: f32) {
        let hug_budget = budget - self.fill_floors();
        HugItem::share(&mut self.hugs, hug_budget);
        let hugs_total: f32 = self.hugs.iter().map(|item| item.size).sum();
        FillItem::distribute(&mut self.fills, budget - hugs_total);
    }

    /// Each item's index with its `size`, the Hug ones first.
    pub(crate) fn sizes(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        let hugs = self.hugs.iter().map(|item| (item.idx, item.size));
        let fills = self.fills.iter().map(|item| (item.idx, item.size));
        hugs.chain(fills)
    }
}

#[cfg(test)]
mod tests;
