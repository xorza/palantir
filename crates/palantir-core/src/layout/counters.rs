//! Build-gated observability for the layout pass, on [`Probe`].

use crate::common::counters::Probe;
use crate::primitives::identity::widget_id::WidgetId;

/// Which branch `LayoutPass::replay_arranged` took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReplayCounts {
    /// Slot unchanged: rects copied verbatim.
    pub copied: u32,
    /// Slot moved without resizing: rects copied and shifted.
    pub translated: u32,
    /// Containers whose restored paint-only runs held at the width they were arranged to.
    pub container_text: u32,
}

/// What the layout pass did this `run`. Reset by [`Self::begin_pass`] once per run,
/// not in `LayoutScratch::resize_for`, which runs per plane; `kept_runs` and `restores` count over
/// runs.
#[derive(Debug, Default)]
pub struct LayoutCounters {
    intrinsic_computes: Probe<u32>,
    /// Subtree roots restored from the measure cache this run, so tests can assert
    /// *where* it hit.
    cache_hits: Probe<Vec<WidgetId>>,
    kept_runs: Probe<u32>,
    /// How many of [`Self::cache_hits`] there were, which a bench reads to tell its arms apart.
    pub restores: Probe<u32>,
    /// The widgets whose stored layout ran this run, one entry a call.
    measure_calls: Probe<Vec<WidgetId>>,
    place_calls: Probe<Vec<WidgetId>>,
    replays: Probe<ReplayCounts>,
}

impl LayoutCounters {
    #[inline]
    pub(crate) fn begin_pass(&mut self) {
        self.intrinsic_computes.reset();
        self.cache_hits.clear();
        self.measure_calls.clear();
        self.place_calls.clear();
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

    /// The stored layout of `widget` measured its children for the pass, not for a content size.
    #[inline]
    pub(crate) fn measure_called(&mut self, widget: WidgetId) {
        self.measure_calls.push(widget);
    }

    /// The stored layout of `widget` placed its children.
    #[inline]
    pub(crate) fn place_called(&mut self, widget: WidgetId) {
        self.place_calls.push(widget);
    }

    #[inline]
    pub(crate) fn cache_hit(&mut self, widget: WidgetId) {
        self.cache_hits.push(widget);
        self.restores.edit(|restores| *restores += 1);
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
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::layout::counters::LayoutCounters;
    use crate::layout::counters::ReplayCounts;
    use crate::primitives::identity::widget_id::WidgetId;

    impl LayoutCounters {
        pub const fn intrinsic_computes(&self) -> u32 {
            *self.intrinsic_computes.get()
        }

        pub const fn kept_runs(&self) -> u32 {
            *self.kept_runs.get()
        }

        /// How often the layout of `widget` measured in the last run.
        pub fn measure_calls(&self, widget: WidgetId) -> usize {
            let calls = self.measure_calls.as_slice();
            calls.iter().filter(|&&call| call == widget).count()
        }

        /// How often the layout of `widget` placed in the last run.
        pub fn place_calls(&self, widget: WidgetId) -> usize {
            let calls = self.place_calls.as_slice();
            calls.iter().filter(|&&call| call == widget).count()
        }

        pub fn cache_hits(&self) -> &[WidgetId] {
            self.cache_hits.as_slice()
        }

        pub const fn arrange_replays(&self) -> ReplayCounts {
            *self.replays.get()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::layout::counters::LayoutCounters;

    impl LayoutCounters {
        pub(crate) fn reset_intrinsic_computes(&mut self) {
            self.intrinsic_computes.reset();
        }
    }
}
