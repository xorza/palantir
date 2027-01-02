use std::rc::Rc;

use crate::internals::panic_probe;
use crate::ui::window::state::*;

fn widget_id(n: u64) -> WidgetId {
    WidgetId::from_hash(n)
}

#[test]
fn value_persists_across_frames() {
    let mut map = StateMap::default();
    assert!(map.try_get::<u32>(widget_id(1)).is_none());
    assert_eq!(
        map.stores.len(),
        0,
        "a missing probe must not create a typed store",
    );
    map.put(widget_id(1), 42u32);
    map.put(widget_id(1), 43u32);
    assert_eq!(map.try_get::<u32>(widget_id(1)), Some(&43));
    assert!(map.try_get::<u32>(widget_id(2)).is_none());
}

/// Lending moves the value out, with no copy and no default left behind; while it is out, a read
/// and a second lend of the row panic, and another id of the same type stays readable. A first
/// lend makes the row, so a second lend of a new row panics too.
#[test]
fn a_lent_row_refuses_a_read_and_a_second_lend_until_returned() {
    let mut map = StateMap::default();
    let shared = Rc::new(7u32);
    map.put(widget_id(1), Rc::clone(&shared));
    map.put(widget_id(2), Rc::new(9u32));
    let lent = map
        .lend::<Rc<u32>>(widget_id(1))
        .expect("the row holds a value");
    assert_eq!(Rc::strong_count(&shared), 2, "moved, not cloned");
    assert_eq!(map.try_get::<Rc<u32>>(widget_id(2)).map(|v| **v), Some(9));
    panic_probe::assert_panics_with(LENT_ROW, || map.try_get::<Rc<u32>>(widget_id(1)).is_some());
    panic_probe::assert_panics_with(LENT_ROW, || map.lend::<Rc<u32>>(widget_id(1)).is_some());
    map.put(widget_id(1), lent);
    assert_eq!(map.try_get::<Rc<u32>>(widget_id(1)).map(|v| **v), Some(7));

    assert!(map.lend::<Rc<u32>>(widget_id(3)).is_none(), "a new row");
    panic_probe::assert_panics_with(LENT_ROW, || map.try_get::<Rc<u32>>(widget_id(3)).is_some());
    panic_probe::assert_panics_with(LENT_ROW, || map.lend::<Rc<u32>>(widget_id(3)).is_some());
    map.put(widget_id(3), Rc::new(5u32));
    assert_eq!(map.try_get::<Rc<u32>>(widget_id(3)).map(|v| **v), Some(5));
}

#[test]
fn distinct_ids_in_same_store_dont_alias() {
    let mut map = StateMap::default();
    map.put(widget_id(1), 11u32);
    map.put(widget_id(2), 22u32);
    assert_eq!(map.try_get::<u32>(widget_id(1)), Some(&11));
    assert_eq!(map.try_get::<u32>(widget_id(2)), Some(&22));
}

#[test]
fn distinct_types_at_distinct_ids_coexist() {
    let mut map = StateMap::default();
    map.put(widget_id(1), 11u32);
    map.put(widget_id(2), String::from("hi"));
    assert_eq!(map.try_get::<u32>(widget_id(1)), Some(&11));
    assert_eq!(
        map.try_get::<String>(widget_id(2)).map(String::as_str),
        Some("hi")
    );
}

/// A sweep drops the removed rows and no other, and leaves each other row under its own id though
/// a dropped one's place is taken by the last: the same where the rows are the fewer and it walks
/// them, as where the removed ids are.
#[test]
fn a_sweep_drops_the_removed_rows_alone() {
    let others = 10..18;
    for (removed, stay) in [
        (vec![2, 4], vec![1, 3]),
        (vec![2], vec![1, 3, 4]),
        (vec![1, 2, 3, 4], vec![]),
        (vec![], vec![1, 2, 3, 4]),
    ] {
        for others in [others.clone(), 0..0] {
            let mut map = StateMap::default();
            for n in 1..=4u64 {
                map.put(widget_id(n), n * 10);
            }
            let ids = removed.iter().copied().chain(others.clone());
            let removed = ids.map(widget_id).collect::<WidgetIdSet>();
            for store in map.stores.iter_mut() {
                store.sweep(&removed);
            }
            let left: Vec<(u64, u64)> = (1..=4)
                .filter_map(|n| Some((n, *map.try_get::<u64>(widget_id(n))?)))
                .collect();
            let want: Vec<(u64, u64)> = stay.iter().map(|&n| (n, n * 10)).collect();
            assert_eq!(left, want, "{removed:?} and {others:?}");
        }
    }
}

/// `set` replaces a row's value or makes the row, and `remove` hands the value back and drops the
/// row, patching the neighbour it swaps in; a remove of no row is `None`. Both refuse a lent row.
#[test]
fn set_and_remove_replace_and_drop_a_row() {
    let mut map = StateMap::default();
    for n in 1..=3 {
        map.set(widget_id(n), n as u32);
    }
    map.set(widget_id(1), 10u32);
    assert_eq!(map.try_get::<u32>(widget_id(1)), Some(&10));
    assert_eq!(map.remove::<u32>(widget_id(2)), Some(2));
    assert_eq!(map.try_get::<u32>(widget_id(2)), None);
    assert_eq!(
        map.try_get::<u32>(widget_id(3)),
        Some(&3),
        "the swapped row"
    );
    assert_eq!(map.remove::<u32>(widget_id(2)), None);
    assert_eq!(
        map.remove::<String>(widget_id(1)),
        None,
        "no store of the type"
    );

    let lent = map.lend::<u32>(widget_id(1));
    panic_probe::assert_panics_with(LENT_ROW, || map.set(widget_id(1), 0u32));
    panic_probe::assert_panics_with(LENT_ROW, || map.remove::<u32>(widget_id(1)).is_some());
    map.put(widget_id(1), lent.expect("the row held a value"));
}

/// A row lent or set after a command made it is the record's own and outlives the sweep, also where
/// the record dropped the command's row first. `SeenIds` of no frame shows no id.
#[test]
fn a_row_a_record_claims_outlives_the_sweep() {
    let mut map = StateMap::default();
    let id = widget_id;
    for idx in 0..5 {
        map.change(id(idx), |row: &mut u32| *row += 7);
    }
    let lent = map.lend::<u32>(id(1));
    map.put(id(1), lent.unwrap());
    map.set(id(2), 2_u32);
    assert_eq!(map.remove::<u32>(id(3)), Some(7));
    assert_eq!(map.lend::<u32>(id(3)), None);
    map.put(id(3), 3_u32);
    assert_eq!(map.remove::<u32>(id(4)), Some(7));
    map.set(id(4), 4_u32);
    map.sweep(&SeenIds::default());
    let rows = (0..5).map(|idx| map.try_get::<u32>(id(idx)).copied());
    let want = [None, Some(7), Some(2), Some(3), Some(4)];
    assert_eq!(rows.collect::<Vec<_>>(), want);
}
