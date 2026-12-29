//! The `Ui`'s live-`GpuView` bookkeeping.

use crate::animation::pass_stamp::PassStamp;
use crate::gpu_paint::GpuPaint;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};
use std::cell::RefCell;
use std::collections::hash_map::Entry;
use std::rc::Rc;

#[derive(Debug)]
pub struct GpuViewEntry {
    pub(crate) texture_id: TextureId,
    pub paint: Rc<RefCell<dyn GpuPaint>>,
    /// Bumped only on a repaint request, so a static view's hash is stable and the encoder culls
    /// it.
    epoch: u64,
    /// The last pass that recorded the view: another widget can take its id, so the id still
    /// recorded does not say that the view is.
    recorded_at: PassStamp,
}

impl GpuViewEntry {
    const fn target(&self) -> RecordedTarget {
        RecordedTarget {
            id: self.texture_id,
            epoch: self.epoch,
        }
    }
}

/// Whether what a [GPU view](crate::widget::Recorder::gpu_view) shows moved since its last record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewContent {
    /// The view paints in this frame.
    Changed,
    /// The view keeps its texture, unless its size or scale moved, and damages nothing.
    Unchanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedTarget {
    pub id: TextureId,
    pub(crate) epoch: u64,
}

/// Every `GpuView` the `Ui` has seen and not yet swept. The callback stays here; the shape and the
/// frame's target draw carry only the target id, owner and epoch, and the backend looks the
/// callback up by owner as it paints, as Flutter's `Texture` layer holds a `textureId` and the
/// engine's `TextureRegistry` holds the producer. Refused: the callback carried as data, as egui's
/// `PaintCallback` and iced's `shader::Primitive` do, which made `renderer` and `gpu` a cycle.
/// Cost: one hash lookup per repainted `GpuView` per frame.
#[derive(Debug, Default)]
pub struct GpuViews {
    entries: WidgetIdMap<GpuViewEntry>,
}

impl GpuViews {
    /// Upserts the row of the view in `node`, recorded in the pass `at`, and returns its target and
    /// `epoch`: bumped to the frame on [`ViewContent::Changed`], else held so the encoder culls the
    /// view. First sight always paints. A different callback is a different view and takes a fresh
    /// `TextureId`, as the backend target and its `GpuPaint::init` are keyed on the id.
    ///
    /// # Panics
    ///
    /// On a second view of one node in one pass, as the row holds one.
    #[track_caller]
    pub fn record(
        &mut self,
        node: WidgetId,
        paint: Rc<RefCell<dyn GpuPaint>>,
        content: ViewContent,
        at: PassStamp,
    ) -> RecordedTarget {
        let frame = at.render_frame_idx();
        match self.entries.entry(node) {
            Entry::Occupied(e) => {
                let entry = e.into_mut();
                assert!(entry.recorded_at != at, "a node holds one GPU view");
                let replaced = !Rc::ptr_eq(&entry.paint, &paint);
                entry.paint = paint;
                entry.recorded_at = at;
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
                    recorded_at: at,
                })
                .target(),
        }
    }

    /// The row of `id`, a view recorded since the last sweep.
    pub fn view(&self, id: WidgetId) -> &GpuViewEntry {
        self.entries
            .get(&id)
            .expect("a painted GpuView was recorded this frame")
    }

    /// Drop each view the frame's `last` pass did not record.
    pub fn sweep(&mut self, last: PassStamp) {
        self.entries.retain(|_, view| view.recorded_at == last);
    }

    /// Fills `out` with every view *recorded*, unlike `frame_targets`, which culls unchanged
    /// views. Sorted so the backend can search it.
    pub fn collect_live_targets(&self, out: &mut Vec<TextureId>) {
        out.clear();
        out.reserve(self.entries.len());
        out.extend(self.entries.values().map(|view| view.texture_id));
        out.sort_unstable();
    }
}

#[cfg(test)]
mod tests {
    use crate::animation::pass_stamp::PassStamp;
    use crate::gpu_paint::GpuPaint;
    use crate::gpu_paint::gpu_views::{GpuViews, RecordedTarget, ViewContent};
    use crate::gpu_paint::suite_internals::NoopPaint;
    use crate::primitives::identity::widget_id::WidgetId;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn noop() -> Rc<RefCell<dyn GpuPaint>> {
        Rc::new(RefCell::new(NoopPaint))
    }

    #[test]
    fn a_replaced_callback_takes_a_fresh_target() {
        let node = WidgetId::from_hash("view");
        let [one, two, three] = [1, 2, 3].map(|frame| PassStamp::new(frame, 1));
        let mut views = GpuViews::default();
        let first = noop();

        let first_target = views.record(node, Rc::clone(&first), ViewContent::Changed, one);
        assert_eq!(
            views.view(node).texture_id,
            first_target.id,
            "the shape names the row's target"
        );

        let held = views.record(node, first, ViewContent::Unchanged, two);
        assert_eq!(
            held,
            RecordedTarget {
                id: first_target.id,
                epoch: 1
            },
            "one callback, one target, and no repaint it did not ask for"
        );

        let replaced = views.record(node, noop(), ViewContent::Unchanged, three);
        assert_ne!(
            replaced.id, first_target.id,
            "a new callback must not inherit a target init already ran against",
        );
        assert_eq!(replaced.epoch, 3, "and it paints on the frame it arrived");
    }

    /// A sweep keeps the views its last pass recorded: one that the frame's first pass alone
    /// recorded goes, and so does one that only an earlier frame did.
    #[test]
    fn a_sweep_keeps_the_views_its_last_pass_recorded() {
        let (gone, kept) = (WidgetId::from_hash("gone"), WidgetId::from_hash("kept"));
        let first = PassStamp::new(1, 1);
        let [relayout, last] = [1, 2].map(|pass| PassStamp::new(2, pass));
        for in_first_pass in [true, false] {
            let mut views = GpuViews::default();
            let paint = noop();
            let mut live = Vec::new();
            let record = |views: &mut GpuViews, id, at| {
                views.record(id, Rc::clone(&paint), ViewContent::Changed, at);
            };
            for id in [gone, kept] {
                record(&mut views, id, first);
            }
            views.sweep(first);
            views.collect_live_targets(&mut live);
            assert_eq!(live.len(), 2);

            if in_first_pass {
                record(&mut views, gone, relayout);
            }
            record(&mut views, kept, last);
            let target = views.view(kept).texture_id;
            views.sweep(last);
            views.collect_live_targets(&mut live);
            assert_eq!(live, [target], "in the first pass: {in_first_pass}");
        }
    }
}
