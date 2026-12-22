//! [`ClipboardState`]: a clipboard's backends, and which one holds the clipboard.

use crate::clipboard::error::ClipboardError;
#[cfg(test)]
use crate::clipboard::internals::Scripted;
use crate::clipboard::memory_backend::{Keep, MemoryBackend};
#[cfg(feature = "system-clipboard")]
use crate::clipboard::system_backend::SystemBackend;
use crate::primitives::paint::image::Image;

/// A clipboard's backends and which one holds the clipboard: the primary, when there is one, and
/// the in-process buffer beside it, which every write reaches, so a copy is never lost.
#[derive(Debug)]
pub(super) struct ClipboardState {
    primary: Option<Primary>,
    pub(super) memory: MemoryBackend,
    authority: Authority,
    /// Whether the buffer holds what the primary last answered or was last written.
    mirror_cur: bool,
    /// Whether a refused write was logged; the first is, so a refusing system clipboard shows in
    /// the log without a line per copy.
    pub(super) refusal_logged: bool,
}

impl ClipboardState {
    pub(super) const fn new(primary: Option<Primary>) -> Self {
        Self {
            primary,
            memory: MemoryBackend {
                text: String::new(),
                image: None,
            },
            authority: Authority::Primary,
            mirror_cur: false,
            refusal_logged: false,
        }
    }

    pub(super) fn text(&mut self) -> Result<String, ClipboardError> {
        let Some(primary) = self.primary.as_mut() else {
            return Ok(self.memory.text.clone());
        };
        let read = primary.text();
        if self.authority.fallback_holds(read.as_deref().ok()) {
            return Ok(self.memory.text.clone());
        }
        match read {
            Ok(text) => {
                self.memory.write(Content::Text(&text), Keep::Copy);
                self.mirror_cur = true;
                Ok(text)
            }
            Err(_) if self.mirror_cur => Ok(self.memory.text.clone()),
            Err(error) => Err(error),
        }
    }

    /// The clipboard's image, from the backend that holds the clipboard. A read the primary
    /// refuses fails: the buffer keeps no copy of what the primary holds.
    pub(super) fn image(&mut self) -> Result<Option<Image>, ClipboardError> {
        let Some(primary) = self.primary.as_mut() else {
            return Ok(self.memory.image.clone());
        };
        if matches!(self.authority, Authority::Fallback { .. }) {
            let text = primary.text();
            if self.authority.fallback_holds(text.as_deref().ok()) {
                return Ok(self.memory.image.clone());
            }
        }
        primary.image()
    }

    /// One write through both backends: the primary first, then the buffer always, so a refused
    /// primary leaves the copy readable in process. A refused primary is the system's and no
    /// caller's to handle, so the first refusal is logged and none returned.
    pub(super) fn write(&mut self, content: Content<'_>) {
        let Some(primary) = self.primary.as_mut() else {
            self.memory.write(content, Keep::Copy);
            return;
        };
        if primary.write(content).is_ok() {
            self.memory.write(content, Keep::Nothing);
            self.authority = Authority::Primary;
        } else {
            self.memory.write(content, Keep::Copy);
            self.authority = Authority::Fallback {
                primary_then: primary.text().ok(),
            };
            if !self.refusal_logged {
                self.refusal_logged = true;
                log::warn!("the system clipboard refused a copy; it stays in this process");
            }
        }
        self.mirror_cur = true;
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Authority {
    Primary,
    /// The last write reached only the fallback. `primary_then` is what the primary held then; any
    /// other value on a later read means another application copied since.
    Fallback {
        primary_then: Option<String>,
    },
}

impl Authority {
    /// Whether the fallback holds the clipboard: the last write reached only it, and the
    /// primary's text, `primary_text`, is what it held then. Another value means another
    /// application copied since. `None`, a primary that gave no text, tells nothing, so the
    /// fallback keeps it.
    fn fallback_holds(&mut self, primary_text: Option<&str>) -> bool {
        let Self::Fallback { primary_then } = self else {
            return false;
        };
        let Some(text) = primary_text else {
            return true;
        };
        if primary_then.as_deref().is_some_and(|then| then != text) {
            *self = Self::Primary;
            return false;
        }
        primary_then.get_or_insert_with(|| text.to_owned());
        true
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
