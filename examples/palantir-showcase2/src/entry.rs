//! [`Entry`]: what the tour knows of a page before it shows it.

use std::fmt::{self, Display, Formatter};

use palantir::{Shortcut, ShortcutMods};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::look::kit::Kit;
use crate::page::Page;

#[derive(Debug)]
pub(crate) struct Entry {
    pub(crate) kind: PageKind,
    pub(crate) label: &'static str,
    pub(crate) blurb: &'static str,
    /// What the page answers to, shown as keycaps in its header.
    pub(crate) gestures: &'static [Gesture],
    pub(crate) source: Source,
    /// Ready what the page keeps, ahead of its records.
    pub(crate) prepare: fn(&mut AppState),
    pub(crate) show: fn(&mut Ui, &AppState, Kit),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum PageKind {
    Home,
    /// A small app of its own.
    Sample,
    Feature(Feature),
    /// What a person checks by hand.
    Checks,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Feature {
    pub(crate) group: Group,
    /// API names the compiler checked, from [`api!`], which the search finds.
    pub(crate) apis: &'static [&'static str],
    /// The samples this feature is a part of.
    pub(crate) seen_in: &'static [Page],
}

/// What a person comes for: the features of one group are adjacent in [`Page::ALL`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Group {
    Arrange,
    Control,
    Paint,
    Light,
    Respond,
    Extend,
}

impl Group {
    pub(crate) const COUNT: usize = Self::Extend as usize + 1;

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Arrange => "Arrange",
            Self::Control => "Control",
            Self::Paint => "Paint",
            Self::Light => "Light",
            Self::Respond => "Respond",
            Self::Extend => "Extend",
        }
    }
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
            Self::Wheel(mods) => mods.gesture("wheel").fmt(f),
            Self::Act(act) => f.write_str(act),
        }
    }
}

/// A file of the crate, from [`source!`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source {
    /// From the repository's root.
    pub(crate) path: &'static str,
    pub(crate) text: &'static str,
}

/// The [`Source`] at a path from the crate's root; a path no file has does not compile.
macro_rules! source {
    ($path:literal) => {
        $crate::entry::Source {
            path: concat!("examples/palantir-showcase2/", $path),
            text: include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $path)),
        }
    };
}
pub(crate) use source;

/// The checked spelling of an API a page shows: expands to the path as text after the compiler
/// resolves it, so a rename breaks the build.
///
/// - `api!(Recorder::request_repaint)`: a value path (function, method, associated const or unit variant).
/// - `api!(Recorder::animate as fn(&mut Recorder, ..) -> Animated<f32>)`: a generic function; the pointer type fixes
///   arguments a turbofish can't.
/// - `api!(DockState::<Tab>::apply)`: an item of a generic type, its arguments left out of the text.
/// - `api!(type TabbedView)`: a type, trait or module item, for a method whose generic receiver
///   neither form can name.
macro_rules! api {
    ($head:ident $(:: $tail:ident)* ::<$($args:ty),+>) => {{
        let _ = $head $(:: $tail)* ::<$($args),+>;
        concat!(stringify!($head) $(, "::", stringify!($tail))*)
    }};
    ($head:ident ::<$($args:ty),+>:: $tail:ident) => {{
        let _ = $head::<$($args),+>::$tail;
        concat!(stringify!($head), "::", stringify!($tail))
    }};
    ($head:ident $(:: $tail:ident)* as $signature:ty) => {{
        let _: $signature = $head $(:: $tail)*;
        concat!(stringify!($head) $(, "::", stringify!($tail))*)
    }};
    (type $head:ident $(:: $tail:ident)*) => {{
        #[expect(unused_imports, reason = "the import is the check")]
        use $head $(:: $tail)* as _;
        concat!(stringify!($head) $(, "::", stringify!($tail))*)
    }};
    ($head:ident $(:: $tail:ident)*) => {{
        let _ = $head $(:: $tail)*;
        concat!(stringify!($head) $(, "::", stringify!($tail))*)
    }};
}
pub(crate) use api;

#[cfg(test)]
mod tests {
    use palantir::{Key, Shortcut, ShortcutMods};

    use crate::entry::Gesture;

    /// A chord and a held wheel read as the platform writes them: `⌘K` and `⌘ wheel` on macOS,
    /// `Ctrl+K` and `Ctrl+wheel` elsewhere; a bare wheel and an act read alike on every one.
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
            ["Ctrl+K", "Shift+Tab", "Ctrl+wheel", "wheel", "drag bar"]
        };
        assert_eq!(labels, written);
    }
}
