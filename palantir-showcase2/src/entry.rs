//! [`Entry`]: what the tour knows of a page before it shows it.

use std::fmt::{self, Display, Formatter};

use palantir::{Shortcut, ShortcutMods, Ui};

use crate::app_state::AppState;
use crate::look::kit::Kit;

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) kind: PageKind,
    pub(crate) label: &'static str,
    pub(crate) blurb: &'static str,
    /// What the page answers to, shown as keycaps in its header.
    pub(crate) gestures: &'static [Gesture],
    pub(crate) source: Source,
    pub(crate) show: fn(&mut Ui, &mut AppState, Kit),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PageKind {
    /// A page of the first showcase, until its feature has a stage.
    Old(Flow),
}

/// How the shell hosts an old page's body.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Flow {
    /// Wrapped in a vertical `Scroll`, so it may exceed the window.
    Scroll,
    /// Handed the card's leftover height, for pages whose demo is a viewport.
    Fill,
}

/// A key, a wheel or a move of the pointer; its `Display` is the platform's label.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Gesture {
    Chord(Shortcut),
    /// The wheel, with these held.
    Wheel(ShortcutMods),
    /// A move no key names: "drag", "pinch".
    Act(&'static str),
}

impl Display for Gesture {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Chord(chord) => chord.fmt(f),
            Self::Wheel(ShortcutMods::NONE) => f.write_str("wheel"),
            Self::Wheel(mods) => write!(f, "{mods} wheel"),
            Self::Act(act) => f.write_str(act),
        }
    }
}

/// A file of the crate, from [`source!`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source {
    /// From the repository's root.
    pub(crate) path: &'static str,
}

/// The [`Source`] at a path from the crate's root; a path no file has does not compile.
macro_rules! source {
    ($path:literal) => {{
        let _ = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $path));
        $crate::entry::Source {
            path: concat!("palantir-showcase2/", $path),
        }
    }};
}
pub(crate) use source;

#[cfg(test)]
mod tests {
    use palantir::{Key, Shortcut, ShortcutMods};

    use crate::entry::Gesture;

    /// A chord and a held wheel read as the platform writes them: `⌘K` and `⌘ wheel` on macOS,
    /// `Ctrl+K` and `Ctrl wheel` elsewhere; a bare wheel and an act read alike on every one.
    #[test]
    fn a_gesture_reads_as_its_platform_writes_it() {
        let labels = [
            Gesture::Chord(Shortcut::ctrl('K')),
            Gesture::Chord(Shortcut::new(ShortcutMods::SHIFT, Key::Tab)),
            Gesture::Wheel(ShortcutMods::CTRL),
            Gesture::Wheel(ShortcutMods::NONE),
            Gesture::Act("drag bar"),
        ]
        .map(|gesture| gesture.to_string());
        let written = if cfg!(target_os = "macos") {
            ["⌘K", "⇧⇥", "⌘ wheel", "wheel", "drag bar"]
        } else {
            ["Ctrl+K", "Shift+Tab", "Ctrl wheel", "wheel", "drag bar"]
        };
        assert_eq!(labels, written);
    }
}
