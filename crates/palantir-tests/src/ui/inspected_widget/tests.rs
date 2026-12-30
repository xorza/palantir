use glam::UVec2;
use palantir_core::internals::Ui;
use palantir_core::parts::sense;
use palantir_core::{Configure, InspectedWidget, Sense, Visibility, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{Button, Grid, Panel, Scroll, Text, TextEdit, Track};

/// A button "Save", a disabled button "Off", a clickable row "Open" holding a nested button
/// "Inner", hidden, collapsed and unpainted text and one in a grid with no rows, a text field
/// "draft", and a button scrolled out of a 40-unit-tall scroll area. Each is listed once; the row
/// keeps "Open" and leaves "Inner" to the inner button; only "Off" is disabled; the scrolled-out
/// button is clipped and keeps its text.
#[test]
fn interactive_widgets_are_listed_with_their_own_text() {
    let save = WidgetId::from_hash("inspect.save");
    let off = WidgetId::from_hash("inspect.off");
    let row = WidgetId::from_hash("inspect.row");
    let inner = WidgetId::from_hash("inspect.inner");
    let edit = WidgetId::from_hash("inspect.edit");
    let hidden = WidgetId::from_hash("inspect.hidden");
    let mut draft = String::from("draft");
    let mut scene = |ui: &mut Ui| {
        Panel::vstack().id_salt("inspect.root").show(ui, |ui| {
            Button::new().id(save).label("Save").show(ui);
            Button::new().id(off).label("Off").disabled(true).show(ui);
            Panel::hstack().id(row).sense(Sense::CLICK).show(ui, |ui| {
                Text::new("Open").show(ui);
                Button::new().id(inner).label("Inner").show(ui);
                Text::new("Unpainted")
                    .visibility(Visibility::Hidden)
                    .show(ui);
                Panel::hstack()
                    .id_salt("inspect.hidden_panel")
                    .visibility(Visibility::Hidden)
                    .show(ui, |ui| {
                        Text::new("Under hidden").show(ui);
                    });
                Text::new("Collapsed")
                    .visibility(Visibility::Collapsed)
                    .show(ui);
                let no_rows = Grid::new().auto_id().cols(&[Track::FILL]).rows(&[]);
                no_rows.show(ui, |grid| {
                    Text::new("Put nowhere").show(grid.ui());
                });
            });
            TextEdit::live(ui, edit, &mut draft).show(ui);
            Scroll::vertical()
                .id_salt("inspect.scroll")
                .size((120.0, 40.0))
                .show(ui, |ui| {
                    Panel::vstack()
                        .id_salt("inspect.spacer")
                        .size((100.0, 200.0))
                        .show(ui, |_| {});
                    Button::new().id(hidden).label("Hidden").show(ui);
                });
        });
    };
    let mut h = Harness::new(UVec2::new(400, 300));
    h.prime(2, &mut scene);

    let mut out = Vec::new();
    h.shown().inspect(&mut out);
    let find = |id: WidgetId| -> &InspectedWidget {
        let found: Vec<_> = out.iter().filter(|widget| widget.id == id).collect();
        assert_eq!(found.len(), 1, "{id:?} is listed once: {out:#?}");
        found[0]
    };

    for (id, text) in [
        (save, "Save"),
        (off, "Off"),
        (row, "Open"),
        (inner, "Inner"),
        (edit, "draft"),
        (hidden, "Hidden"),
    ] {
        let widget = find(id);
        assert_eq!(widget.text, text, "{id:?}");
        assert_eq!(
            Some(widget.rect),
            h.rect(id),
            "{id:?}: the rect the pointer hits"
        );
    }
    assert!(sense::clicks(find(save).sense), "a button takes clicks");
    assert!(sense::clicks(find(row).sense), "the row was given CLICK");
    assert!(find(edit).focusable, "a text field takes focus");
    assert!(find(off).disabled && !find(save).disabled && !find(inner).disabled);
    assert!(!find(save).clipped && !find(edit).clipped);
    assert!(find(hidden).clipped, "200 units down a 40-unit scroll area");
}
