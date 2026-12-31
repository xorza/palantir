use crate::internals::panic_probe;
use crate::internals::seeded_rng::SeededRng;
use crate::scene::layer::Layer;
use crate::scene::plane::Plane;
use crate::scene::seen_ids::*;
use crate::scene::tree::node_id::NodeId;
use std::panic::Location;

mod reference;

impl SeenIds {
    /// [`Self::resolve`] then [`Self::record_endpoint`], as a widget pairs them; the in-step
    /// fast path needs `cur` filled between resolves.
    fn open(&mut self, raw_id: WidgetId, kind: IdKind, endpoint: Endpoint) -> WidgetId {
        let resolved = self.resolve(raw_id, kind);
        self.record(resolved, endpoint);
        resolved.id()
    }

    /// [`Self::record_endpoint`], answering the pairs it completed.
    fn record(&mut self, resolved: ResolvedId, endpoint: Endpoint) -> Vec<[Endpoint; 2]> {
        let before = self.collisions.len();
        self.record_endpoint(resolved, endpoint);
        self.collisions[before..]
            .iter()
            .map(|pair| [pair.first, pair.second])
            .collect()
    }
}

fn endpoint(node: u32) -> Endpoint {
    Endpoint {
        plane: Plane::from(Layer::Main),
        node: NodeId(node),
    }
}

#[test]
fn resolve_returns_raw_id_on_first_call() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    assert_eq!(ids.open(x, IdKind::Auto, endpoint(1)), x);
    assert!(ids.counters.is_empty());
}

#[test]
fn resolve_disambiguates_collisions_by_occurrence() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    assert_eq!(ids.open(x, IdKind::Auto, endpoint(1)), x);
    assert_eq!(ids.open(x, IdKind::Auto, endpoint(2)), x.with(1));
    assert_eq!(ids.open(x, IdKind::Auto, endpoint(3)), x.with(2));
}

#[test]
fn resolve_skips_occupied_occurrence_ids() {
    let x = WidgetId::from_hash("x");

    for occupied_slots in [1_u32, 2] {
        let mut ids = SeenIds::default();
        assert_eq!(ids.open(x, IdKind::Verbatim, endpoint(0)), x);

        for slot in 1..=occupied_slots {
            let occupied = x.with(slot);
            assert_eq!(
                ids.open(occupied, IdKind::Verbatim, endpoint(slot)),
                occupied
            );
        }

        let node = occupied_slots + 1;
        let final_id = ids.open(x, IdKind::Verbatim, endpoint(node));
        assert_eq!(final_id, x.with(occupied_slots + 1));
        assert_eq!(ids.cur.entries.len(), (occupied_slots + 2) as usize);
        assert_eq!(ids.endpoint(x), Some(endpoint(0)));
        for slot in 1..=occupied_slots {
            assert_eq!(ids.endpoint(x.with(slot)), Some(endpoint(slot)));
        }
        assert_eq!(ids.endpoint(final_id), Some(endpoint(node)));
        assert!(ids.pending.is_empty());
    }
}

#[test]
fn resolve_queues_pending_only_for_explicit_collisions() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    ids.open(x, IdKind::Auto, endpoint(1));
    ids.open(x, IdKind::Auto, endpoint(2)); // auto collision — silent
    assert!(ids.pending.is_empty());

    let y = WidgetId::from_hash("y");
    let first = ids.resolve(y, IdKind::Verbatim);
    ids.record(first, endpoint(3));
    let second = ids.resolve(y, IdKind::Verbatim);
    assert_eq!(ids.pending.len(), 1);
    assert_eq!(ids.pending[0].first_raw_id, y);
    assert_eq!(ids.pending[0].second_final_id, second.id());
}

#[test]
fn record_endpoint_emits_collision_pair_for_explicit_only() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    let first = ids.resolve(x, IdKind::Verbatim);
    assert!(ids.record(first, endpoint(1)).is_empty());
    let second = ids.resolve(x, IdKind::Verbatim);
    assert_eq!(
        ids.record(second, endpoint(2)),
        [[endpoint(1), endpoint(2)]]
    );
    assert!(ids.pending.is_empty());
}

/// Duplicates that open before the first widget of their id each complete a pair as it opens, in
/// the order they resolved.
#[test]
fn the_first_widget_completes_every_pair_that_waits_on_it() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    let [first, second, third] = [(); 3].map(|()| ids.resolve(x, IdKind::Salt));
    assert!(ids.record(third, endpoint(3)).is_empty());
    assert!(ids.record(second, endpoint(2)).is_empty());
    assert_eq!(
        ids.record(first, endpoint(1)),
        [[endpoint(1), endpoint(2)], [endpoint(1), endpoint(3)]]
    );
    assert!(ids.pending.is_empty());
}

#[test]
fn record_endpoint_no_pair_for_auto_collisions() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    let first = ids.resolve(x, IdKind::Auto);
    ids.record(first, endpoint(1));
    let second = ids.resolve(x, IdKind::Auto);
    assert!(ids.record(second, endpoint(2)).is_empty());
}

#[test]
fn record_endpoint_rejects_duplicate_without_overwriting() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    let resolved = ids.resolve(x, IdKind::Auto);
    ids.record(resolved, endpoint(1));

    panic_probe::assert_panics_with("record_endpoint called twice", || {
        ids.record(resolved, endpoint(2))
    });
    assert_eq!(ids.endpoint(x), Some(endpoint(1)));

    // An earlier pass's id may name an entry this pass gave away: recording is refused.
    let mut ids = SeenIds::default();
    let stale = ids.resolve(x, IdKind::Auto);
    ids.pre_record();
    let y = WidgetId::from_hash("y");
    let fresh = ids.resolve(y, IdKind::Auto);
    panic_probe::assert_panics_with("which was not resolved this pass", || {
        ids.record(stale, endpoint(1))
    });
    assert_eq!(
        ids.endpoint(y),
        None,
        "the entry the stale id named is untouched"
    );
    assert!(ids.record(fresh, endpoint(2)).is_empty());
}

/// Two widgets resolve the same raw auto id before either records (`.state(ui)` then `.show()`);
/// both open in either order.
#[test]
fn resolving_twice_before_recording_disambiguates() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    let first = ids.resolve(x, IdKind::Auto);
    let second = ids.resolve(x, IdKind::Auto);
    assert_eq!(first.id(), x);
    assert_eq!(second.id(), x.with(1));
    assert!(ids.record(second, endpoint(2)).is_empty());
    assert!(ids.record(first, endpoint(1)).is_empty());

    // Two of one salt do as well, in and out of step, and report their pair once both record.
    let mut ids = SeenIds::default();
    for frame in 0..3 {
        let [first, second] = [(); 2].map(|()| ids.resolve(x, IdKind::Salt));
        assert_eq!([first.id(), second.id()], [x, x.with(1)], "frame {frame}");
        assert!(ids.record(second, endpoint(2)).is_empty());
        assert_eq!(
            ids.record(first, endpoint(1)),
            [[endpoint(1), endpoint(2)]],
            "frame {frame}"
        );
        ids.rollover();
        ids.pre_record();
    }

    let mut ids = SeenIds::default();
    let owner = ids.resolve(x, IdKind::Auto);
    assert_eq!(owner.id(), x);
    assert_eq!(
        ids.resolve(x, IdKind::Verbatim),
        owner,
        "the reservation's owner claims it, entry and all"
    );
    assert!(ids.record(owner, endpoint(1)).is_empty());
    assert_eq!(ids.resolve(x, IdKind::Verbatim).id(), x.with(1));

    ids.pre_record();
    assert_eq!(ids.resolve(x, IdKind::Auto).id(), x);

    let mut ids = SeenIds::default();
    let y = WidgetId::from_hash("y");
    ids.open(x, IdKind::Auto, endpoint(1));
    assert_eq!(ids.resolve(y, IdKind::Auto).id(), y);
    assert_eq!(ids.endpoint(y), None);
    assert!(ids.rollover().is_empty());
    assert_eq!(ids.last_frame().keys().copied().collect::<Vec<_>>(), [x]);
    ids.pre_record();
    ids.open(x, IdKind::Auto, endpoint(1));
    assert!(ids.rollover().is_empty(), "y was never recorded");
}

#[test]
fn rollover_sweeps_ids_seen_only_in_a_discarded_pass() {
    let mut ids = SeenIds::default();
    let a = WidgetId::from_hash("a");
    let b = WidgetId::from_hash("b");
    // Pass A records a + b, then is discarded (double-layout/warmup).
    ids.open(a, IdKind::Auto, endpoint(1));
    ids.open(b, IdKind::Auto, endpoint(2));
    ids.pre_record();
    ids.open(a, IdKind::Auto, endpoint(1));
    let removed = ids.rollover();
    assert!(
        removed.contains(&b),
        "pass-A-only id must be swept or its state rows leak"
    );
    assert!(
        !removed.contains(&a),
        "id re-recorded in the final pass survives"
    );
    ids.pre_record();
    ids.open(a, IdKind::Auto, endpoint(1));
    let removed = ids.rollover();
    assert!(removed.is_empty(), "got {removed:?}");

    // An id dropped by the settling pass is reported by the prev-minus-curr diff.
    let c = WidgetId::from_hash("c");
    ids.open(a, IdKind::Auto, endpoint(1));
    ids.open(c, IdKind::Auto, endpoint(2));
    ids.rollover();
    ids.open(a, IdKind::Auto, endpoint(1));
    ids.open(c, IdKind::Auto, endpoint(2));
    ids.pre_record();
    assert!(
        ids.discarded.is_empty(),
        "ids `prev` already holds must cost no entry, got {:?}",
        ids.discarded
    );
    ids.open(a, IdKind::Auto, endpoint(1));
    let removed = ids.rollover();
    assert!(
        removed.contains(&c) && !removed.contains(&a),
        "the diff still sweeps the dropped survivor, got {removed:?}"
    );
}

#[test]
fn pre_record_clears_per_frame_state_but_keeps_prev() {
    let mut ids = SeenIds::default();
    let x = WidgetId::from_hash("x");
    ids.open(x, IdKind::Auto, endpoint(1));
    ids.open(x, IdKind::Auto, endpoint(2));
    assert!(!ids.counters.is_empty());

    ids.rollover();
    assert!(ids.cur.entries.is_empty());
    assert_eq!(ids.prev.entries.len(), 2);
    // Counters persist across rollover; `pre_record` clears per-frame state.
    assert!(!ids.counters.is_empty());

    ids.pre_record();
    assert!(ids.counters.is_empty());
    assert!(ids.cur.entries.is_empty());
    assert_eq!(ids.prev.entries.len(), 2, "prev must survive pre_record");
}

#[derive(Clone, Copy, Debug)]
enum Resolve {
    /// [`SeenIds::resolve_scoped`] of an auto id at `sites[site]` under `parents[parent]`.
    Auto { site: usize, parent: usize },
    /// [`SeenIds::resolve_scoped`] of a salt under `parents[parent]`.
    Salt { salt: usize, parent: usize },
    /// [`SeenIds::resolve`] of a raw id.
    Raw { raw: WidgetId, kind: IdKind },
}

/// The tracker against plain per-pass hash tables ([`reference`]) over random frames with
/// collisions, out-of-order or unrecorded ids and discarded passes; every observable must agree.
#[test]
fn matches_the_per_pass_tables_over_random_frames() {
    let (mut in_step, mut out_of_step) = (0, 0);
    for seed in 1..=8_u64 {
        let mut rng = SeededRng::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut next = move |n: usize| rng.below(n as u64) as usize;
        let sites: [&'static Location<'static>; 3] =
            [Location::caller(), Location::caller(), Location::caller()];
        let parents = [
            None,
            Some(WidgetId::from_hash("p")),
            Some(WidgetId::from_hash("q")),
        ];
        let auto_raw = |site: usize, parent: usize| {
            WidgetId::from_location(sites[site]).scoped(parents[parent])
        };
        let salts: Vec<_> = (100..104).map(WidgetId::from_hash).collect();
        let universe: Vec<_> = (0..10)
            .map(WidgetId::from_hash)
            .chain((0..3).map(|site| auto_raw(site, site % 3)))
            .chain((0..2).map(|salt| salts[salt].scoped(parents[salt + 1])))
            .collect();
        let probes: Vec<_> = universe
            .iter()
            .flat_map(|&id| [id, id.with(1), id.with(2), id.with(3)])
            .collect();
        let mut ids = SeenIds::default();
        let mut model = reference::Reference::default();
        let mut node = 0;
        let mut script: Vec<Resolve> = Vec::new();
        for frame in 0..300 {
            let resolve_at = |next: &mut dyn FnMut(usize) -> usize| {
                if next(3) == 0 {
                    Resolve::Auto {
                        site: next(sites.len()),
                        parent: next(parents.len()),
                    }
                } else if next(2) == 0 {
                    Resolve::Salt {
                        salt: next(salts.len()),
                        parent: next(parents.len()),
                    }
                } else {
                    Resolve::Raw {
                        raw: universe[next(universe.len())],
                        kind: if next(4) == 0 {
                            IdKind::Verbatim
                        } else {
                            IdKind::Auto
                        },
                    }
                }
            };
            match next(6) {
                0 => script = (0..next(16)).map(|_| resolve_at(&mut next)).collect(),
                1 if !script.is_empty() => {
                    let at = next(script.len());
                    match next(3) {
                        0 => script[at] = resolve_at(&mut next),
                        1 => drop(script.remove(at)),
                        _ => script.insert(at, resolve_at(&mut next)),
                    }
                }
                _ => {}
            }
            let passes = if next(4) == 0 { 2 } else { 1 };
            for pass in 0..passes {
                if frame > 0 || pass > 0 {
                    ids.pre_record();
                    model.pre_record();
                }
                let at = format!("seed {seed} frame {frame} pass {pass}");
                let mut open: Vec<ResolvedId> = Vec::new();
                for &step in &script {
                    let (got, want) = match step {
                        Resolve::Auto { site, parent } => (
                            ids.resolve_scoped(ScopedRecipe::Auto(sites[site]), parents[parent]),
                            model.resolve(auto_raw(site, parent), IdKind::Auto),
                        ),
                        Resolve::Salt { salt, parent } => (
                            ids.resolve_scoped(ScopedRecipe::Hash(salts[salt]), parents[parent]),
                            model.resolve(salts[salt].scoped(parents[parent]), IdKind::Salt),
                        ),
                        Resolve::Raw { raw, kind } => {
                            (ids.resolve(raw, kind), model.resolve(raw, kind))
                        }
                    };
                    assert_eq!(got, want, "resolve, {at}");
                    if !open.contains(&got) {
                        open.push(got);
                    }
                    if !open.is_empty() && next(5) != 0 {
                        let resolved = open.swap_remove(next(open.len()));
                        node += 1;
                        let got = ids.record(resolved, endpoint(node));
                        let want = model.record_endpoint(resolved, endpoint(node));
                        assert_eq!(got, want, "collision pairs, {at}");
                    }
                }
                let recorded: Vec<_> = ids
                    .resolved()
                    .filter_map(|row| Some((row.id, row.endpoint?)))
                    .collect();
                assert_eq!(recorded, model.recorded(), "{at}");
                for &id in &probes {
                    assert_eq!(ids.endpoint(id), model.endpoint(id), "endpoint, {at}");
                }
            }
            if ids.split.is_none() {
                in_step += 1;
            } else {
                out_of_step += 1;
            }
            let removed = ids.rollover().clone();
            assert_eq!(
                removed,
                model.rollover(),
                "removed, seed {seed} frame {frame}"
            );
            assert_eq!(
                ids.prev.index.len(),
                ids.prev.entries.len(),
                "`prev`'s index covers its entries and no more, seed {seed} frame {frame}",
            );
        }
    }
    assert!(
        in_step > 500 && out_of_step > 500,
        "both paths run: {in_step} frames in step, {out_of_step} out",
    );
}
