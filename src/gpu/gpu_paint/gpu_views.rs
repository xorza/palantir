//! The `Ui`'s live-`GpuView` bookkeeping.

use crate::gpu::gpu_paint::gpu_paint_ref::GpuPaintRef;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap, WidgetIdSet};
use std::collections::hash_map::Entry;

#[derive(Debug)]
pub(crate) struct GpuViewEntry {
    pub(crate) texture_id: TextureId,
    pub(crate) paint: GpuPaintRef,
    /// Bumped only on a repaint request, so a static view's hash is stable and the encoder culls
    /// it.
    epoch: u64,
    /// The last frame that recorded the view: another widget can take its id, so the id still
    /// recorded does not say that the view is.
    recorded_at: u64,
}

impl GpuViewEntry {
    const fn target(&self) -> RecordedTarget {
        RecordedTarget {
            id: self.texture_id,
            epoch: self.epoch,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewContent {
    Changed,
    Unchanged,
}

#[derive(Debug)]
pub(crate) struct RecordedView {
    pub(crate) id: WidgetId,
    pub(crate) paint: GpuPaintRef,
    pub(crate) content: ViewContent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RecordedTarget {
    pub(crate) id: TextureId,
    pub(crate) epoch: u64,
}

/// Every `GpuView` the `Ui` has seen and not yet swept. The callback stays here; the shape and the
/// frame's target draw carry only the target id, owner and epoch, and the backend looks the
/// callback up by owner as it paints, as Flutter's `Texture` layer holds a `textureId` and the
/// engine's `TextureRegistry` holds the producer. Refused: the callback carried as data, as egui's
/// `PaintCallback` and iced's `shader::Primitive` do, which made `renderer` and `gpu` a cycle.
/// Cost: one hash lookup per repainted `GpuView` per frame.
#[derive(Debug, Default)]
pub(crate) struct GpuViews {
    entries: WidgetIdMap<GpuViewEntry>,
}

impl GpuViews {
    /// Upserts the view's row and returns its target and `epoch`: bumped to `frame` on
    /// [`ViewContent::Changed`], else held so the encoder culls the view. First sight always
    /// paints. A different callback is a different view and takes a fresh `TextureId`, as the
    /// backend target and its `GpuPaint::init` are keyed on the id.
    pub(crate) fn record(&mut self, view: RecordedView, frame: u64) -> RecordedTarget {
        let RecordedView { id, paint, content } = view;
        match self.entries.entry(id) {
            Entry::Occupied(e) => {
                let entry = e.into_mut();
                let replaced = entry.paint != paint;
                entry.paint = paint;
                entry.recorded_at = frame;
                if replaced {
                    entry.texture_id = TextureId::reserve();
                }
                if replaced || content == ViewContent::Changed {
                    entry.epoch = frame;
                }
                entry.target()
            }
            Entry::Vacant(e) => e
                .insert(GpuViewEntry {
                    texture_id: TextureId::reserve(),
                    paint,
                    epoch: frame,
                    recorded_at: frame,
                })
                .target(),
        }
    }

    /// The row of `id`, a view recorded since the last sweep.
    pub(crate) fn view(&self, id: WidgetId) -> &GpuViewEntry {
        self.entries
            .get(&id)
            .expect("a painted GpuView was recorded this frame")
    }

    /// Drop each view frame `frame` did not record, and each whose widget is in `removed`, as one
    /// its first pass recorded and its last did not.
    pub(crate) fn sweep(&mut self, removed: &WidgetIdSet, frame: u64) {
        self.entries
            .retain(|id, view| view.recorded_at == frame && !removed.contains(id));
    }

    /// Fills `out` with every view *recorded*, unlike `frame_targets`, which culls unchanged
    /// views. Sorted so the backend can search it.
    pub(crate) fn collect_live_targets(&self, out: &mut Vec<TextureId>) {
        out.clear();
        out.reserve(self.entries.len());
        out.extend(self.entries.values().map(|view| view.texture_id));
        out.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::gpu_paint::gpu_paint_ref::GpuPaintRef;
    use crate::gpu::gpu_paint::gpu_views::{GpuViews, RecordedTarget, RecordedView, ViewContent};
    use crate::primitives::identity::widget_id::{WidgetId, WidgetIdSet};

    fn view(id: WidgetId, paint: GpuPaintRef, content: ViewContent) -> RecordedView {
        RecordedView { id, paint, content }
    }

    #[test]
    fn a_replaced_callback_takes_a_fresh_target() {
        let id = WidgetId::from_hash("view");
        let mut views = GpuViews::default();
        let first = GpuPaintRef::noop();

        let first_target = views.record(view(id, first.clone(), ViewContent::Changed), 1);
        assert_eq!(
            views.view(id).texture_id,
            first_target.id,
            "the shape names the row's target"
        );

        let held = views.record(view(id, first, ViewContent::Unchanged), 2);
        assert_eq!(
            held,
            RecordedTarget {
                id: first_target.id,
                epoch: 1
            },
            "one callback, one target, and no repaint it did not ask for"
        );

        let replaced = views.record(view(id, GpuPaintRef::noop(), ViewContent::Unchanged), 3);
        assert_ne!(
            replaced.id, first_target.id,
            "a new callback must not inherit a target init already ran against",
        );
        assert_eq!(replaced.epoch, 3, "and it paints on the frame it arrived");
    }

    /// A sweep keeps the views its frame recorded: one whose widget the frame removed goes, though
    /// a pass of it recorded the view, and so does one whose id another widget took, which removes
    /// no id.
    #[test]
    fn a_sweep_keeps_the_views_its_frame_recorded() {
        let (gone, kept) = (WidgetId::from_hash("gone"), WidgetId::from_hash("kept"));
        let removal: WidgetIdSet = [gone].into_iter().collect();
        for (removed, recorded_again) in [(removal, true), (WidgetIdSet::default(), false)] {
            let mut views = GpuViews::default();
            let paint = GpuPaintRef::noop();
            let mut live = Vec::new();
            for id in [gone, kept] {
                views.record(view(id, paint.clone(), ViewContent::Changed), 1);
            }
            views.sweep(&WidgetIdSet::default(), 1);
            views.collect_live_targets(&mut live);
            assert_eq!(live.len(), 2);

            if recorded_again {
                views.record(view(gone, paint.clone(), ViewContent::Unchanged), 2);
            }
            views.record(view(kept, paint, ViewContent::Unchanged), 2);
            let target = views.view(kept).texture_id;
            views.sweep(&removed, 2);
            views.collect_live_targets(&mut live);
            assert_eq!(live, [target], "removed: {recorded_again}");
        }
    }
}
