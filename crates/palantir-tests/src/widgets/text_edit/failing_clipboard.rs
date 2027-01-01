//! A field over a system clipboard that refuses what it is asked.

use glam::UVec2;
use palantir_core::parts::{Clipboard, EffectRegistry, ImageRegistry, UiResources};
use palantir_core::suite_internals::{Scripted, ScriptedState};
use palantir_core::{Key, Shortcut, TextShaper, WidgetId};
use palantir_host::Harness;
use palantir_widgets::TextEdit;
use palantir_widgets::internals::TextEditState;
use std::cell::RefCell;
use std::rc::Rc;

/// A cut whose copy is refused still cuts, and the window keeps the copy itself. A clipboard that
/// refuses a read is not empty: the paste is dropped whole, the selection stays, and the next key
/// replaces it.
#[test]
fn a_refused_clipboard_loses_no_text() {
    const ID: WidgetId = WidgetId::named("field");
    let system = Rc::new(RefCell::new(ScriptedState::default()));
    let resources = UiResources::new(
        TextShaper::mono(),
        Clipboard::over_scripted(Scripted(Rc::clone(&system))),
        ImageRegistry::default(),
        EffectRegistry::default(),
    );
    let mut h = Harness::from_resources(resources, UVec2::new(200, 80));
    let mut buf = String::from("hello");
    let mut press = |h: &mut Harness, shortcut: Shortcut| {
        h.key(shortcut);
        h.frame(|ui| {
            TextEdit::live(ui, ID, &mut buf).show(ui);
        });
        buf.clone()
    };
    h.command(|commands| commands.focus(ID));
    press(&mut h, Shortcut::ctrl('A'));

    system.borrow_mut().reject_writes = true;
    assert_eq!(press(&mut h, Shortcut::ctrl('X')), "");
    assert_eq!(h.clipboard_text().as_deref(), Some("hello"));
    assert_eq!(press(&mut h, Shortcut::ctrl('V')), "hello");

    press(&mut h, Shortcut::ctrl('A'));
    *system.borrow_mut() = ScriptedState {
        text: String::from("another copy"),
        reject_reads: true,
        ..ScriptedState::default()
    };
    press(&mut h, Shortcut::ctrl('C'));
    assert_eq!(press(&mut h, Shortcut::ctrl('V')), "hello");
    let edit = &h.state::<TextEditState>(ID).unwrap().edit;
    assert_eq!((edit.selection, edit.caret.byte), (Some(0), 5));
    assert_eq!(press(&mut h, Shortcut::key(Key::Char('x'))), "x");
}
