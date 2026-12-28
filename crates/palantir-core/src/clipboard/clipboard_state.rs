//! [`ClipboardState`]: a clipboard's primary, and what this process holds in its place.

use crate::clipboard::error::ClipboardError;
use crate::clipboard::system_clipboard::{Content, SystemClipboard};
use crate::common::content_hash::ContentHash;
use crate::primitives::paint::image::Image;

/// A clipboard: the primary, when there is one, and what this process holds in its place.
#[derive(Debug)]
pub(super) struct ClipboardState {
    primary: Option<Box<dyn SystemClipboard>>,
    pub(super) held: Option<Held>,
    /// Whether a refused write was logged; the first is, so a refusing system clipboard shows in
    /// the log without a line per copy.
    pub(super) refusal_logged: bool,
}

/// What this process holds because the primary does not: the last write, where no primary is there
/// or it refused.
#[derive(Debug)]
pub(super) struct Held {
    pub(super) content: OwnedContent,
    /// What the primary showed when it refused, or in its first answer since where it gave none
    /// then. Anything else on a later read means another application copied since.
    primary_then: Option<PrimaryShown>,
}

/// What a primary holds, read only while this process holds a copy in its place.
#[derive(Debug, PartialEq, Eq)]
enum PrimaryShown {
    Text(String),
    Image(ContentHash),
    Nothing,
}

impl PrimaryShown {
    /// The text, or else the image, as a clipboard that holds a picture gives an empty text.
    fn of(primary: &mut dyn SystemClipboard) -> Result<Self, ClipboardError> {
        let text = primary.text()?;
        if !text.is_empty() {
            return Ok(Self::Text(text));
        }
        Ok(primary.image()?.map_or(Self::Nothing, |image| {
            Self::Image(ContentHash::of((image.size.to_array(), &image.pixels)))
        }))
    }
}

#[derive(Debug)]
pub(super) enum OwnedContent {
    Text(String),
    Image(Image),
}

impl ClipboardState {
    pub(super) const fn new(primary: Option<Box<dyn SystemClipboard>>) -> Self {
        Self {
            primary,
            held: None,
            refusal_logged: false,
        }
    }

    /// The clipboard's text, empty where it holds none. A read the primary refuses fails unless
    /// this process holds the clipboard. Refused: the text the primary last answered, which may no
    /// longer be what was copied; the cost is a paste that does nothing.
    pub(super) fn text(&mut self) -> Result<String, ClipboardError> {
        match self.held_now() {
            Some(OwnedContent::Text(text)) => return Ok(text.clone()),
            Some(OwnedContent::Image(_)) => return Ok(String::new()),
            None => {}
        }
        match &mut self.primary {
            Some(primary) => primary.text(),
            None => Ok(String::new()),
        }
    }

    /// The clipboard's image, on [`Self::text`]'s terms.
    pub(super) fn image(&mut self) -> Result<Option<Image>, ClipboardError> {
        match self.held_now() {
            Some(OwnedContent::Image(image)) => return Ok(Some(image.clone())),
            Some(OwnedContent::Text(_)) => return Ok(None),
            None => {}
        }
        match &mut self.primary {
            Some(primary) => primary.image(),
            None => Ok(None),
        }
    }

    /// One write: to the primary, and into this process where none is there or it refuses, so a
    /// copy is never lost. A refused primary is the system's and no caller's to handle, so the
    /// first refusal is logged and none returned.
    pub(super) fn write(&mut self, content: Content<'_>) {
        let primary_then = match &mut self.primary {
            None => None,
            Some(primary) => {
                let Err(cause) = primary.write(content) else {
                    self.held = None;
                    return;
                };
                if !self.refusal_logged {
                    self.refusal_logged = true;
                    log::warn!(
                        "the system clipboard refused a copy, which stays in this process: {cause}"
                    );
                }
                PrimaryShown::of(&mut **primary).ok()
            }
        };
        self.held = Some(Held {
            content: content.into_owned(),
            primary_then,
        });
    }

    /// What this process still holds: nothing once the primary shows another copy than it did as it
    /// refused, as another application copied since. A primary that gives no answer tells nothing.
    fn held_now(&mut self) -> Option<&OwnedContent> {
        let held = self.held.as_mut()?;
        if let Some(primary) = &mut self.primary
            && let Ok(shown) = PrimaryShown::of(&mut **primary)
        {
            match &held.primary_then {
                Some(then) if *then != shown => self.held = None,
                Some(_) => {}
                None => held.primary_then = Some(shown),
            }
        }
        self.held.as_ref().map(|held| &held.content)
    }
}

impl Content<'_> {
    fn into_owned(self) -> OwnedContent {
        match self {
            Self::Text(text) => OwnedContent::Text(text.to_owned()),
            Self::Image(image) => OwnedContent::Image(image.clone()),
        }
    }
}
