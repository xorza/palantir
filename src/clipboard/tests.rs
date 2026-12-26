use crate::clipboard::clipboard_state::{Held, OwnedContent};
use std::cell::RefCell;
use std::rc::Rc;

use crate::clipboard::Clipboard;
use crate::clipboard::error::ClipboardError;
use crate::clipboard::test_internals::{Scripted, ScriptedState};
use crate::primitives::paint::image::Image;
use glam::UVec2;
use std::error;

impl Clipboard {
    fn buffer_has_image(&self) -> bool {
        matches!(
            self.state.borrow().held,
            Some(Held {
                content: OwnedContent::Image(_),
                ..
            })
        )
    }
}

#[test]
fn memory_clipboards_roundtrip_and_are_isolated() {
    let first = Clipboard::memory();
    let second = Clipboard::memory();

    first.set_text("clipboard-test-roundtrip-✓");

    assert_eq!(
        first.text().unwrap().as_deref(),
        Some("clipboard-test-roundtrip-✓")
    );
    assert_eq!(second.text().unwrap(), None);
}

#[test]
fn clones_share_one_clipboard() {
    let first = Clipboard::memory();
    let second = first.clone();

    first.set_text("shared");

    assert_eq!(second.text().unwrap().as_deref(), Some("shared"));
}

/// The error crosses the public surface, so it owes the impls a caller needs to box and print it.
#[test]
fn unavailable_reports_itself_as_an_error() {
    let boxed: Box<dyn error::Error> = Box::new(ClipboardError);
    assert_eq!(boxed.to_string(), "no clipboard backend could answer");
}

fn primary(text: &str) -> Rc<RefCell<ScriptedState>> {
    Rc::new(RefCell::new(ScriptedState {
        text: String::from(text),
        ..ScriptedState::default()
    }))
}

fn over(primary: &Rc<RefCell<ScriptedState>>) -> Clipboard {
    Clipboard::over_scripted(Scripted(Rc::clone(primary)))
}

/// A write the primary refused is held here and answers until the primary shows a later copy, text
/// or an image.
#[test]
fn failed_primary_write_holds_until_another_copy() {
    let primary = primary("stale");
    let clipboard = over(&primary);
    primary.borrow_mut().reject_writes = true;

    clipboard.set_text("fresh");
    assert!(
        clipboard.state.borrow().refusal_logged,
        "the refusal is logged"
    );
    assert_eq!(primary.borrow().reads, 1);
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("fresh"));
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("fresh"));
    assert_eq!(primary.borrow().reads, 3);

    primary.borrow_mut().text = String::from("external");
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("external"));

    primary.borrow_mut().text = String::from("later");
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("later"));

    primary.borrow_mut().reject_writes = false;
    clipboard.set_text("replacement");
    assert!(
        clipboard.state.borrow().refusal_logged,
        "once for the clipboard's life: a later refusal logs nothing"
    );
    assert_eq!(primary.borrow().text, "replacement");
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("replacement"));

    // A copy the primary takes ends the held one, also where it is the text the primary held as
    // it refused.
    primary.borrow_mut().reject_writes = true;
    clipboard.set_text("held");
    primary.borrow_mut().reject_writes = false;
    clipboard.set_text("replacement");
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("replacement"));
}

/// A held copy gives way to an image another application copies, onto text, onto nothing and onto
/// an earlier image alike, and stays while the primary shows the image it refused over.
#[test]
fn an_image_copied_elsewhere_ends_a_held_copy() {
    let one = Image::from_srgba8(UVec2::ONE, vec![1; 4]).unwrap();
    let two = Image::from_srgba8(UVec2::ONE, vec![2; 4]).unwrap();
    for (text, before) in [("stale", None), ("", None), ("", Some(one))] {
        let primary = primary(text);
        primary.borrow_mut().image.clone_from(&before);
        primary.borrow_mut().reject_writes = true;
        let clipboard = over(&primary);
        clipboard.set_text("fresh");
        assert_eq!(clipboard.image(), Ok(None), "{text:?}, {before:?}");
        assert_eq!(clipboard.text().unwrap().as_deref(), Some("fresh"));

        primary.borrow_mut().text.clear();
        primary.borrow_mut().image = Some(two.clone());
        assert_eq!(
            clipboard.image(),
            Ok(Some(two.clone())),
            "{text:?}, {before:?}"
        );
        assert_eq!(clipboard.text().unwrap(), None);
    }
}

/// A primary unreadable at write time takes its first later answer as the reference.
#[test]
fn unread_primary_takes_its_next_answer_as_the_reference() {
    let primary = primary("stale");
    let clipboard = over(&primary);
    primary.borrow_mut().reject_writes = true;
    primary.borrow_mut().reject_reads = true;

    clipboard.set_text("fresh");
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("fresh"));

    primary.borrow_mut().reject_reads = false;
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("fresh"));

    primary.borrow_mut().text = String::from("external");
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("external"));
}

/// A read the primary refuses is an error wherever the primary holds the clipboard, whatever it
/// answered or took before: it may hold another application's copy since.
#[test]
fn a_refused_read_never_answers_an_older_copy() {
    let primary = primary("A");
    let clipboard = over(&primary);
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("A"));
    primary.borrow_mut().text = String::from("B");
    primary.borrow_mut().reject_reads = true;
    assert_eq!(clipboard.text(), Err(ClipboardError));

    clipboard.set_text("copied");
    assert_eq!(primary.borrow().text, "copied");
    assert_eq!(clipboard.text(), Err(ClipboardError));
    primary.borrow_mut().reject_reads = false;
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("copied"));
}

/// An image copy replaces the text and reads back, and a text copy replaces the image: in
/// memory, through a primary that takes it, and through one that refuses it, where this process
/// holds it until another application copies. It holds one only where no primary took the image, so
/// a primary that refuses a read fails an image read.
#[test]
fn an_image_copy_replaces_the_text_and_reads_back() {
    let image = Image::blank(UVec2::new(2, 3));

    let memory = Clipboard::memory();
    assert_eq!(memory.image(), Ok(None), "empty");
    memory.set_text("text");
    memory.set_image(&image);
    assert_eq!(memory.text().unwrap(), None);
    assert_eq!(memory.image(), Ok(Some(image.clone())));
    assert!(memory.buffer_has_image());
    memory.set_text("text");
    assert_eq!(memory.image(), Ok(None), "a text copy replaces it");

    let taking = primary("text");
    let clipboard = over(&taking);
    clipboard.set_image(&image);
    assert_eq!(taking.borrow().image, Some(image.clone()));
    assert!(!clipboard.buffer_has_image(), "the primary holds it");
    assert_eq!(clipboard.text().unwrap(), None);
    assert_eq!(clipboard.image(), Ok(Some(image.clone())));
    taking.borrow_mut().reject_reads = true;
    assert_eq!(clipboard.image(), Err(ClipboardError));

    let refusing = primary("stale");
    let clipboard = over(&refusing);
    clipboard.set_text("copied");
    refusing.borrow_mut().reject_writes = true;
    clipboard.set_image(&image);
    assert_eq!(refusing.borrow().image, None);
    assert!(clipboard.buffer_has_image(), "no primary took it");
    assert_eq!(clipboard.text().unwrap(), None);
    assert_eq!(clipboard.image(), Ok(Some(image)), "held in this process");
    refusing.borrow_mut().text = String::from("external");
    assert_eq!(
        clipboard.image(),
        Ok(None),
        "another application copied text"
    );
    assert_eq!(clipboard.text().unwrap().as_deref(), Some("external"));
}
