//! [`RecorderParts`]: what a record in progress holds, for palantir's own crates.

use crate::common::tracy;
use crate::scene::forest::Forest;
use crate::text::shaper::ShaperParts;
use crate::ui::frame_asks::FrameAsks;
use crate::ui::layout_reads::LayoutReads;
use crate::ui::overlay_stack::OverlayStack;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recorder;
use crate::ui::routing::routes::Routes;
use crate::ui::shown_frame::ShownFrame;
use crate::ui::window::Window;
use crate::window::record_levels::RecordLevels;

/// What a [`Recorder`] holds: the insides that only palantir's crates reach.
#[derive(Debug)]
pub struct RecorderParts {
    pub window: Window,
    pub forest: Forest,
    pub overlays: OverlayStack,
    pub(crate) layout_reads: LayoutReads,
    /// Of the running record. Between two, of the one before the one on the screen, whose buffers the
    /// next record refills.
    pub routes: Routes,
    /// Of the running record; empty between two.
    pub asks: FrameAsks,
}

impl RecorderParts {
    pub(super) fn open(window: Window) -> Recorder {
        let parts = Self {
            forest: Forest::new(ShaperParts::of(window.parts.resources.text()).family_keys()),
            window,
            overlays: OverlayStack::default(),
            layout_reads: LayoutReads::default(),
            routes: Routes::default(),
            asks: FrameAsks::default(),
        };
        Recorder { parts }
    }

    #[inline]
    pub const fn of(recorder: &Recorder) -> &Self {
        &recorder.parts
    }

    #[inline]
    pub const fn of_mut(recorder: &mut Recorder) -> &mut Self {
        &mut recorder.parts
    }

    /// The frame `recorder` last recorded, for a host to read between two.
    pub const fn shown(recorder: &Recorder) -> ShownFrame<'_> {
        ShownFrame(recorder)
    }

    /// The recorder whose frame `shown` is.
    pub const fn of_shown(shown: ShownFrame<'_>) -> &Recorder {
        shown.0
    }

    /// Open the pass: clear what the record is about to refill.
    ///
    /// Each reset is per *pass* because the record re-asserts it; a paint-only frame runs none and
    /// must keep the previous values. State the record does not re-assert is swept once a frame.
    pub(super) fn open_pass(&mut self, pass: RecordPass) {
        tracy::zone!("RecorderParts::open_pass");
        self.window.parts.clock.begin_pass(pass);
        // A second pass keeps what the first asked, but for the relayout it is.
        if pass == RecordPass::Second {
            self.asks.relayout = false;
        }
        debug_assert!(
            pass == RecordPass::Second || self.asks == FrameAsks::default(),
            "asked outside a record, which no frame reads: {:?}",
            self.asks,
        );
        self.routes.clear();
        self.forest.pre_record();
        self.overlays.begin_pass();
        self.layout_reads.clear();
        self.window.parts.levels = RecordLevels::default();
        let input = &mut self.window.parts.input;
        input.clear_level_reads();
        if pass != RecordPass::First {
            input.route_keys();
        }
        input.pre_record();
    }

    /// The layout of this pass stands: say the positions kept at the scale `kept_at` in its own, and
    /// ask a relayout where a read of the last one was stale.
    pub fn note_arranged(&mut self, kept_at: f32) {
        let scale = self.window.display().scale_factor();
        if scale != kept_at {
            self.window.parts.input.restate_scale(kept_at, scale);
        }
        if self.layout_reads.is_stale(&self.window) {
            self.asks.relayout = true;
        }
    }
}
