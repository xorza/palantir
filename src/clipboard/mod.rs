//! Cloneable clipboard capability, which keeps a copy the system refused.

mod clipboard_state;
pub(crate) mod error;
#[cfg(feature = "system-clipboard")]
mod system_backend;

use crate::clipboard::clipboard_state::{ClipboardState, Content, Primary};
use crate::clipboard::error::ClipboardError;
#[cfg(feature = "system-clipboard")]
use crate::clipboard::system_backend::SystemBackend;
use crate::primitives::paint::image::Image;
use std::cell::RefCell;
use std::rc::Rc;

/// The host's clipboard, a cheap `Rc` clone a widget can hold. Obtained only from
/// [`Ui::clipboard`](crate::Ui::clipboard). It reads and writes text or an image.
#[derive(Clone, Debug)]
pub struct Clipboard {
    state: Rc<RefCell<ClipboardState>>,
}

impl Clipboard {
    fn new(primary: Option<Primary>) -> Self {
        Self {
            state: Rc::new(RefCell::new(ClipboardState::new(primary))),
        }
    }

    /// In-process only, for a host with no system backend to reach for.
    pub(crate) fn memory() -> Self {
        Self::new(None)
    }

    #[cfg(feature = "system-clipboard")]
    pub(crate) fn system_or_memory() -> Self {
        Self::new(SystemBackend::open().map(Primary::System))
    }

    /// The clipboard's text, `None` when it holds none.
    ///
    /// # Errors
    ///
    /// When the system refuses the read, unless this process holds a copy the system refused.
    pub fn text(&self) -> Result<Option<String>, ClipboardError> {
        self.state
            .borrow_mut()
            .text()
            .map(|text| (!text.is_empty()).then_some(text))
    }

    /// Replace the clipboard's text. It always lands: a system clipboard that refuses it leaves
    /// it in this process, where a read answers it until another application copies, as egui's
    /// `copy_text` reports nothing. Refused: arboard's `Err` for a write the system refused,
    /// which each caller would have to interpret.
    pub fn set_text(&self, text: &str) {
        self.state.borrow_mut().write(Content::Text(text));
    }

    /// The clipboard's image, `None` when it holds none, as after a copy of text.
    ///
    /// # Errors
    ///
    /// As [`Self::text`].
    pub fn image(&self) -> Result<Option<Image>, ClipboardError> {
        self.state.borrow_mut().image()
    }

    /// Replace the clipboard's contents with `image`, which other applications paste as a
    /// picture. It always lands, as [`Self::set_text`] does.
    pub fn set_image(&self, image: &Image) {
        self.state.borrow_mut().write(Content::Image(image));
    }
}

#[cfg(test)]
pub(crate) mod internals {
    use crate::clipboard::Clipboard;
    use crate::clipboard::clipboard_state::{Content, Held, OwnedContent, Primary};
    use crate::clipboard::error::ClipboardError;
    use crate::primitives::paint::image::Image;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// What a [`Scripted`] backend holds and how it answers; a test changes it between calls.
    #[derive(Debug, Default)]
    pub(crate) struct ScriptedState {
        pub(crate) text: String,
        pub(crate) reject_writes: bool,
        pub(crate) reject_reads: bool,
        pub(crate) reads: usize,
        /// The image last written, cleared by a text write.
        pub(crate) image: Option<Image>,
    }

    #[derive(Clone, Debug)]
    pub(crate) struct Scripted(pub(crate) Rc<RefCell<ScriptedState>>);

    impl Scripted {
        pub(super) fn text(&self) -> Result<String, ClipboardError> {
            let mut state = self.0.borrow_mut();
            state.reads += 1;
            if state.reject_reads {
                return Err(ClipboardError);
            }
            Ok(state.text.clone())
        }

        pub(super) fn write(&self, content: Content<'_>) -> Result<(), ClipboardError> {
            let mut state = self.0.borrow_mut();
            if state.reject_writes {
                return Err(ClipboardError);
            }
            state.text.clear();
            state.image = None;
            match content {
                Content::Text(text) => state.text.push_str(text),
                Content::Image(image) => state.image = Some(image.clone()),
            }
            Ok(())
        }

        pub(super) fn image(&self) -> Result<Option<Image>, ClipboardError> {
            let mut state = self.0.borrow_mut();
            state.reads += 1;
            if state.reject_reads {
                return Err(ClipboardError);
            }
            Ok(state.image.clone())
        }
    }

    impl Clipboard {
        pub(crate) fn buffer_has_image(&self) -> bool {
            matches!(
                self.state.borrow().held,
                Some(Held {
                    content: OwnedContent::Image(_),
                    ..
                })
            )
        }

        pub(crate) fn over_scripted(primary: Scripted) -> Self {
            Self::new(Some(Primary::Scripted(primary)))
        }
    }
}

#[cfg(test)]
mod tests;
