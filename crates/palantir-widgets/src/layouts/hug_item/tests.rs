use crate::layouts::hug_item::HugItem;

/// `(label, (lo, hi) items, budget, shares, wants)`.
type Case = (
    &'static str,
    &'static [(f32, f32)],
    f32,
    &'static [f32],
    f32,
);

/// Each branch of the share, with exact shares: rigid 30 + 400 in 100 gives 30/70; 100 + 300 in 200 with floors 0 and 100 splits 100 of slack as 100/3 and 200/3; floors 60 + 60 in 100 overflow; 50 + 50 get their wants in 100 or unbounded; nothing wanted takes nothing.
#[test]
fn hug_items_give_way_in_proportion_to_their_range() {
    let cases: &[Case] = &[
        (
            "rigid beside a scroll",
            &[(30.0, 30.0), (0.0, 400.0)],
            100.0,
            &[30.0, 70.0],
            430.0,
        ),
        (
            "slack by range",
            &[(0.0, 100.0), (100.0, 300.0)],
            200.0,
            &[100.0 / 3.0, 100.0 + 200.0 / 3.0],
            400.0,
        ),
        (
            "floors overflow",
            &[(60.0, 80.0), (60.0, 90.0)],
            100.0,
            &[60.0, 60.0],
            170.0,
        ),
        (
            "all fit",
            &[(10.0, 50.0), (0.0, 50.0)],
            100.0,
            &[50.0, 50.0],
            100.0,
        ),
        (
            "unbounded",
            &[(10.0, 50.0), (0.0, 50.0)],
            f32::INFINITY,
            &[50.0, 50.0],
            100.0,
        ),
        ("nothing wanted", &[(0.0, 0.0)], 0.0, &[0.0], 0.0),
    ];
    for &(label, items, budget, shares, wants) in cases {
        let mut pool: Vec<HugItem<usize>> = items
            .iter()
            .enumerate()
            .map(|(idx, &(lo, hi))| HugItem::new(idx, lo, hi))
            .collect();
        assert_eq!(HugItem::wants(&pool), wants, "{label}");
        HugItem::share(&mut pool, budget);
        let got: Vec<f32> = pool.iter().map(|item| item.size).collect();
        assert_eq!(got, shares, "{label}");
    }
}
