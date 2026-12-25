//! [`ClipboardState`]: a clipboard's primary, and what this process holds in its place.

use crate::clipboard::error::ClipboardError;
#[cfg(feature = "system-clipboard")]
use crate::clipboard::system_backend::SystemBackend;
#[cfg(test)]
use crate::clipboard::test_internals::Scripted;
use crate::primitives::paint::image::Image;

/// A clipboard: the primary, when there is one, and what this process holds in its place.
#[derive(Debug)]
pub(super) struct ClipboardState {
    primary: Option<Primary>,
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
    /// The primary's text when it refused, or its first answer since where it gave none then. Any
    /// other text on a later read means another application copied since.
    primary_then: Option<String>,
}

#[derive(Debug)]
pub(super) enum OwnedContent {
    Text(String),
    Image(Image),
}

impl ClipboardState {
    pub(super) const fn new(primary: Option<Primary>) -> Self {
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
        let read = match &mut self.primary {
            Some(primary) => primary.text(),
            None => Ok(String::new()),
        };
        match self.held_against(read.as_deref().ok()) {
            Some(OwnedContent::Text(text)) => Ok(text.clone()),
            Some(OwnedContent::Image(_)) => Ok(String::new()),
            None => read,
        }
    }

    /// The clipboard's image, on [`Self::text`]'s terms.
    pub(super) fn image(&mut self) -> Result<Option<Image>, ClipboardError> {
        if self.held.is_some() {
            let read = self
                .primary
                .as_mut()
                .and_then(|primary| primary.text().ok());
            match self.held_against(read.as_deref()) {
                Some(OwnedContent::Image(image)) => return Ok(Some(image.clone())),
                Some(OwnedContent::Text(_)) => return Ok(None),
                None => {}
            }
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
                if primary.write(content).is_ok() {
                    self.held = None;
                    return;
                }
                if !self.refusal_logged {
                    self.refusal_logged = true;
                    log::warn!("the system clipboard refused a copy; it stays in this process");
                }
                primary.text().ok()
            }
        };
        self.held = Some(Held {
            content: content.into_owned(),
            primary_then,
        });
    }

    /// What this process holds, against the primary's present text `primary_text`: dropped where
    /// that is another than it held then, as another application copied since. `None`, a primary
    /// that gave no text, tells nothing.
    fn held_against(&mut self, primary_text: Option<&str>) -> Option<&OwnedContent> {
        if let (Some(held), Some(text)) = (&mut self.held, primary_text) {
            match &held.primary_then {
                Some(then) if then != text => self.held = None,
                Some(_) => {}
                None => held.primary_then = Some(text.to_owned()),
            }
        }
        self.held.as_ref().map(|held| &held.content)
    }
}

/// The clipboard outside the process a [`Clipboard`](crate::Clipboard) writes through first: the OS
/// clipboard, or in this crate's tests one they script.
#[derive(Debug)]
pub(super) enum Primary {
    #[cfg(feature = "system-clipboard")]
    System(SystemBackend),
    /// A backend a test scripts: it holds text and refuses as told.
    #[cfg(test)]
    Scripted(Scripted),
}

#[cfg_attr(
    not(feature = "system-clipboard"),
    expect(
        clippy::needless_pass_by_ref_mut,
        reason = "only the system clipboard's calls take `&mut`"
    )
)]
#[cfg_attr(
    not(any(feature = "system-clipboard", test)),
    expect(
        unused_variables,
        clippy::missing_const_for_fn,
        reason = "with no system clipboard and no test backend, no primary exists, so each \
                  match is empty"
    )
)]
impl Primary {
    fn text(&mut self) -> Result<String, ClipboardError> {
        match *self {
            #[cfg(feature = "system-clipboard")]
            Self::System(ref mut system) => system.text(),
            #[cfg(test)]
            Self::Scripted(ref scripted) => scripted.text(),
        }
    }

    fn image(&mut self) -> Result<Option<Image>, ClipboardError> {
        match *self {
            #[cfg(feature = "system-clipboard")]
            Self::System(ref mut system) => system.image(),
            #[cfg(test)]
            Self::Scripted(ref scripted) => scripted.image(),
        }
    }

    fn write(&mut self, content: Content<'_>) -> Result<(), ClipboardError> {
        match *self {
            #[cfg(feature = "system-clipboard")]
            Self::System(ref mut system) => system.write(content),
            #[cfg(test)]
            Self::Scripted(ref scripted) => scripted.write(content),
        }
    }
}

/// What a write puts on the clipboard: text or an image, as a system clipboard holds one.
#[derive(Clone, Copy, Debug)]
pub(super) enum Content<'a> {
    Text(&'a str),
    Image(&'a Image),
}

impl Content<'_> {
    fn into_owned(self) -> OwnedContent {
        match self {
            Self::Text(text) => OwnedContent::Text(text.to_owned()),
            Self::Image(image) => OwnedContent::Image(image.clone()),
        }
    }
}
