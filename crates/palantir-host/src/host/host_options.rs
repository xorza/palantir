//! [`HostOptions`]: the settings every host builder takes, so they read and apply them alike.

#[cfg(feature = "system-clipboard")]
use crate::host::arboard_clipboard::ArboardClipboard;
#[cfg(feature = "system-clipboard")]
use palantir_core::parts::SystemClipboard;
use palantir_core::parts::{Clipboard, HostFacts};
use palantir_core::{FontScope, TextShaper};
use palantir_render::parts::FrameTiming;

/// What a host seals at build beside its device and its own settings. Each builder writes its
/// defaults and documents them on its setters.
#[derive(Debug)]
pub(super) struct HostOptions {
    pub(super) fonts: FontScope,
    /// Wins over `fonts`, which then loads nothing.
    pub(super) shaper: Option<TextShaper>,
    pub(super) timing: FrameTiming,
    /// What the host's windows open with, what its system reported by then included.
    pub(super) facts: HostFacts,
    #[cfg(feature = "system-clipboard")]
    pub(super) system_clipboard: bool,
}

impl HostOptions {
    /// Shaping against `fonts`, untimed, on the in-process clipboard.
    pub(super) const fn new(fonts: FontScope) -> Self {
        Self {
            fonts,
            shaper: None,
            timing: FrameTiming::Off,
            facts: HostFacts::UNREPORTED,
            #[cfg(feature = "system-clipboard")]
            system_clipboard: false,
        }
    }

    /// The shaper set, else the one `load` returns. A closure, so a set shaper skips the font
    /// load and the windowed host can join a scan it started earlier.
    pub(super) fn shaper_or_else(&self, load: impl FnOnce() -> TextShaper) -> TextShaper {
        self.shaper.clone().unwrap_or_else(load)
    }

    #[cfg_attr(
        not(feature = "system-clipboard"),
        expect(
            clippy::missing_const_for_fn,
            reason = "opening the system's is not const"
        )
    )]
    pub(super) fn clipboard(&self) -> Clipboard {
        #[cfg(feature = "system-clipboard")]
        if self.system_clipboard {
            let system = ArboardClipboard::open()
                .map(|system| -> Box<dyn SystemClipboard> { Box::new(system) });
            return Clipboard::new(system);
        }
        Clipboard::memory()
    }
}

#[cfg(test)]
mod tests {
    use crate::host::host_options::HostOptions;
    use palantir_core::{FontScope, TextShaper};

    /// A set shaper wins over the scope and skips the load.
    #[test]
    fn a_set_shaper_skips_the_load() {
        let mut options = HostOptions::new(FontScope::Bundled);
        let mut loads = 0;
        options.shaper_or_else(|| {
            loads += 1;
            TextShaper::mono()
        });
        assert_eq!(loads, 1, "no shaper set, so the scope loads");

        options.shaper = Some(TextShaper::mono());
        options.shaper_or_else(|| {
            loads += 1;
            TextShaper::mono()
        });
        assert_eq!(loads, 1, "the set shaper is used");
    }
}
