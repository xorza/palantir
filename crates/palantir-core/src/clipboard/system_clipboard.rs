//! [`SystemClipboard`]: the clipboard outside the process, as a host hands it in.

use crate::clipboard::error::ClipboardError;
use crate::primitives::paint::image::Image;
use std::error::Error;
use std::fmt;

/// The system's clipboard, which a [`Clipboard`](crate::clipboard::Clipboard) writes through first.
/// The host implements it, so what records and lays out reaches no OS, as egui keeps `arboard` in
/// [`egui-winit`](https://github.com/emilk/egui/blob/main/crates/egui-winit/src/clipboard.rs).
pub trait SystemClipboard: fmt::Debug {
    /// The text, empty where it holds none.
    fn text(&mut self) -> Result<String, ClipboardError>;

    /// The image, `None` where it holds none.
    fn image(&mut self) -> Result<Option<Image>, ClipboardError>;

    /// Replace what it holds. The error is for the log alone: a copy it refuses stays in this
    /// process.
    fn write(&mut self, content: Content<'_>) -> Result<(), Box<dyn Error>>;
}

/// What a write puts on the clipboard: text or an image, as a system clipboard holds one.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    Text(&'a str),
    Image(&'a Image),
}
