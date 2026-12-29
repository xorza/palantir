//! [`FontScan`] — a font database being built on the host's worker.

use crate::common::worker::Worker;
use crate::text::cosmic::CosmicMeasure;
use crate::text::font_scope::FontScope;
use crate::text::shaper::TextShaper;
use cosmic_text::FontSystem;
use std::sync::mpsc::{self, Receiver};

/// A `FontScope::build` running off the main thread, joined for the [`TextShaper`] it produces.
///
/// [`FontScope::System`] walks every OS font directory (14.8 ms for 774 faces warm, ~860 ms cold
/// per fontdb), overlapping GPU init; the window waits only on a cold cache. Refused: a window in
/// the bundled font until the scan ends, whose text moves when it does.
#[derive(Debug)]
pub struct FontScan {
    built: Receiver<FontSystem>,
}

impl FontScan {
    /// The scan of `scope`, queued on `worker`.
    pub fn start(worker: &Worker, scope: FontScope) -> Self {
        let (done, built) = mpsc::sync_channel(1);
        worker.start(move || {
            // Refused only where the host failed to start and dropped the scan.
            done.send(scope.build()).ok();
        });
        Self { built }
    }

    /// Blocks until the scan finishes.
    ///
    /// # Panics
    ///
    /// If the scan did, not swallowed into a bundled fallback, which would render non-Latin as
    /// tofu.
    pub fn join(self) -> TextShaper {
        let font_system = self.built.recv().expect("the font scan panicked");
        TextShaper::over(CosmicMeasure::over(font_system))
    }
}

#[cfg(test)]
mod tests {
    use crate::common::worker::Worker;
    use crate::text::font_family::FontFamily;
    use crate::text::font_scan::FontScan;
    use crate::text::font_scope::FontScope;
    use crate::text::shaper::ShaperParts;

    /// The scan hands back a usable shaper with bundled families resolvable (the contract
    /// `WinitRuntime::new` depends on). `Bundled`, so the case reads no disk and holds on every
    /// machine; `System` only adds fontdb's directory walk.
    #[test]
    fn a_scanned_shaper_arrives_usable() {
        let shaper = FontScan::start(&Worker::new("test-worker"), FontScope::Bundled).join();
        assert!(shaper.has_font(FontFamily::SANS));
        assert!(shaper.has_font(FontFamily::MONO));
        assert_eq!(ShaperParts::of(&shaper).font_epoch(), 0);
        assert_eq!(
            shaper.font_families(),
            [FontFamily::SANS, FontFamily::MONO],
            "the bundled pair, and nothing else"
        );
    }
}
