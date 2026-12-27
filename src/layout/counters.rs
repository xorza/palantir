//! Build-gated observability for the layout pass, on [`TestOnly`].

use crate::common::counters::TestOnly;
use crate::primitives::identity::widget_id::WidgetId;

/// Which branch [`LayoutPass::replay_arranged`] took.
///
/// [`LayoutPass::replay_arranged`]: crate::layout::pass::LayoutPass
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReplayCounts {
    /// Slot unchanged: rects copied verbatim.
    pub(crate) copied: u32,
    /// Slot moved without resizing: rects copied and shifted.
    pub(crate) translated: u32,
    /// Containers whose paint-only runs [`LayoutPass::replay_container_text`] copied forward.
    ///
    /// [`LayoutPass::replay_container_text`]: crate::layout::pass::LayoutPass
    pub(crate) container_text: u32,
}

/// What the layout pass did this `run`. Reset by [`Self::begin_pass`] once per run,
/// not in `LayoutScratch::resize_for`, which runs per plane; `kept_runs` alone counts over runs.
#[derive(Debug, Default)]
pub(crate) struct LayoutCounters {
    intrinsic_computes: TestOnly<u32>,
    /// Subtree roots restored from the measure cache this run, so tests can assert
    /// *where* it hit.
    cache_hits: TestOnly<Vec<WidgetId>>,
    kept_runs: TestOnly<u32>,
    replays: TestOnly<ReplayCounts>,
}

impl LayoutCounters {
    #[inline]
    pub(crate) fn begin_pass(&mut self) {
        self.intrinsic_computes.reset();
        self.cache_hits.clear();
        self.replays.reset();
    }

    #[inline]
    pub(crate) fn intrinsic_computed(&mut self) {
        self.intrinsic_computes.edit(|computes| *computes += 1);
    }

    #[inline]
    pub(crate) fn kept_last_run(&mut self) {
        self.kept_runs.edit(|runs| *runs += 1);
    }

    #[inline]
    pub(crate) fn cache_hit(&mut self, widget: WidgetId) {
        self.cache_hits.push(widget);
    }

    #[inline]
    pub(crate) fn arrange_copied(&mut self) {
        self.replays.edit(|replays| replays.copied += 1);
    }

    #[inline]
    pub(crate) fn arrange_translated(&mut self) {
        self.replays.edit(|replays| replays.translated += 1);
    }

    #[inline]
    pub(crate) fn container_text_replayed(&mut self) {
        self.replays.edit(|replays| replays.container_text += 1);
    }
}

/// The probe's reads, for the crate's tests.
#[cfg(test)]
pub(crate) mod test_internals {
    use crate::layout::counters::LayoutCounters;
    use crate::layout::counters::ReplayCounts;
    use crate::primitives::identity::widget_id::WidgetId;

    impl LayoutCounters {
        pub(crate) const fn intrinsic_computes(&self) -> u32 {
            *self.intrinsic_computes.get()
        }

        pub(crate) fn reset_intrinsic_computes(&mut self) {
            self.intrinsic_computes.reset();
        }

        pub(crate) const fn kept_runs(&self) -> u32 {
            *self.kept_runs.get()
        }

        pub(crate) fn cache_hits(&self) -> &[WidgetId] {
            self.cache_hits.as_slice()
        }

        pub(crate) const fn arrange_replays(&self) -> ReplayCounts {
            *self.replays.get()
        }
    }
}
