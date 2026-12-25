//! Layout's own rules over trees no test wrote: every driver, sizing, clamp, gap, span and margin,
//! at sizes that round.

use crate::internals::layout_rig::{GridTracks, LayoutRig, NodeRecorder, TextRun};
use crate::internals::seeded_rng::SeededRng;
use crate::layout::intrinsic::len_req::LenReq;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::text::wrap::TextWrap;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use std::num::NonZeroU16;

/// How far f32 sums of a few hundred px drift.
const ROUNDING: f32 = 0.01;

/// A node of one tree, and what the checks read of it.
#[derive(Clone, Debug)]
struct Seen {
    id: String,
    parent: Option<usize>,
    /// Whether a scroll above it pans across, so nothing bounds its width.
    unbounded: bool,
    columns: Option<Columns>,
    /// How far a negative margin pulls it out to the left, px.
    pulled: f32,
    is_text: bool,
}

/// The columns a cell lies in.
#[derive(Clone, Debug)]
struct Columns {
    /// The leaves that fill the first and the last of them.
    probes: [String; 2],
    /// Whether each grows to its content: neither Fixed nor under a `max`.
    grow: bool,
}

/// One random tree, recorded alike each time its seed is replayed.
struct Trees<'a> {
    rng: SeededRng,
    seen: &'a mut Vec<Seen>,
}

impl Trees<'_> {
    /// A length to a tenth of a px, up to `max`.
    fn length(&mut self, max: u16) -> f32 {
        f32::from(self.rng.within(0, max * 10)) / 10.0
    }

    fn sizing(&mut self) -> Sizing {
        match self.rng.below(5) {
            0 | 1 => Sizing::HUG,
            2 | 3 => Sizing::fill(f32::from(self.rng.within(1, 3))),
            _ => Sizing::fixed(self.length(150)),
        }
    }

    fn track(&mut self) -> Track {
        let track = Track::new(self.sizing());
        if track.sizing().fixed_value().is_some() {
            return track;
        }
        match self.rng.below(4) {
            0 => track.with_min(self.length(60)),
            1 => track.with_max(self.length(120)),
            _ => track,
        }
    }

    /// `widget` of a random size, clamps, padding and margin, as the node `me`.
    fn boxed(&mut self, me: usize, widget: Widget) -> Widget {
        let mut widget = widget.size(SizeSpec::new(self.sizing(), self.sizing()));
        if self.rng.below(4) == 0 {
            widget = widget.padding(self.length(9));
        }
        match self.rng.below(8) {
            0 | 1 => widget = widget.margin(self.length(9)),
            2 => {
                let pulled = self.length(30);
                self.seen[me].pulled = pulled;
                widget = widget.margin((-pulled, -self.length(30), 0.0, 0.0));
            }
            _ => {}
        }
        if self.rng.below(5) == 0 {
            widget = widget.max_size((self.length(150), f32::INFINITY));
        }
        if self.rng.below(5) == 0 {
            widget = widget.min_size((self.length(20), self.length(20)));
        }
        widget
    }

    /// Record the node `at` and what is under it, `place` putting it where its parent wants it.
    fn node(
        &mut self,
        rec: &mut NodeRecorder<'_>,
        depth: u32,
        at: Seen,
        place: &dyn Fn(Widget) -> Widget,
    ) {
        let id = at.id.clone();
        let me = self.seen.len();
        let within = Seen {
            parent: Some(me),
            columns: None,
            ..at.clone()
        };
        let child = |i: u64| Seen {
            id: format!("{id}.{i}"),
            ..within.clone()
        };
        self.seen.push(at);
        let kind = if depth == 0 {
            self.rng.below(2)
        } else {
            2 + self.rng.below(8)
        };
        let gap = self.length(7);
        let children = 1 + self.rng.below(3);
        match kind {
            0 => {
                let words = [24, 42, 12, 66, 30].map(|chars| "x".repeat(chars));
                let count = usize::from(self.rng.within(1, 5));
                let wrap = [
                    TextWrap::Wrap,
                    TextWrap::WrapWithOverflow,
                    TextWrap::Ellipsis,
                    TextWrap::SingleLine,
                ][usize::from(self.rng.within(0, 3))];
                self.seen[me].is_text = true;
                let widget = place(self.boxed(me, Widget::leaf()));
                rec.text_leaf(
                    &id,
                    widget,
                    TextRun::new(&words[..count].join(" "), 2.0, wrap),
                );
            }
            1 => rec.leaf(&id, place(self.boxed(me, Widget::leaf()))),
            2 | 3 => {
                let rows = [self.track(), self.track()];
                let cols = [self.track(), self.track(), self.track()];
                let widget = place(self.boxed(me, Widget::grid()));
                let tracks = GridTracks {
                    rows: &rows,
                    cols: &cols,
                };
                rec.grid(&id, widget.gap(gap).line_gap(gap), tracks, |rec| {
                    for col in 0..3_u16 {
                        let probe =
                            Widget::leaf().size(SizeSpec::new(Sizing::FILL, Sizing::fixed(1.0)));
                        rec.leaf(&format!("{id}.probe{col}"), probe.grid_cell((0, col)));
                    }
                    for i in 0..children {
                        let first = self.rng.within(0, 2);
                        let span = self.rng.within(1, 3 - first);
                        let last = first + span - 1;
                        let cell = GridCell::at(self.rng.within(0, 1), first)
                            .with_span(NonZeroU16::MIN, NonZeroU16::new(span).unwrap());
                        let at = Seen {
                            columns: Some(Columns {
                                probes: [first, last].map(|col| format!("{id}.probe{col}")),
                                grow: cols[usize::from(first)..=usize::from(last)].iter().all(
                                    |t| t.max().is_infinite() && t.sizing().fixed_value().is_none(),
                                ),
                            }),
                            unbounded: false,
                            ..child(i)
                        };
                        self.node(rec, depth - 1, at, &|w| w.grid_cell(cell));
                    }
                });
            }
            4 => {
                let pos = (self.length(60), self.length(20));
                let widget = place(self.boxed(me, Widget::canvas()));
                rec.node(&id, widget, |rec| {
                    for i in 0..children {
                        self.node(rec, depth - 1, child(i), &|w| w.at(pos));
                    }
                });
            }
            5 => {
                let axes = [
                    ScrollAxes::HORIZONTAL,
                    ScrollAxes::VERTICAL,
                    ScrollAxes::BOTH,
                ][usize::from(self.rng.within(0, 2))];
                let size = SizeSpec::new(self.sizing(), self.sizing());
                let widget = place(Widget::scroll(axes.fit_content(size)).size(size));
                rec.node(&id, widget.gap(gap), |rec| {
                    for i in 0..children {
                        let at = Seen {
                            unbounded: within.unbounded || axes.pans(Axis::X),
                            ..child(i)
                        };
                        self.node(rec, depth - 1, at, &|w| w);
                    }
                });
            }
            _ => {
                let panel = match kind {
                    6 => Widget::hstack(),
                    7 => Widget::vstack(),
                    8 => Widget::wrap_hstack(),
                    _ => Widget::zstack(),
                };
                let widget = place(self.boxed(me, panel));
                rec.node(&id, widget.gap(gap).line_gap(gap), |rec| {
                    for i in 0..children {
                        self.node(rec, depth - 1, child(i), &|w| w);
                    }
                });
            }
        }
    }
}

/// Lay the tree of `seed` out in `surface`.
fn run(rig: &mut LayoutRig, seed: u64, surface: Size) -> Vec<Seen> {
    let mut seen = Vec::new();
    rig.run(surface, |rec| {
        let root = Seen {
            id: "root".to_owned(),
            parent: None,
            unbounded: false,
            columns: None,
            pulled: 0.0,
            is_text: false,
        };
        let mut trees = Trees {
            rng: SeededRng::new(seed),
            seen: &mut seen,
        };
        trees.node(rec, 3, root, &|w| w);
    });
    seen
}

/// Each tree is laid out wide, narrow and wide again by a rig that keeps its measures, and against
/// one that keeps none. For every node:
///
/// - a kept measure places it as a cold one does;
/// - its min-content is at most its max-content, and it takes at most that;
/// - it takes at most what it is offered or its min-content, the larger: its columns' width, or
///   its parent's and what negative margins beside it give back. A text rounds its width up to a
///   whole px, so each one under the node lets it pass by 1;
/// - in columns that all grow, its cell is no wider than they are, but for its own pull.
#[test]
fn a_random_tree_holds_the_rules_of_layout() {
    let mut warm = LayoutRig::new();
    let mut cold = LayoutRig::new();
    for seed in 1..=2000 {
        let mut sizes = SeededRng::new(seed);
        let wide = Size::new(f32::from(sizes.within(500, 6000)) / 10.0, 300.3);
        let narrow = Size::new(f32::from(sizes.within(200, 3000)) / 10.0, 200.7);
        for surface in [wide, narrow, wide] {
            let seen = run(&mut warm, seed, surface);
            cold.forget();
            run(&mut cold, seed, surface);
            let mut bounds: Vec<f32> = Vec::new();
            for node in &seen {
                let id = &node.id;
                let at = format!("seed {seed}, {surface:?}, {id}");
                let rect = cold.rect(id);
                assert_eq!(warm.rect(id), rect, "{at}: a kept measure");

                let taken = cold.desired(id).w;
                let least = cold.intrinsic(id, Axis::X, LenReq::MinContent);
                let most = cold.intrinsic(id, Axis::X, LenReq::MaxContent);
                assert!(least <= most + ROUNDING, "{at}: {least} over {most}");
                assert!(
                    taken <= most + ROUNDING,
                    "{at}: takes {taken}, at most {most}"
                );

                let texts = seen
                    .iter()
                    .filter(|n| n.is_text && n.id.starts_with(id.as_str()))
                    .count() as f32;
                let columns = node.columns.as_ref().map(|columns| {
                    let [first, last] = &columns.probes;
                    cold.rect(last).max().x - cold.rect(first).min.x
                });
                let offer = if node.unbounded {
                    f32::INFINITY
                } else if let Some(columns) = columns {
                    columns
                } else if let Some(parent) = node.parent {
                    let siblings = seen
                        .iter()
                        .filter(|n| n.parent == node.parent && n.id != *id);
                    bounds[parent] + seen[parent].pulled + siblings.map(|n| n.pulled).sum::<f32>()
                } else {
                    surface.w
                };
                let bound = offer.max(least) + texts;
                bounds.push(bound);
                assert!(
                    taken <= bound + ROUNDING,
                    "{at}: takes {taken}, offered {offer}"
                );

                let grow = node.columns.as_ref().is_some_and(|columns| columns.grow);
                if let Some(columns) = columns.filter(|_| grow) {
                    let width = rect.size.w;
                    assert!(
                        width <= columns + node.pulled + texts + ROUNDING,
                        "{at}: {width} wide in columns of {columns}"
                    );
                }
            }
        }
    }
}
