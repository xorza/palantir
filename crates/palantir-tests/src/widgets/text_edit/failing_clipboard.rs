//! A field and an app over a system clipboard that refuses what it is asked.

use glam::UVec2;
use palantir_core::internals::{Scripted, ScriptedState};
use palantir_core::parts::{Clipboard, EffectRegistry, ImageRegistry, UiResources};
use palantir_core::{ClipboardError, Commands, Image, Key, Shortcut, TextShaper, WidgetId, Window};
use palantir_host::Harness;
use palantir_host::internals::Taking;
use palantir_widgets::TextEdit;
use palantir_widgets::internals::TextEditState;
use std::cell::RefCell;
use std::rc::Rc;

/// What a window shares, over the clipboard `system` scripts.
fn over(system: &Rc<RefCell<ScriptedState>>) -> UiResources {
    UiResources::new(
        TextShaper::mono(),
        Clipboard::over_scripted(Scripted(Rc::clone(system))),
        ImageRegistry::default(),
        EffectRegistry::default(),
    )
}

/// A cut whose copy is refused still cuts, and the window keeps the copy itself. A clipboard that
/// refuses a read is not empty: the paste is dropped whole, the selection stays, and the next key
/// replaces it.
#[test]
fn a_refused_clipboard_loses_no_text() {
    const ID: WidgetId = WidgetId::named("field");
    let system = Rc::new(RefCell::new(ScriptedState::default()));
    let mut h = Harness::from_resources(over(&system), UVec2::new(200, 80));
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

/// An app that pastes hears what the clipboard holds of the kind it asked for, that it holds none, or
/// that the system refused the read.
#[test]
fn a_paste_of_the_app_tells_nothing_from_refused() {
    type Pasted = (
        Result<Option<String>, ClipboardError>,
        Result<Option<Image>, ClipboardError>,
    );
    #[derive(Debug, Default)]
    struct Pastes {
        text: Option<Result<Option<String>, ClipboardError>>,
        image: Option<Result<Option<Image>, ClipboardError>>,
    }
    #[derive(Debug)]
    enum Action {
        Paste,
        Text(Result<Option<String>, ClipboardError>),
        Image(Result<Option<Image>, ClipboardError>),
    }

    let image = Image::blank(UVec2::ONE);
    let held = |text: &str, image: Option<&Image>, reject_reads| ScriptedState {
        text: text.to_owned(),
        image: image.cloned(),
        reject_reads,
        ..ScriptedState::default()
    };
    let cases: [(ScriptedState, Pasted); 4] = [
        (
            held("words", None, false),
            (Ok(Some("words".to_owned())), Ok(None)),
        ),
        (
            held("", Some(&image), false),
            (Ok(None), Ok(Some(image.clone()))),
        ),
        (held("", None, false), (Ok(None), Ok(None))),
        (
            held("words", None, true),
            (Err(ClipboardError), Err(ClipboardError)),
        ),
    ];
    let system = Rc::new(RefCell::new(ScriptedState::default()));
    let mut h = Harness::acting_over(over(&system), UVec2::new(200, 80));
    let mut app = Taking::new(
        Pastes::default(),
        |pastes: &mut Pastes, action, _: &Window, commands: &mut Commands<Action>| match action {
            Action::Paste => {
                commands.paste_text(Action::Text);
                commands.paste_image(Action::Image);
            }
            Action::Text(text) => pastes.text = Some(text),
            Action::Image(image) => pastes.image = Some(image),
        },
        |ui, _: &Pastes| ui.on_shortcut(Shortcut::ctrl('P'), |_| Action::Paste),
    );
    h.frame_app(&mut app);
    for (holds, (text, image)) in cases {
        let case = format!("{holds:?}");
        *system.borrow_mut() = holds;
        h.key(Shortcut::ctrl('P'));
        h.frame_app(&mut app);
        assert_eq!(app.state.text.take(), Some(text), "{case}");
        assert_eq!(app.state.image.take(), Some(image), "{case}");
    }
}
