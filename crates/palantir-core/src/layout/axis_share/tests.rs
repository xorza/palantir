use crate::layout::axis_share;
use crate::layout::fill_item::{FillDemand, FillItem};
use crate::layout::hug_item::HugItem;
use crate::primitives::layout::offer;

/// The three phases in order. A 30 px rigid item and a scroll wanting 400 beside a Fill item with a 20 px floor: in 100 the floor is set aside, the Hug items share 80 (30 and 50) and Fill takes 20; in 500 the Hug items take their 430, Fill the 70 left, and shares hold from 430 + 20 = 450.
#[test]
fn fill_floors_come_first_then_hug_then_fill() {
    // (label, budget, hug shares, fill share, stable_from)
    let cases = [
        ("cramped", 100.0, [30.0, 50.0], 20.0, offer::AT_OFFER_ONLY),
        ("roomy", 500.0, [30.0, 400.0], 70.0, 450.0),
    ];
    for (label, budget, hug_shares, fill_share, stable_from) in cases {
        let mut hugs = [HugItem::new(0, 30.0, 30.0), HugItem::new(1, 0.0, 400.0)];
        let mut fills = [FillItem::new(
            2,
            FillDemand {
                weight: 1.0,
                floor: 20.0,
                cap: f32::INFINITY,
            },
        )];
        assert_eq!(
            axis_share::solve(&mut hugs, &mut fills, budget),
            stable_from,
            "{label}"
        );
        assert_eq!(hugs.map(|item| item.size), hug_shares, "{label}");
        assert_eq!(fills[0].size, fill_share, "{label}");
    }
}

/// A budget under zero is shared as it stands: of a rigid Fill item a margin pulls out to -10 and
/// one that takes what is left, at -10 the second gets nothing, at -4 the 6 the first gives back,
/// and at 5 those and the budget, 15. After a Hug item of 30, 26 leaves the same -4.
#[test]
fn a_budget_under_zero_leaves_the_fills_what_a_pulled_item_gives_back() {
    for (hug, budget, want) in [
        (0.0, -10.0, [-10.0, 0.0]),
        (0.0, -4.0, [-10.0, 6.0]),
        (0.0, 5.0, [-10.0, 15.0]),
        (30.0, 26.0, [-10.0, 6.0]),
    ] {
        let mut hugs = [HugItem::new(0, hug, hug)];
        let fill = |key, weight, floor, cap| FillItem::new(key, FillDemand { weight, floor, cap });
        let mut fills = [fill(1, 3.0, -10.0, -10.0), fill(2, 1.0, 0.0, f32::INFINITY)];
        axis_share::solve(&mut hugs, &mut fills, budget);
        let sizes = fills.map(|item| item.size);
        assert_eq!(sizes, want, "{budget} past a hug of {hug}");
    }
}
