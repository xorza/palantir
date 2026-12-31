//! Layout's own rules over trees no test wrote: every driver, sizing, clamp, gap, span, margin and
//! alignment, collapsed nodes among them, at sizes that round.

use glam::{BVec2, Vec2};
use palantir_core::internals::SeededRng;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{
    Align, Axis, Configure, HAlign, Layers, Size, SizeSpec, Sizing, Spacing, TextWrap, VAlign,
    Visibility,
};
use palantir_widgets::internals::axis;
use palantir_widgets::{CanvasLayout, GridCell, GridLayout, Justify, Stack, Track, WrapStack};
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
    collapsed: bool,
    margin: Spacing,
    /// Its width is `Hug`, with no maximum.
    hugs: bool,
    /// An `hstack` whose width its content and its offer alone set.
    free_row: bool,
    lines: Option<Lines>,
    /// A `wrap_vstack` stands in it, whose width follows the height it is offered.
    wraps_down: bool,
}

/// What the cross extent of a wrap stack is made of, where nothing but its lines sets it.
#[derive(Clone, Copy, Debug)]
struct Lines {
    main: Axis,
    line_gap: f32,
    /// Its margin and padding across the lines.
    around: f32,
}

impl Lines {
    /// How deep the lines are that `children` were arranged in. One starts where a child does not
    /// stand the gap past the last, `line_gap` as well; and where it stands back at the edge the
    /// lines start from and past the line's depth, as after a line that has no length to tell it by.
    fn depth<'s>(self, rig: &LayoutRig, children: impl Iterator<Item = &'s Seen>) -> f32 {
        let (mut depth, mut line) = (0.0, 0.0_f32);
        let mut first: Option<Vec2> = None;
        let mut end: Option<f32> = None;
        for child in children {
            let [left, top, ..] = child.margin.to_array();
            let at = rig.rect(&child.id).min - Vec2::new(left, top);
            let desired = rig.desired(&child.id);
            let start = self.main.main_v(at);
            let past = at - *first.get_or_insert(at);
            let next_line = line + self.line_gap;
            let back = self.main.main_v(past).abs() <= ROUNDING
                && next_line > ROUNDING
                && self.main.cross_v(past) >= depth + next_line - ROUNDING;
            if end.is_some_and(|end| (start - end - self.line_gap).abs() > ROUNDING || back) {
                depth += next_line;
                line = 0.0;
            }
            line = line.max(self.main.cross(desired));
            end = Some(start + self.main.main(desired));
        }
        depth + line
    }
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
        if let Some(size) = track.sizing().fixed_value() {
            return match self.rng.below(3) {
                0 => track.with_min(size / 2.0),
                _ => track,
            };
        }
        match self.rng.below(4) {
            0 => track.with_min(self.length(60)),
            1 => track.with_max(self.length(120)),
            _ => track,
        }
    }

    /// A widget of a random size, clamps, padding and margin, as the node `me`.
    fn boxed(&mut self, me: usize) -> Widget {
        let size = SizeSpec::new(self.sizing(), self.sizing());
        let mut widget = Widget::new().size(size);
        if self.rng.below(5) == 0 {
            widget = widget.align(self.align());
        }
        if self.rng.below(12) == 0 {
            widget = widget.visibility(Visibility::Collapsed);
        }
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
            widget = widget.max_width(self.length(150));
        }
        if self.rng.below(5) == 0 {
            widget = widget.min_size((self.length(20), self.length(20)));
        }
        let seen = &mut self.seen[me];
        seen.margin = widget.authored().margin().unwrap_or_default();
        seen.collapsed = widget.authored().visibility() == Visibility::Collapsed;
        seen.hugs = size.w().is_hug() && widget.authored().max_width().is_none();
        widget
    }

    fn align(&mut self) -> Align {
        let h = [
            HAlign::Auto,
            HAlign::Left,
            HAlign::Center,
            HAlign::Right,
            HAlign::Stretch,
        ];
        let v = [
            VAlign::Auto,
            VAlign::Top,
            VAlign::Center,
            VAlign::Bottom,
            VAlign::Stretch,
        ];
        let pick = [(); 2].map(|()| usize::from(self.rng.within(0, 4)));
        Align::new(h[pick[0]], v[pick[1]])
    }

    fn justify(&mut self) -> Justify {
        [
            Justify::Start,
            Justify::Center,
            Justify::End,
            Justify::SpaceBetween,
            Justify::SpaceAround,
        ][usize::from(self.rng.within(0, 4))]
    }

    /// Record the node `at` and what is under it.
    fn node(&mut self, rec: &mut NodeRecorder<'_>, depth: u32, at: Seen) {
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
            2 + self.rng.below(9)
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
                let widget = self.boxed(me);
                rec.text_leaf(
                    &id,
                    widget,
                    TextRun::new(&words[..count].join(" "), 2.0, wrap),
                );
            }
            1 => rec.leaf(&id, self.boxed(me)),
            2 | 3 => {
                let rows = [self.track(), self.track()];
                let cols = [self.track(), self.track(), self.track()];
                let grid = self.boxed(me);
                rec.node(
                    &id,
                    grid,
                    GridLayout::new()
                        .gap(gap)
                        .line_gap(gap)
                        .tracks(&rows, &cols),
                    |rec| {
                        for col in 0..3_u16 {
                            let probe =
                                Widget::new().size(SizeSpec::new(Sizing::FILL, Sizing::fixed(1.0)));
                            rec.with_child_data(GridCell::at(0, col), |rec| {
                                rec.leaf(&format!("{id}.probe{col}"), probe);
                            });
                        }
                        for i in 0..children {
                            let first = self.rng.within(0, 2);
                            let span = self.rng.within(1, 3 - first);
                            let last = first + span - 1;
                            let row = self.rng.within(0, 1);
                            let rows = NonZeroU16::new(self.rng.within(1, 2 - row)).unwrap();
                            let cell = GridCell::at(row, first)
                                .with_span(rows, NonZeroU16::new(span).unwrap());
                            let at = Seen {
                                columns: Some(Columns {
                                    probes: [first, last].map(|col| format!("{id}.probe{col}")),
                                    grow: cols[usize::from(first)..=usize::from(last)].iter().all(
                                        |t| {
                                            t.max().is_infinite()
                                                && t.sizing().fixed_value().is_none()
                                        },
                                    ),
                                }),
                                unbounded: false,
                                ..child(i)
                            };
                            rec.with_child_data(cell, |rec| self.node(rec, depth - 1, at));
                        }
                    },
                );
            }
            4 => {
                let pos = Vec2::new(self.length(60), self.length(20));
                let widget = self.boxed(me);
                rec.node(&id, widget, CanvasLayout, |rec| {
                    for i in 0..children {
                        rec.with_child_data(pos, |rec| self.node(rec, depth - 1, child(i)));
                    }
                });
            }
            5 => {
                let axes = [
                    BVec2::new(true, false),
                    BVec2::new(false, true),
                    BVec2::TRUE,
                ][usize::from(self.rng.within(0, 2))];
                let size = SizeSpec::new(self.sizing(), self.sizing());
                let widget = Widget::new().pans(axes).size(size);
                let kind = self.rng.below(4);
                let body = |rec: &mut NodeRecorder<'_>| {
                    for i in 0..children {
                        let at = Seen {
                            unbounded: within.unbounded || axes.x,
                            ..child(i)
                        };
                        self.node(rec, depth - 1, at);
                    }
                };
                let along = if axes.x { Axis::X } else { Axis::Y };
                match kind {
                    0 => rec.node(&id, widget, CanvasLayout, body),
                    1 => rec.node(&id, widget, WrapStack::along(along).gap(gap), body),
                    _ if axes == BVec2::TRUE => rec.node(&id, widget, Layers::new(), body),
                    _ => rec.node(&id, widget, Stack::along(along).gap(gap), body),
                }
            }
            _ => {
                let justify = self.justify();
                let widget = self.boxed(me);
                let align = self.align();
                let main = match kind {
                    8 => Some(Axis::X),
                    9 => Some(Axis::Y),
                    _ => None,
                };
                if main == Some(Axis::Y) {
                    let mut over = Some(me);
                    while let Some(node) = over {
                        self.seen[node].wraps_down = true;
                        over = self.seen[node].parent;
                    }
                }
                let authored = widget.authored();
                self.seen[me].lines = main
                    .filter(|&main| {
                        let across = match main {
                            Axis::X => authored.height(),
                            Axis::Y => authored.width(),
                        };
                        justify == Justify::Start
                            && across
                                .expect("a boxed widget is sized")
                                .fixed_value()
                                .is_none()
                            && authored.min_width().is_none()
                            && authored.max_width().is_none()
                    })
                    .map(|main| Lines {
                        main,
                        line_gap: gap,
                        around: axis::other(main).spacing(authored.margin().unwrap_or_default())
                            + axis::other(main).spacing(authored.padding().unwrap_or_default()),
                    });
                self.seen[me].free_row = kind == 6
                    && authored
                        .width()
                        .expect("a boxed widget is sized")
                        .fixed_value()
                        .is_none()
                    && authored.max_width().is_none();
                let body = |rec: &mut NodeRecorder<'_>| {
                    for i in 0..children {
                        self.node(rec, depth - 1, child(i));
                    }
                };
                let stack = |axis| {
                    let stack = Stack::along(axis).gap(gap).justify(justify);
                    stack.child_align(align)
                };
                let wrap = |axis| {
                    let wrap = WrapStack::along(axis).gap(gap);
                    wrap.line_gap(gap).justify(justify).child_align(align)
                };
                match kind {
                    6 => rec.node(&id, widget, stack(Axis::X), body),
                    7 => rec.node(&id, widget, stack(Axis::Y), body),
                    8 => rec.node(&id, widget, wrap(Axis::X), body),
                    9 => rec.node(&id, widget, wrap(Axis::Y), body),
                    _ => rec.node(&id, widget, Layers::new().child_align(align), body),
                }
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
            collapsed: false,
            margin: Spacing::ZERO,
            hugs: false,
            free_row: false,
            lines: None,
            wraps_down: false,
        };
        let mut trees = Trees {
            rng: SeededRng::new(seed),
            seen: &mut seen,
        };
        trees.node(rec, 3, root);
    });
    seen
}

/// Seeds past the sweep whose trees broke a rule: a wrap stack in a box shorter than the text it
/// holds wraps to, a row of a text and a child pulled over its end, a row pulled out past its
/// padding, a grid whose cells span one Fill column between them, a canvas and a row beside a
/// child pulled out past the room they have, wrap stacks whose first line has no length, and
/// measures kept at the very offer they hold from.
const FOUND: [u64; 17] = [
    9756, 19210, 37476, 95232, 114_226, 216_458, 218_143, 463_047, 570_814, 581_412, 656_786,
    713_550, 740_345, 759_068, 784_113, 931_589, 935_220,
];

/// Each tree is laid out wide, narrow and short, and wide again by a rig that keeps its measures, and against
/// one that keeps none. For every node:
///
/// - a kept measure places it as a cold one does;
/// - its min-content is at most its max-content, and it takes at most that;
/// - it takes at most what it is offered or its min-content, the larger: its columns' width, or
///   its parent's and what negative margins beside it give back. A text rounds its width up to a
///   whole px, so each one under the node lets it pass by 1;
/// - in columns that all grow, its cell is no wider than they are, but for its own pull;
/// - in a row offered the width of its content, a `Hug` text has the width of its own;
/// - a wrap stack is as deep as the lines its children stand in and the gaps between them, unless
///   a child pulled out makes them less than its min-content. One its parent hands a longer box
///   than it offered, as beside a sibling that overflows, breaks its lines again and keeps its
///   depth.
///
/// A collapsed node and what is under it have no extent to hold to these.
#[test]
fn a_random_tree_holds_the_rules_of_layout() {
    let mut warm = LayoutRig::new();
    let mut cold = LayoutRig::new();
    for seed in (1..=2000).chain(FOUND) {
        let mut sizes = SeededRng::new(seed);
        let wide = Size::new(f32::from(sizes.within(500, 6000)) / 10.0, 300.3);
        let narrow = Size::new(f32::from(sizes.within(200, 3000)) / 10.0, 20.7);
        for surface in [wide, narrow, wide] {
            let seen = run(&mut warm, seed, surface);
            cold.forget();
            run(&mut cold, seed, surface);
            let mut bounds: Vec<f32> = Vec::new();
            let mut gone: Vec<bool> = Vec::new();
            for (idx, node) in seen.iter().enumerate() {
                let id = &node.id;
                gone.push(node.collapsed || node.parent.is_some_and(|parent| gone[parent]));
                if gone[idx] {
                    bounds.push(0.0);
                    assert_eq!(warm.rect(id), cold.rect(id));
                    continue;
                }
                let at = format!("seed {seed}, {surface:?}, {id}");
                let rect = cold.rect(id);
                assert_eq!(warm.rect(id), rect, "{at}: a kept measure");

                let taken = cold.desired(id).w;
                let least = cold.intrinsic(id, Axis::X, LenReq::MinContent);
                let most = cold.intrinsic(id, Axis::X, LenReq::MaxContent);
                assert!(least <= most + ROUNDING, "{at}: {least} over {most}");
                let most = if node.wraps_down { f32::INFINITY } else { most };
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
                let bound = if node.wraps_down {
                    f32::INFINITY
                } else {
                    offer.max(least) + texts
                };
                bounds.push(bound);
                assert!(
                    taken <= bound + ROUNDING,
                    "{at}: takes {taken}, offered {offer}"
                );

                if let Some(row) = node.parent.map(|parent| &seen[parent])
                    && row.free_row
                    && node.hugs
                    && node.is_text
                    && !row.wraps_down
                {
                    let whole = cold.intrinsic(&row.id, Axis::X, LenReq::MaxContent);
                    if cold.offered(&row.id).w >= whole {
                        assert!(
                            taken + texts + ROUNDING >= most,
                            "{at}: {taken} of {most} in a row of {whole}"
                        );
                    }
                }
                let slot = rect.inflated_by(node.margin).size;
                if let Some(lines) = node.lines.filter(|lines| {
                    let measured = cold.offered(id).max(cold.desired(id));
                    lines.main.main(slot) <= lines.main.main(measured) + ROUNDING
                }) {
                    let children = seen
                        .iter()
                        .filter(|n| n.parent == Some(idx) && !n.collapsed);
                    let depth = lines.depth(&cold, children) + lines.around;
                    let taken = lines.main.cross(cold.desired(id));
                    if depth >= cold.intrinsic(id, axis::other(lines.main), LenReq::MinContent) {
                        assert!(
                            (taken - depth).abs() <= ROUNDING,
                            "{at}: {taken} deep over lines of {depth}"
                        );
                    }
                }

                let grow = node
                    .columns
                    .as_ref()
                    .is_some_and(|columns| columns.grow && !node.wraps_down);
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
