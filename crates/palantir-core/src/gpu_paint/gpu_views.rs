//! The `Ui`'s live-`GpuView` bookkeeping.

use crate::animation::pass_stamp::PassStamp;
use crate::gpu_paint::GpuPaint;
use crate::gpu_paint::gpu_painter::GpuPainter;
use crate::gpu_paint::painted_view::{PaintedView, ViewPaint};
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};
use std::cell::RefCell;
use std::collections::hash_map::Entry;

#[derive(Debug)]
pub struct GpuViewEntry {
    pub(crate) texture_id: TextureId,
    /// Behind a cell, as the backend reads the store while it paints.
    pub view: RefCell<Box<dyn ViewPaint>>,
    /// The frame that last recorded a change of what the view shows, so a still view's hash is
    /// stable and the encoder culls it.
    epoch: u64,
    /// The last pass that recorded the view: another widget can take its id, so the id still
    /// recorded does not say that the view is.
    recorded_at: PassStamp,
}

impl GpuViewEntry {
    fn new<P: GpuPaint>(painter: &GpuPainter<P>, params: P::Params, at: PassStamp) -> Self {
        Self {
            texture_id: TextureId::reserve(),
            view: RefCell::new(Box::new(PaintedView::new(painter, params))),
            epoch: at.render_frame_idx(),
            recorded_at: at,
        }
    }

    const fn target(&self) -> RecordedTarget {
        RecordedTarget {
            id: self.texture_id,
            epoch: self.epoch,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordedTarget {
    pub id: TextureId,
    pub epoch: u64,
}

/// Every `GpuView` the `Ui` has seen and not yet swept. The view stays here; the shape and the
/// frame's target draw carry only the target id, owner and epoch, and the backend looks the view up
/// by owner as it paints, as Flutter's `Texture` layer holds a `textureId` and the engine's
/// `TextureRegistry` holds the producer. Refused: the view carried as data, as egui's
/// `PaintCallback` and iced's `shader::Primitive` do, which made `renderer` and `gpu` a cycle.
/// Cost: one hash lookup per repainted `GpuView` per frame.
#[derive(Debug, Default)]
pub struct GpuViews {
    entries: WidgetIdMap<GpuViewEntry>,
}

impl GpuViews {
    /// Upserts the row of the view in `node`, recorded in the pass `at`, and returns its target.
    /// Its epoch moves to the frame where `params` or the painter changed since the last record,
    /// and holds else, so the encoder culls the view. Another painter is another view, with a
    /// texture of its own.
    ///
    /// # Panics
    ///
    /// On a second view of one node in one pass, as the row holds one.
    #[track_caller]
    pub fn record<P: GpuPaint>(
        &mut self,
        node: WidgetId,
        painter: &GpuPainter<P>,
        params: P::Params,
        at: PassStamp,
    ) -> RecordedTarget {
        match self.entries.entry(node) {
            Entry::Occupied(e) => {
                let entry = e.into_mut();
                assert!(entry.recorded_at != at, "a node holds one GPU view");
                match PaintedView::of(&mut **entry.view.get_mut(), painter) {
                    Some(view) => {
                        if view.update(params) {
                            entry.epoch = at.render_frame_idx();
                        }
                        entry.recorded_at = at;
                    }
                    None => *entry = GpuViewEntry::new(painter, params, at),
                }
                entry.target()
            }
            Entry::Vacant(e) => e.insert(GpuViewEntry::new(painter, params, at)).target(),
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
    use crate::common::content_epoch::ContentEpoch;
    use crate::gpu_paint::gpu_painter::GpuPainter;
    use crate::gpu_paint::gpu_views::GpuViews;
    use crate::gpu_paint::internals::NoopPaint;
    use crate::primitives::identity::widget_id::WidgetId;

    fn noop() -> GpuPainter<NoopPaint> {
        GpuPainter::new(NoopPaint, ContentEpoch::default())
    }

    /// Two views of one painter, each row a frame: what it edits and the params of both views, and
    /// the epochs they are left at. Params move their own view, an edit both, and a second pass of
    /// a frame that changes nothing more holds them.
    #[test]
    fn a_view_moves_with_its_params_and_with_an_edit() {
        let nodes = ["one", "two"].map(WidgetId::from_hash);
        let mut painter = noop();
        let mut views = GpuViews::default();
        let mut ids = None;
        for (frame, pass, edits, params, epochs) in [
            (1, 1, false, [0, 0], [1, 1]),
            (2, 1, false, [0, 0], [1, 1]),
            (3, 1, false, [7, 0], [3, 1]),
            (3, 2, false, [7, 0], [3, 1]),
            (4, 1, true, [7, 0], [4, 4]),
            (4, 2, false, [7, 9], [4, 4]),
            (5, 1, false, [7, 9], [4, 4]),
        ] {
            if edits {
                drop(painter.edit());
            }
            let at = PassStamp::new(frame, pass);
            let [one, two] = [0, 1].map(|i| views.record(nodes[i], &painter, params[i], at));
            assert_eq!([one.epoch, two.epoch], epochs, "frame {frame}, pass {pass}");
            assert_eq!(
                *ids.get_or_insert([one.id, two.id]),
                [one.id, two.id],
                "one painter, one target a view"
            );
        }
    }

    #[test]
    fn another_painter_takes_a_target_of_its_own() {
        let node = WidgetId::from_hash("view");
        let [one, two] = [1, 2].map(|frame| PassStamp::new(frame, 1));
        let mut views = GpuViews::default();
        let first = views.record(node, &noop(), 0, one);
        let second = views.record(node, &noop(), 0, two);
        assert_ne!(first.id, second.id);
        assert_eq!(views.view(node).texture_id, second.id);
        assert_eq!(second.epoch, 2, "it paints in the frame it arrived");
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
            let painter = noop();
            let mut live = Vec::new();
            let record = |views: &mut GpuViews, id, at| {
                views.record(id, &painter, 0, at);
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
