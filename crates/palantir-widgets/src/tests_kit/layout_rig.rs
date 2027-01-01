//! [`LayoutRig`]: layout alone. Its nodes are bare [`Widget`]s, so no widget's default moves an
//! expectation, in the mono face, whose metrics a test works out by hand.

use crate::tests_kit::probe::Probe;
use glam::UVec2;
use palantir_core::widget::{Leaf, Recorder, Widget, WidgetLayout};
use palantir_core::{
    Configure, GlyphFont, Layers, Recording, Rect, RgbaF32, Shape, Size, Sizing, TextShaper,
    TextWrap, WidgetId,
};
use palantir_host::Harness;
use palantir_render::DrawnPaint;

/// The window every surface lies in. A larger one lays out the same, but a text past the window is
/// not drawn.
const WINDOW: UVec2 = UVec2::new(1280, 1280);

/// A window kept across runs, so a second run meets what the first measured.
#[derive(Debug)]
pub(crate) struct LayoutRig {
    harness: Harness,
}

impl LayoutRig {
    pub(crate) fn new() -> Self {
        let harness = Harness::builder(WINDOW).shaper(TextShaper::mono());
        Self {
            harness: harness.build(),
        }
    }

    /// Record `body` and lay it out as in a window of `surface` logical px: under a root that fills
    /// a box of that size, as a window of its own has whole pixels.
    pub(crate) fn run(&mut self, surface: Size, body: impl Fn(&mut Recorder)) {
        let mut records = 0;
        self.harness.frame(|ui| {
            records += 1;
            let surface = Widget::new().size(surface);
            ui.recorder()
                .node("rig-surface", surface, Layers::new(), |rec| {
                    let root = Widget::new().size(Sizing::FILL);
                    rec.node("rig-root", root, Layers::new(), &body);
                });
        });
        assert!(records > 0, "a run records");
    }

    /// Where the node recorded under `id` was arranged.
    pub(crate) fn rect(&self, id: &str) -> Rect {
        self.rect_of(WidgetId::from_hash(id))
    }

    /// The size the one text the node recorded under `id` draws was shaped to.
    pub(crate) fn text_size(&self, id: &str) -> Size {
        let drawn = self.harness.drawn(WidgetId::from_hash(id));
        let [text] = drawn.as_slice() else {
            panic!("{id:?} draws one text, not {drawn:?}");
        };
        assert!(matches!(text.paint, DrawnPaint::Text { .. }), "{text:?}");
        text.rect.size
    }

    /// The size the node [probed](RecordNodes::probed) under `id` measured to.
    pub(crate) fn measured(&self, id: &str) -> Size {
        self.rect_of(Mark::Measured.id(id)).size
    }

    /// The least width the node [probed](RecordNodes::probed) under `id` takes.
    pub(crate) fn min_content(&self, id: &str) -> f32 {
        self.rect_of(Mark::Content.id(id)).size.w
    }

    /// The width the node [probed](RecordNodes::probed) under `id` would like.
    pub(crate) fn max_content(&self, id: &str) -> f32 {
        self.rect_of(Mark::Content.id(id)).size.h
    }

    fn rect_of(&self, id: WidgetId) -> Rect {
        let rect = self.harness.layout_rect(id);
        rect.unwrap_or_else(|| panic!("{id:?} was not arranged"))
    }
}

/// What a mark of a [`Probe`] stands for.
#[derive(Clone, Copy, Debug)]
enum Mark {
    Measured,
    Content,
}

impl Mark {
    fn id(self, node: &str) -> WidgetId {
        WidgetId::from_hash(node).with(match self {
            Self::Measured => "measured",
            Self::Content => "content",
        })
    }
}

/// Bare nodes recorded under ids a test reads them by.
pub(crate) trait RecordNodes {
    /// Record `widget` under the id `id`, its children recorded by `body` and laid out by `layout`.
    fn node(
        &mut self,
        id: &str,
        widget: Widget,
        layout: impl WidgetLayout,
        body: impl FnOnce(&mut Self),
    );

    /// [`Self::node`], with what it asks of its parent at hand as [`LayoutRig::measured`],
    /// [`LayoutRig::min_content`] and [`LayoutRig::max_content`]. The probe around it hugs, so a
    /// `widget` that hugs stands where it would on its own. Probe one that fills only at the top of a
    /// surface: it measures as it would, and stands in what it measured to.
    ///
    /// # Panics
    ///
    /// In the run, on a `widget` with a margin, which its parent would see past the probe.
    fn probed(
        &mut self,
        id: &str,
        widget: Widget,
        layout: impl WidgetLayout,
        body: impl FnOnce(&mut Self),
    );

    /// Record `widget`, a leaf, under the id `id`.
    fn leaf(&mut self, id: &str, widget: Widget);

    /// Record `widget` under the id `id`, holding `run` and no children.
    fn text_leaf(&mut self, id: &str, widget: Widget, run: TextRun<'_>);
}

impl RecordNodes for Recorder {
    #[track_caller]
    fn node(
        &mut self,
        id: &str,
        widget: Widget,
        layout: impl WidgetLayout,
        body: impl FnOnce(&mut Self),
    ) {
        let widget = widget.id(WidgetId::from_hash(id));
        widget.record(self, None, layout, body);
    }

    #[track_caller]
    fn probed(
        &mut self,
        id: &str,
        widget: Widget,
        layout: impl WidgetLayout,
        body: impl FnOnce(&mut Self),
    ) {
        let probe = Widget::new().id(WidgetId::from_hash(id).with("probe"));
        probe.record(self, None, Probe, |rec| {
            rec.node(id, widget, layout, body);
            for mark in [Mark::Measured, Mark::Content] {
                let mark = Widget::new().id(mark.id(id));
                mark.record(rec, None, Leaf, |_| {});
            }
        });
    }

    #[track_caller]
    fn leaf(&mut self, id: &str, widget: Widget) {
        self.node(id, widget, Leaf, |_| {});
    }

    #[track_caller]
    fn text_leaf(&mut self, id: &str, widget: Widget, run: TextRun<'_>) {
        self.node(id, widget, Leaf, |rec| {
            let text = Shape::text(run.text, GlyphFont::new(run.px)).wrap(run.wrap);
            rec.add_shape(text, RgbaF32::WHITE);
        });
    }
}

/// A run of text in the mono face: `px / 2` a char, led at `px`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextRun<'a> {
    text: &'a str,
    px: f32,
    wrap: TextWrap,
}

impl<'a> TextRun<'a> {
    pub(crate) const fn new(text: &'a str, px: f32, wrap: TextWrap) -> Self {
        Self { text, px, wrap }
    }
}

#[cfg(test)]
mod tests {
    use crate::layouts::stack::Stack;
    use crate::tests_kit::layout_rig::{LayoutRig, RecordNodes as _};
    use glam::UVec2;
    use palantir_core::widget::{Recorder, Widget};
    use palantir_core::{Configure, Recording as _, Rect, Size, Sizing, TextShaper, WidgetId};
    use palantir_host::Harness;

    /// The root of a window grows with a child it cannot hold, so a row that fills is 150 wide in
    /// 100, and its own `Fill` child has the 30 past the 120; in 200 it has 80. A surface does so too.
    #[test]
    fn a_surface_lays_out_as_a_window_of_its_size() {
        fn body(rec: &mut Recorder) {
            let wide = Widget::new().size((150.0, 5.0));
            rec.leaf("wide", wide);
            let row = Widget::new().size((Sizing::FILL, 10.0));
            rec.node("row", row, Stack::row(), |rec| {
                rec.leaf("fixed", Widget::new().size((120.0, 10.0)));
                rec.leaf("fill", Widget::new().size((Sizing::FILL, 10.0)));
            });
        }
        for (width, fill) in [(100_u16, 30.0), (200, 80.0)] {
            let want = Rect::new(120.0, 0.0, fill, 10.0);
            let mut rig = LayoutRig::new();
            rig.run(Size::new(width.into(), 50.0), body);
            assert_eq!(rig.rect("fill"), want, "a surface of {width}");

            let window = UVec2::new(width.into(), 50);
            let mut h = Harness::builder(window).shaper(TextShaper::mono()).build();
            h.frame(|ui| body(ui.recorder()));
            let in_window = h.layout_rect(WidgetId::from_hash("fill"));
            assert_eq!(in_window, Some(want), "a window of {width}");
        }
    }
}
