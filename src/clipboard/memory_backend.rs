//! [`MemoryBackend`]: the clipboard kept in this process.

use crate::clipboard::clipboard_state::Content;
use crate::primitives::paint::image::Image;

/// The in-process buffer: text or an image, as a system clipboard holds one.
#[derive(Debug, Default)]
pub(super) struct MemoryBackend {
    pub(super) text: String,
    pub(super) image: Option<Image>,
}

impl MemoryBackend {
    /// `content` written: text replaces the image and an image the text, so a text read answers
    /// empty after an image; of an image, the buffer keeps what `keep` says.
    pub(super) fn write(&mut self, content: Content<'_>, keep: Keep) {
        self.text.clear();
        match content {
            Content::Text(text) => {
                self.text.push_str(text);
                self.image = None;
            }
            Content::Image(image) => {
                self.image = match keep {
                    Keep::Copy => Some(image.clone()),
                    Keep::Nothing => None,
                };
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keep {
    /// A copy: no primary took the image, so a read answers from the buffer.
    Copy,
    /// No copy: the primary took the image and an image read goes there.
    Nothing,
}
