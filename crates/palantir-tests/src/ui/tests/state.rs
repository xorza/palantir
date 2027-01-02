//! Cross-frame state rows and the scope that lends them.

use crate::ui::tests::support::SURFACE;
use palantir_core::internals::{LENT_ROW, Ui, panic_probe};
use palantir_core::{Configure, Recording, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{Block, Button, Panel, Text};

/// Inside the body the row is lent: a `Window::state` read of it and a second lend panic, as a
/// `RefCell` borrowed mutably does, and a singleton lent by `Ui::with_singleton` likewise. After
/// the body the value is back, carried across frames. `examples/palantir-showcase/tests/alloc`'s
/// `state_map_counter_alloc_free` holds that no default is built per lend.
#[test]
fn with_state_lends_the_row_out_and_back() {
    #[derive(Debug, Default, PartialEq)]
    struct Shared(u32);

    let id = WidgetId::from_hash("with-state-lend");
    let mut h = Harness::mono(SURFACE);
    for frame in 1..=3_u32 {
        h.frame(|ui| {
            ui.with_state::<u32, _>(id, |ui, count| {
                panic_probe::assert_panics_with(LENT_ROW, || ui.state::<u32>(id).is_some());
                panic_probe::assert_panics_with(LENT_ROW, || {
                    ui.with_state::<u32, _>(id, |_, _| {});
                });
                *count += 1;
            });
            assert_eq!(ui.state::<u32>(id), Some(&frame));
            ui.with_singleton::<Shared, _>(|ui, shared| {
                panic_probe::assert_panics_with(LENT_ROW, || ui.singleton::<Shared>().is_some());
                panic_probe::assert_panics_with(LENT_ROW, || {
                    ui.with_singleton::<Shared, _>(|_, _| {});
                });
                shared.0 += 1;
            });
            assert_eq!(ui.singleton::<Shared>(), Some(&Shared(frame)));
        });
    }
}

/// A body that panics gives its row back with what it changed, so an app that catches the panic reads
/// and lends the row on, in that frame and the next.
#[test]
fn a_caught_panic_gives_the_lent_row_back() {
    let id = WidgetId::from_hash("with-state-panic");
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        panic_probe::assert_panics_with("the app's own", || {
            ui.with_state::<u32, _>(id, |_, count| {
                *count += 1;
                panic!("the app's own");
            })
        });
        assert_eq!(ui.state::<u32>(id), Some(&1));
    });
    h.frame(|ui| ui.with_state::<u32, _>(id, |_, count| *count += 10));
    assert_eq!(h.window().state::<u32>(id), Some(&11));
}

#[test]
fn with_state_lends_a_row_across_widget_calls() {
    #[derive(Default, Debug, PartialEq)]
    struct Page {
        clicks: u32,
        note: String,
    }

    let id = WidgetId::from_hash("with-state-page");
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        ui.with_state::<Page, _>(id, |ui, page| {
            Panel::vstack().show(ui, |ui| {
                page.clicks += 1;
                Button::new("a").show(ui);
                page.note.push('x');
                Text::new(&page.note).show(ui);
                page.clicks += 10;
            });
        });
    });

    assert_eq!(
        h.ui().state::<Page>(id),
        Some(&Page {
            clicks: 11,
            note: "x".into(),
        }),
        "every write inside the scope lands back in the row",
    );
}

/// Restoring re-probes the store rather than holding a pointer; other same-`T` rows can
/// reallocate it.
#[test]
fn with_state_survives_the_body_growing_its_own_store() {
    let outer = WidgetId::from_hash("grow-outer");
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        ui.with_state::<u32, _>(outer, |ui, value| {
            *value = 7;
            for i in 0..64u64 {
                ui.with_state::<u32, _>(WidgetId::from_hash(("filler", i)), |_, s| *s = i as u32);
            }
        });
    });
    assert_eq!(h.ui().state::<u32>(outer), Some(&7));
}

#[test]
fn with_state_scopes_nest_by_type() {
    #[derive(Default, Debug)]
    struct App(u32);
    #[derive(Default, Debug)]
    struct Page(u32);

    let app_id = WidgetId::from_hash("nest-app");
    let page_id = WidgetId::from_hash("nest-page");
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        ui.with_state::<App, _>(app_id, |ui, app| {
            app.0 = 1;
            ui.with_state::<Page, _>(page_id, |_ui, page| {
                page.0 = 2;
            });
            app.0 += 10;
        });
    });
    assert_eq!(h.ui().state::<App>(app_id).map(|a| a.0), Some(11));
    assert_eq!(h.ui().state::<Page>(page_id).map(|p| p.0), Some(2));
}

#[test]
fn with_state_returns_the_body_value() {
    let id = WidgetId::from_hash("with-state-return");
    let mut h = Harness::mono(SURFACE);
    let out = h.frame_value(|ui| {
        ui.with_state::<u32, _>(id, |_ui, v| {
            *v = 5;
            *v * 3
        })
    });
    assert_eq!(out, 15);
    assert_eq!(h.ui().state::<u32>(id), Some(&5));
}

/// A singleton is one value per type for the `Ui`'s life, never swept as no node records its id.
#[test]
fn a_singleton_is_lent_across_widget_calls_and_kept() {
    #[derive(Default, Debug, PartialEq)]
    struct Shared(u32);

    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        assert_eq!(ui.singleton::<Shared>(), None, "nothing stored yet");
        ui.with_singleton::<Shared, _>(|ui, shared| {
            shared.0 += 1;
            Button::new("a").show(ui);
            shared.0 += 10;
        });
    });
    assert_eq!(h.ui().singleton::<Shared>(), Some(&Shared(11)));
    h.frame(|_| {});
    h.frame(|_| {});
    h.ui_mut()
        .with_singleton::<Shared, _>(|_, shared| shared.0 += 100);
    assert_eq!(
        h.ui().singleton::<Shared>(),
        Some(&Shared(111)),
        "kept across frames"
    );
}

/// A row a command makes for a widget the next record does not show goes after that record, so the
/// widget starts from its default when it shows; one for a widget that record shows, or a row it
/// lends, stays. Each later command on a row that waits changes the same row.
#[test]
fn a_row_asked_for_an_absent_widget_is_dropped_after_the_next_record() {
    let [shown, lent, absent] = ["shown", "lent", "absent"].map(WidgetId::from_hash);
    let record = |ui: &mut Ui| {
        Block::new().id(shown).size(5.0).show(ui);
        ui.with_state::<u32, _>(lent, |_, _| {});
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(|_| {});
    h.command(|commands| {
        for id in [shown, lent, absent] {
            commands.change_state(id, |count: &mut u32| *count += 7);
            commands.change_state(id, |count: &mut u32| *count += 1);
        }
    });
    let rows = |h: &Harness| [shown, lent, absent].map(|id| h.ui().state::<u32>(id).copied());
    assert_eq!(rows(&h), [Some(8); 3], "each waits for the record");
    h.frame(record);
    assert_eq!(rows(&h), [Some(8), Some(8), None]);
    h.frame(record);
    assert_eq!(rows(&h), [Some(8), Some(8), None]);
}
