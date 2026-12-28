//! The clipboard, which keeps a copy the system refused.

mod clipboard_state;
pub(crate) mod error;
pub(crate) mod system_clipboard;

use crate::clipboard::clipboard_state::ClipboardState;
use crate::clipboard::error::ClipboardError;
use crate::clipboard::system_clipboard::{Content, SystemClipboard};
use crate::primitives::paint::image::Image;
use std::cell::RefCell;

/// The host's clipboard. It reads and writes text or an image.
#[derive(Debug)]
pub struct Clipboard {
    state: RefCell<ClipboardState>,
}

impl Clipboard {
    /// A clipboard over the system's, and over this process alone where there is none.
    pub const fn new(system: Option<Box<dyn SystemClipboard>>) -> Self {
        Self {
            state: RefCell::new(ClipboardState::new(system)),
        }
    }

    /// In-process only, for a host with no system clipboard to reach for.
    pub const fn memory() -> Self {
        Self::new(None)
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
    pub(crate) fn set_image(&self, image: &Image) {
        self.state.borrow_mut().write(Content::Image(image));
    }
}

#[doc(hidden)]
#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::clipboard::Clipboard;
    use crate::clipboard::error::ClipboardError;
    use crate::clipboard::system_clipboard::{Content, SystemClipboard};
    use crate::primitives::paint::image::Image;
    use std::cell::RefCell;
    use std::error::Error;
    use std::rc::Rc;

    /// What a [`Scripted`] backend holds and how it answers; a test changes it between calls.
    #[derive(Debug, Default)]
    pub struct ScriptedState {
        pub text: String,
        pub reject_writes: bool,
        pub reject_reads: bool,
        pub reads: usize,
        /// The image last written, cleared by a text write.
        pub image: Option<Image>,
    }

    #[derive(Clone, Debug)]
    pub struct Scripted(pub Rc<RefCell<ScriptedState>>);

    impl SystemClipboard for Scripted {
        fn text(&mut self) -> Result<String, ClipboardError> {
            let mut state = self.0.borrow_mut();
            state.reads += 1;
            if state.reject_reads {
                return Err(ClipboardError);
            }
            Ok(state.text.clone())
        }

        fn write(&mut self, content: Content<'_>) -> Result<(), Box<dyn Error>> {
            let mut state = self.0.borrow_mut();
            if state.reject_writes {
                return Err(ClipboardError.into());
            }
            state.text.clear();
            state.image = None;
            match content {
                Content::Text(text) => state.text.push_str(text),
                Content::Image(image) => state.image = Some(image.clone()),
            }
            Ok(())
        }

        fn image(&mut self) -> Result<Option<Image>, ClipboardError> {
            let mut state = self.0.borrow_mut();
            state.reads += 1;
            if state.reject_reads {
                return Err(ClipboardError);
            }
            Ok(state.image.clone())
        }
    }

    impl Clipboard {
        pub fn over_scripted(primary: Scripted) -> Self {
            Self::new(Some(Box::new(primary)))
        }
    }
}

#[cfg(test)]
mod tests;
