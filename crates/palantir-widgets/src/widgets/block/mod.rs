//! A decorated leaf rectangle: chrome, size, margin, no body.

use crate::widgets::valid;
use palantir_core::widget::{Leaf, Recorder, Widget};
use palantir_core::{Chrome, Configure, Response};

/// A leaf rectangle with optional chrome, size, margin and `Sense`: dividers, hit areas, swatches, spacers. Content inside needs a [`Panel`](crate::Panel).
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Block {
    widget: Widget,
    chrome: Option<Chrome>,
}

impl Block {
    #[track_caller]
    /// A block.
    pub fn new() -> Self {
        Self {
            widget: Widget::new(),
            chrome: None,
        }
    }

    /// Records the block.
    pub fn show(self, ui: &mut Recorder) -> Response {
        let chrome = self.chrome;
        self.widget.show(ui, chrome.as_ref(), Leaf, |_| {}).response
    }

    /// Paint `chrome`. `Block` is unthemed, so unset paints nothing.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        valid::chrome(&chrome);
        self.chrome = Some(chrome);
        self
    }
}

impl Configure for Block {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
