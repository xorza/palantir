//! The input-convention selector.

/// Whose input conventions apply: which key is the command modifier, how a shortcut is labeled.
/// Public so an app labels a command as the host does, such as "⌘S" against "Ctrl+S"; widgets read
/// input through [`Modifiers`](crate::Modifiers) and [`Shortcut`](crate::Shortcut), which
/// apply it already.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    /// macOS, where Cmd is the command modifier [`ShortcutMods::CTRL`](crate::ShortcutMods) names.
    Mac,
    /// Windows.
    Windows,
    /// Linux and the other X11 / Wayland targets.
    Linux,
}

/// Each input convention that differs between platforms, named for what it does, so a caller
/// reads why it branches.
impl Platform {
    /// Whether Super (Cmd) is the command modifier, which a host reports as `Modifiers::CTRL`,
    /// leaving Control a key of its own: macOS.
    #[doc(hidden)]
    pub const fn commands_with_super(self) -> bool {
        matches!(self, Self::Mac)
    }

    /// Whether Option composes text, so only Cmd and Control command: macOS. Elsewhere Ctrl+Alt
    /// is AltGr, which composes, and Ctrl or Alt alone commands.
    #[doc(hidden)]
    pub const fn option_composes(self) -> bool {
        matches!(self, Self::Mac)
    }

    /// Whether a shortcut reads as symbols in macOS order, `⌥⇧⌘` and the key, rather than
    /// names joined by `+`.
    pub(crate) const fn labels_with_symbols(self) -> bool {
        matches!(self, Self::Mac)
    }

    /// What a shortcut label calls the Super key where it names it.
    pub(crate) const fn super_label(self) -> &'static str {
        match self {
            Self::Windows => "Win",
            Self::Mac | Self::Linux => "Super",
        }
    }
}

/// The conventions of the platform this build targets; const-evaluable. Anything but macOS and
/// Windows reads as [`Platform::Linux`].
pub const PLATFORM: Platform = {
    #[cfg(target_os = "macos")]
    {
        Platform::Mac
    }
    #[cfg(target_os = "windows")]
    {
        Platform::Windows
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Platform::Linux
    }
};
