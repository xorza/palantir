//! [`HostOptions`]: the settings every host builder takes, so they read and apply them alike.

use crate::clipboard::Clipboard;
use crate::gpu::frame::gpu_timings::FrameTiming;
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use crate::ui::loop_policy::LoopPolicy;

/// What a host seals at build beside its device and its own settings. Each builder writes its
/// defaults and documents them on its setters.
#[derive(Debug)]
pub(super) struct HostOptions {
    pub(super) fonts: FontScope,
    /// Wins over `fonts`, which then loads nothing.
    pub(super) shaper: Option<TextShaper>,
    pub(super) timing: FrameTiming,
    pub(super) pixel_snap: bool,
    pub(super) loop_policy: LoopPolicy,
    #[cfg(feature = "system-clipboard")]
    pub(super) system_clipboard: bool,
}

impl HostOptions {
    /// Shaping against `fonts`, untimed, snapped to pixels, on the in-process clipboard; a loop of
    /// the app's panics.
    pub(super) const fn new(fonts: FontScope) -> Self {
        Self {
            fonts,
            shaper: None,
            timing: FrameTiming::Off,
            pixel_snap: true,
            loop_policy: LoopPolicy::Panic,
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
            return Clipboard::system_or_memory();
        }
        Clipboard::memory()
    }
}

#[cfg(test)]
mod tests {
    use crate::host::host_options::HostOptions;
    use crate::text::font_scope::FontScope;
    use crate::text::shaper::TextShaper;

    /// A set shaper wins over the scope and skips the load.
    #[test]
    fn a_set_shaper_skips_the_load() {
        let mut options = HostOptions::new(FontScope::Bundled);
        let mut loads = 0;
        options.shaper_or_else(|| {
            loads += 1;
            TextShaper::test_mono()
        });
        assert_eq!(loads, 1, "no shaper set, so the scope loads");

        options.shaper = Some(TextShaper::test_mono());
        options.shaper_or_else(|| {
            loads += 1;
            TextShaper::test_mono()
        });
        assert_eq!(loads, 1, "the set shaper is used");
    }
}
