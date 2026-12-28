use crate::common::keyed_slab::KeyedSlab;
use palantir_core::suite_internals::panic_probe;

/// The entries of `slab`, by key.
fn entries(slab: &mut KeyedSlab<char, u32>) -> Vec<(char, u32)> {
    let mut entries = Vec::new();
    slab.retain(|&key, &mut value| {
        entries.push((key, value));
        true
    });
    entries.sort_unstable();
    entries
}

/// A value is found under its key until it is removed: each way in hands it back to write, a
/// second value under a key in use is refused, and a build that fails files nothing.
#[test]
fn a_value_is_found_under_its_key() {
    let mut slab = KeyedSlab::default();
    *slab.insert('a', 1) += 10;
    assert_eq!(slab.try_insert_with('b', Ok::<_, ()>), Ok(&mut 1));
    assert_eq!(slab.try_insert_with('c', |_| Err("full")), Err("full"));
    assert_eq!((slab.len(), slab.contains(&'c')), (2, false));
    assert_eq!((slab.get(&'a'), slab.get(&'c')), (Some(&11), None));
    *slab.get_mut(&'b').unwrap() = 20;
    assert_eq!(slab.get_mut(&'c'), None);
    assert_eq!(entries(&mut slab), [('a', 11), ('b', 20)]);
    assert_eq!(slab.values().copied().collect::<Vec<_>>(), [11, 20]);

    assert_eq!(slab.remove(&'a'), Some(11));
    assert_eq!(slab.remove(&'a'), None);
    assert_eq!(entries(&mut slab), [('b', 20)]);
    panic_probe::assert_panics_with("a value is filed under a key in use", || {
        slab.insert('b', 3);
    });
}

/// A removal frees the value's slot for the next insert, and an eviction that names a slot takes
/// its value only where that is still the one meant: with `a` gone from slot 0 and `c` in it, one
/// that names `a`'s value leaves `c`, as one of a vacant slot or past the last takes nothing.
#[test]
fn an_eviction_takes_its_own_value_alone() {
    let mut slab = KeyedSlab::default();
    slab.insert('a', 1);
    slab.insert('b', 2);
    slab.remove(&'a');
    assert_eq!(slab.remove_slot_if(0, |_| true), None, "vacant");
    assert_eq!(slab.remove_slot_if(9, |_| true), None, "past the last");
    let mut slot = None;
    let filed = slab.try_insert_with('c', |at| {
        slot = Some(at);
        Ok::<_, ()>(3)
    });
    assert_eq!(filed, Ok(&mut 3));
    assert_eq!(slot, Some(0), "the slot freed");
    assert_eq!(slab.get(&'a'), None);

    assert_eq!(slab.remove_slot_if(0, |&value| value == 1), None);
    assert_eq!(entries(&mut slab), [('b', 2), ('c', 3)]);
    assert_eq!(slab.remove_slot_if(0, |&value| value == 3), Some('c'));
    assert_eq!(slab.remove_slot_if(1, |&value| value == 2), Some('b'));
    assert_eq!(slab.len(), 0);
}

/// A retain writes each value and drops exactly those it answers false for, their slots freed:
/// the next two inserts take slots 0 and 2, where `a` and `c` were.
#[test]
fn a_retain_drops_what_it_refuses() {
    let mut slab = KeyedSlab::default();
    for (key, value) in [('a', 1), ('b', 2), ('c', 3), ('d', 4)] {
        slab.insert(key, value);
    }
    slab.retain(|&key, value| {
        *value *= 10;
        !matches!(key, 'a' | 'c')
    });
    assert_eq!(entries(&mut slab), [('b', 20), ('d', 40)]);
    let mut slots = ['e', 'f'].map(|key| *slab.try_insert_with(key, Ok::<_, ()>).unwrap());
    slots.sort_unstable();
    assert_eq!(slots, [0, 2]);
}
