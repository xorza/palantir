//! Loading, sharing and unloading a set: the slot lifecycle an [`IconSet`] drives.

use super::*;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::icon_id::IconId;
use std::collections;

fn table(name: &'static str, svg: &str) -> IconTable {
    IconTable::from_svgs([(name, svg)]).expect("the svg parses")
}
fn a() -> IconTable {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"/>"#;
    table("a", svg)
}
fn b() -> IconTable {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"/>"#;
    table("b", svg)
}

fn drain(registry: &IconRegistry) -> Vec<IconSetId> {
    let mut freed = Vec::new();
    registry.drain_released(|ids| freed.extend_from_slice(ids));
    freed
}

/// Each load is a set of its own, as each image load is an image, identical tables included: two
/// slots, each resolving its own table.
#[test]
fn each_load_takes_a_set_of_its_own() {
    let registry = IconRegistry::default();
    let set_a = registry.register(a());
    let set_b = registry.register(b());
    let twin = registry.register(a());
    let ids = [&set_a, &set_b, &twin].map(|set| set.handle(IconId::new(0)).icon.set);
    assert_eq!(ids.map(IconSetId::slot), [0, 1, 2]);
    assert_eq!(registry.resident_ids(), ids);
    assert_eq!(registry.get(ids[0]).icons()[0].name, "a");
    assert_eq!(registry.get(ids[1]).icons()[0].name, "b");
    assert_eq!(registry.get(ids[2]).icons()[0].name, "a");
    drop((set_a, set_b, twin));
}

#[test]
fn clones_of_the_registry_share_one_table() {
    let registry = IconRegistry::default();
    let clone = registry.clone();
    let set = registry.register(a());
    let id = set.handle(IconId::new(0)).icon.set;
    assert_eq!(
        clone.resident_ids(),
        vec![id],
        "the backend's clone sees the load"
    );
    assert_eq!(clone.get(id).icons()[0].view_box, Size::new(24.0, 24.0));
}

#[test]
fn dropping_the_last_set_frees_its_slot_for_the_next_load() {
    let registry = IconRegistry::default();
    let set = registry.register(a());
    let id = set.handle(IconId::new(0)).icon.set;

    let clone = set.clone();
    drop(set);
    assert!(drain(&registry).is_empty());
    assert_eq!(registry.resident_ids(), vec![id]);

    drop(clone);
    assert!(
        registry.resident_ids().is_empty(),
        "a released set is not resident",
    );
    assert_eq!(
        registry.get(id).icons()[0].name,
        "a",
        "but the slot still holds the atlas until the drain frees it",
    );
    assert_eq!(drain(&registry), vec![id], "and the drain reports it once");
    assert!(registry.resident_ids().is_empty(), "the slot is empty now");
    assert!(
        drain(&registry).is_empty(),
        "a drained release does not repeat"
    );

    let next = registry.register(b());
    let next_id = next.handle(IconId::new(0)).icon.set;
    assert_eq!((id.slot(), next_id.slot()), (0, 0), "the same slot");
    assert_ne!(next_id, id, "of another generation");
    assert_eq!(registry.get(next_id).icons()[0].name, "b");
}

/// A handle minted before a release must not resolve to whatever later took the slot.
#[test]
#[should_panic(expected = "is not loaded")]
fn a_handle_outliving_its_set_panics_instead_of_naming_the_slot_s_new_owner() {
    let registry = IconRegistry::default();
    let set = registry.register(a());
    let stale = set.handle(IconId::new(0));
    drop(set);
    drain(&registry);

    let replacement = registry.register(b());
    assert_eq!(
        replacement.handle(IconId::new(0)).icon.set.slot(),
        stale.icon.set.slot(),
        "the replacement took the same slot, which is what makes this a trap",
    );
    registry.get(stale.icon.set);
}

/// The first set of each of two registries takes slot 0, and a handle of one names no set of the
/// other.
#[test]
#[should_panic(expected = "is not loaded")]
fn a_handle_of_another_registry_panics() {
    let [here, there] = [IconRegistry::default(), IconRegistry::default()];
    let (set, other) = (here.register(a()), there.register(b()));
    let [id, other] = [&set, &other].map(|set| set.handle(IconId::new(0)).icon.set);
    assert_eq!((id.slot(), other.slot()), (0, 0), "premise");
    there.get(id);
}

/// A fresh atlas per frame cycles two slots instead of growing: the new set registers before the
/// old one drops.
#[test]
fn loading_a_fresh_atlas_every_frame_cycles_a_fixed_pair_of_slots() {
    let registry = IconRegistry::default();
    let mut slots_used = collections::BTreeSet::new();
    let mut held: Option<IconSet> = None;
    for frame in 0..64u16 {
        let next = registry.register(a());
        slots_used.insert(next.handle(IconId::new(0)).icon.set.slot());
        held = Some(next);
        registry.drain_released(|_| {});
        assert_eq!(
            registry.resident_ids().len(),
            1,
            "frame {frame} left more than one set resident",
        );
    }
    drop(held);
    assert_eq!(
        slots_used.into_iter().collect::<Vec<_>>(),
        vec![0, 1],
        "64 frames of loading must not consume 64 slot indices",
    );
}

/// Sets released between two drains are reported in one call, not one per id, and move the epoch
/// once; a load and an empty drain move it not.
#[test]
fn one_drain_reports_every_set_released_since_the_last() {
    let registry = IconRegistry::default();
    let (first, second, held) = (
        registry.register(a()),
        registry.register(b()),
        registry.register(a()),
    );
    let ids = [
        first.handle(IconId::new(0)).icon.set,
        second.handle(IconId::new(0)).icon.set,
    ];
    registry.drain_released(|_| {});
    assert_eq!(registry.epoch(), 0, "loads and an empty drain");
    drop((first, second));
    assert_eq!(registry.epoch(), 0, "a queued set is still loaded");

    let mut batches: Vec<Vec<IconSetId>> = Vec::new();
    registry.drain_released(|released| batches.push(released.to_vec()));
    assert_eq!(batches, vec![ids.to_vec()], "one call, both ids, in order");
    assert_eq!(registry.resident_ids().len(), 1, "the held set stayed");
    assert_eq!(registry.epoch(), 1, "one drain of two");

    // Nothing released: the closure never runs, keeping the every-frame drain free.
    let mut ran = false;
    registry.drain_released(|_| ran = true);
    assert!(!ran, "an empty drain must not call back");
    assert_eq!(registry.epoch(), 1);
    drop(held);
}

/// `Debug` summarizes the set: a derived one would reach every loaded set's bytes via the registry.
#[test]
fn debug_summarizes_the_set_rather_than_dumping_the_registry() {
    let registry = IconRegistry::default();
    let set = registry.register(a());
    let held = set.clone();
    let _other = registry.register(b());

    let shown = format!("{set:?}");
    assert_eq!(
        shown,
        format!(
            "IconSet {{ id: {:?}, icons: 1, owners: 2 }}",
            set.handle(IconId::new(0)).icon.set
        ),
    );
    drop(held);
    assert!(format!("{set:?}").contains("owners: 1"), "owners is live");
}
