use crate::internals::panic_probe;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::math::domain;
use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
use crate::scene::node::Node;
use crate::scene::node::node_mode::NodeMode;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Ident;
use crate::widget_core::widget::Widget;
use crate::widget_core::widget::suite_internals::id_recipe;
use glam::{BVec2, Vec2};
use std::num::NonZeroU16;

/// The `default_*` family fills in only where the caller stayed silent (the trait's half of "explicit wins, the theme fills the rest"). A `#[track_caller]` auto id must not count as set, or `default_id` is unreachable.
#[test]
fn default_setters_fill_only_where_the_caller_stayed_silent() {
    let fallback_id = WidgetId::from_hash("fallback");
    let caller_id = WidgetId::from_hash("caller");
    let fallback_padding = Spacing::all(4.0);
    let caller_padding = Spacing::all(9.0);

    let filled = Widget::leaf()
        .default_id(fallback_id)
        .default_padding(fallback_padding)
        .default_min_size(Size::new(10.0, 0.0))
        .default_max_size(Size::new(200.0, 300.0));
    assert!(matches!(filled.ident, Ident::Recipe(IdRecipe::Verbatim(v)) if v == fallback_id));
    assert_eq!(filled.node.padding, Some(fallback_padding));
    assert_eq!(filled.node.min_size, Some(Size::new(10.0, 0.0)));
    assert_eq!(filled.node.max_size, Some(Size::new(200.0, 300.0)));

    // Caller spoke first: every default is a no-op, including the deliberate zero.
    let kept = Widget::leaf()
        .id(caller_id)
        .padding(caller_padding)
        .min_size(Size::ZERO)
        .max_size(Size::new(50.0, 60.0))
        .default_id(fallback_id)
        .default_padding(fallback_padding)
        .default_min_size(Size::new(10.0, 0.0))
        .default_max_size(Size::new(200.0, 300.0));
    assert!(matches!(kept.ident, Ident::Recipe(IdRecipe::Verbatim(v)) if v == caller_id));
    assert_eq!(kept.node.padding, Some(caller_padding));
    assert_eq!(
        kept.node.min_size,
        Some(Size::ZERO),
        "an explicit zero survives"
    );
    assert_eq!(kept.node.max_size, Some(Size::new(50.0, 60.0)));

    // The rest of the family: each fills a silent field as its setter would, and leaves a set one.
    let authored = |widget: Widget| {
        widget
            .size(30.0)
            .margin(3.0)
            .align(Align::CENTER)
            .child_align(Align::TOP)
            .justify(Justify::End)
            .gap(5.0)
            .line_gap(6.0)
            .clip(ClipMode::Rect)
    };
    let defaulted = |widget: Widget| {
        widget
            .default_size(30.0)
            .default_margin(3.0)
            .default_align(Align::CENTER)
            .default_child_align(Align::TOP)
            .default_justify(Justify::End)
            .default_gap(5.0)
            .default_line_gap(6.0)
            .default_clip(ClipMode::Rect)
    };
    let other = Widget::leaf()
        .size(40.0)
        .margin(4.0)
        .align(Align::BOTTOM_RIGHT)
        .child_align(Align::BOTTOM)
        .justify(Justify::Center)
        .gap(7.0)
        .line_gap(8.0)
        .clip(ClipMode::Rounded);
    let set = other.node;
    assert_eq!(
        defaulted(Widget::leaf()).node,
        authored(Widget::leaf()).node
    );
    assert_eq!(defaulted(other).node, set);

    // `id_salt` is explicit too, so it blocks the fallback the same way.
    let salted = Widget::leaf().id_salt("row").default_id(fallback_id);
    assert!(matches!(
        salted.ident,
        Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Hash(_)))
    ));
}

#[test]
fn builder_setters_cover_the_complete_external_node_surface() {
    use crate::primitives::layout::sizing::Sizing;

    let id = WidgetId::from_hash("complete-configuration-surface");
    let size: SizeSpec = (Sizing::fixed(40.0), Sizing::fixed(30.0)).into();
    let min_size = Size::new(10.0, 12.0);
    let max_size = Size::new(100.0, 120.0);
    let padding = Spacing::new(1.0, 2.0, 3.0, 4.0);
    let margin = Spacing::new(5.0, 6.0, 7.0, 8.0);
    let pos = Vec2::new(9.0, 10.0);
    let align = Align::new(HAlign::Right, VAlign::Bottom);
    let child_align = Align::new(HAlign::Center, VAlign::Top);
    let sense = Sense::CLICK | Sense::DRAG;
    let transform = TranslateScale::new(Vec2::new(11.0, 12.0), 1.5);

    let widget = Widget::hstack()
        .id(id)
        .size(size)
        .min_size(min_size)
        .max_size(max_size)
        .padding(padding)
        .margin(margin)
        .at(pos)
        .grid_cell(
            GridCell::at(2, 3).with_span(NonZeroU16::new(4).unwrap(), NonZeroU16::new(5).unwrap()),
        )
        .gap(6.0)
        .line_gap(7.0)
        .justify(Justify::SpaceBetween)
        .align(align)
        .child_align(child_align)
        .sense(sense)
        .disabled(true)
        .focusable(true)
        .tab_stop(false)
        .arrow_focus(Axis::Y)
        .tab_idx(-3)
        .input_scope(KeyFilter::TEXT_FIELD)
        .visibility(Visibility::Hidden)
        .clip(ClipMode::Rect)
        .transform(transform);

    assert!(matches!(widget.ident, Ident::Recipe(IdRecipe::Verbatim(value)) if value == id));
    assert_eq!(widget.authored().size(), Some(size));
    assert_eq!(widget.authored().min_size(), Some(min_size));
    assert_eq!(widget.authored().max_size(), Some(max_size));
    assert_eq!(widget.authored().padding(), Some(padding));
    assert_eq!(widget.authored().margin(), Some(margin));
    assert_eq!(widget.authored().pos(), pos);
    assert_eq!(
        widget.authored().grid_cell(),
        GridCell::at(2, 3).with_span(NonZeroU16::new(4).unwrap(), NonZeroU16::new(5).unwrap())
    );
    assert_eq!(widget.authored().gap(), Some(6.0));
    assert_eq!(widget.authored().line_gap(), Some(7.0));
    assert_eq!(widget.authored().justify(), Some(Justify::SpaceBetween));
    assert_eq!(widget.authored().align(), align);
    assert_eq!(widget.authored().child_align(), child_align);
    assert_eq!(widget.authored().sense(), sense);
    assert!(widget.authored().disabled());
    assert!(widget.authored().focusable());
    assert!(!widget.authored().tab_stop());
    assert_eq!(widget.authored().arrow_focus(), Some(Axis::Y));
    assert_eq!(widget.authored().tab_idx(), -3);
    assert_eq!(widget.authored().input_scope(), KeyFilter::TEXT_FIELD);
    assert_eq!(widget.authored().visibility(), Visibility::Hidden);
    assert_eq!(widget.authored().clip(), Some(ClipMode::Rect));
    assert_eq!(widget.authored().transform(), transform);
}

/// The other half of [`builder_setters_cover_the_complete_external_node_surface`]: every reader answers the untouched default on an unconfigured widget.
#[test]
fn authored_readers_answer_the_defaults_before_anything_is_set() {
    let widget = Widget::hstack();

    assert_eq!(widget.authored().size(), None);
    assert_eq!(widget.authored().min_size(), None);
    assert_eq!(widget.authored().max_size(), None);
    assert_eq!(widget.authored().padding(), None);
    assert_eq!(widget.authored().margin(), None);
    assert_eq!(widget.authored().clip(), None);
    assert_eq!(widget.authored().gap(), None);
    assert_eq!(widget.authored().line_gap(), None);
    assert_eq!(widget.authored().pos(), Vec2::ZERO);
    assert_eq!(widget.authored().grid_cell(), GridCell::default());
    assert_eq!(widget.authored().justify(), None);
    assert_eq!(widget.authored().align(), Align::default());
    assert_eq!(widget.authored().child_align(), Align::default());
    assert_eq!(widget.authored().sense(), Sense::NONE);
    assert!(!widget.authored().disabled());
    assert!(!widget.authored().focusable());
    assert!(widget.authored().tab_stop());
    assert_eq!(widget.authored().arrow_focus(), None);
    assert_eq!(widget.authored().tab_idx(), 0);
    assert_eq!(widget.authored().input_scope(), KeyFilter::NONE);
    assert_eq!(widget.authored().visibility(), Visibility::Visible);
    assert_eq!(widget.authored().transform(), TranslateScale::IDENTITY);
}

#[test]
fn constructors_install_layout_modes() {
    let cases = [
        (Widget::leaf(), LayoutMode::Leaf),
        (Widget::hstack(), LayoutMode::Stack(Axis::X)),
        (Widget::vstack(), LayoutMode::Stack(Axis::Y)),
        (Widget::wrap_hstack(), LayoutMode::WrapStack(Axis::X)),
        (Widget::wrap_vstack(), LayoutMode::WrapStack(Axis::Y)),
        (Widget::zstack(), LayoutMode::ZStack),
        (Widget::canvas(), LayoutMode::Canvas),
    ];
    for (widget, expected) in cases {
        assert_eq!(widget.node.mode, NodeMode::Resolved(expected));
    }
    assert_eq!(Widget::grid().node.mode, NodeMode::PendingGrid);
    assert_eq!(Widget::placed().node.mode, NodeMode::PendingPlacing);
}

#[test]
fn node_bounds_accept_ordered_ranges_and_equal_axis_boundaries() {
    let min_then_max = Widget::leaf().min_size((10.0, 20.0)).max_size((10.0, 30.0));
    assert_eq!(min_then_max.node.min_size, Some(Size::new(10.0, 20.0)));
    assert_eq!(min_then_max.node.max_size, Some(Size::new(10.0, 30.0)));

    let max_then_min = Widget::leaf().max_size((30.0, 20.0)).min_size((10.0, 20.0));
    assert_eq!(max_then_min.node.min_size, Some(Size::new(10.0, 20.0)));
    assert_eq!(max_then_min.node.max_size, Some(Size::new(30.0, 20.0)));

    let unbounded = Widget::leaf().max_size(Size::INF);
    assert_eq!(unbounded.node.max_size, Some(Size::INF));
}

/// A minimum above the maximum resolves as in CSS (minimum wins, per axis, either setter order); each bound panics only outside its own kind (minimum a length, maximum an extent).
#[test]
fn node_bounds_coerce_their_order_and_validate_their_kinds() {
    type Case = (&'static str, fn() -> Widget);
    let raised = Widget::leaf()
        .max_size((10.0, f32::INFINITY))
        .min_size((11.0, 0.0));
    assert_eq!(raised.node.max_size, Some(Size::new(11.0, f32::INFINITY)));
    let raised = Widget::leaf()
        .min_size((0.0, 11.0))
        .max_size((f32::INFINITY, 10.0));
    assert_eq!(raised.node.max_size, Some(Size::new(f32::INFINITY, 11.0)));

    let cases: &[Case] = &[
        (domain::LENGTH_RULE, || {
            Widget::leaf().min_size((f32::INFINITY, 0.0))
        }),
        (domain::LENGTH_RULE, || {
            Widget::leaf().min_size((0.0, f32::INFINITY))
        }),
        (domain::LENGTH_RULE, || {
            Widget::leaf().min_size((f32::NAN, 0.0))
        }),
        (domain::LENGTH_RULE, || Widget::leaf().min_size((-1.0, 0.0))),
        (domain::EXTENT_RULE, || {
            Widget::leaf().max_size((f32::NEG_INFINITY, f32::INFINITY))
        }),
        (domain::EXTENT_RULE, || {
            Widget::leaf().max_size((f32::INFINITY, f32::NAN))
        }),
    ];
    for &(rule, build) in cases {
        panic_probe::assert_panics_with(rule, build);
    }
}

#[test]
fn packed_gaps_accept_f16_boundaries_and_reject_invalid_values() {
    type Case = (&'static str, fn() -> Widget);

    let valid = Widget::hstack()
        .gap(domain::MAX_LANE)
        .line_gap(domain::MAX_LANE);
    assert_eq!(valid.authored().gap(), Some(domain::MAX_LANE));
    assert_eq!(valid.authored().line_gap(), Some(domain::MAX_LANE));

    let cases: &[Case] = &[
        ("negative gap", || Widget::hstack().gap(-1.0)),
        ("NaN gap", || Widget::hstack().gap(f32::NAN)),
        ("positive infinite gap", || {
            Widget::hstack().gap(f32::INFINITY)
        }),
        ("negative infinite gap", || {
            Widget::hstack().gap(f32::NEG_INFINITY)
        }),
        ("f16-overflow gap", || Widget::hstack().gap(65520.0)),
        ("negative line gap", || Widget::wrap_hstack().line_gap(-1.0)),
        ("NaN line gap", || Widget::wrap_hstack().line_gap(f32::NAN)),
        ("positive infinite line gap", || {
            Widget::wrap_hstack().line_gap(f32::INFINITY)
        }),
        ("negative infinite line gap", || {
            Widget::wrap_hstack().line_gap(f32::NEG_INFINITY)
        }),
        ("f16-overflow line gap", || {
            Widget::wrap_hstack().line_gap(65520.0)
        }),
    ];

    for &(_label, build) in cases {
        panic_probe::assert_panics_with(domain::LENGTH_LANE_RULE, build);
    }
}

/// A canvas position is an offset per axis and a grid span a count: zero names no cell and panics.
#[test]
fn position_validates_its_kind_and_a_grid_span_keeps_its_cell() {
    panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
        Widget::leaf().at(Vec2::new(f32::NAN, 0.0))
    });
    panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
        Widget::leaf().at(Vec2::new(0.0, f32::INFINITY))
    });
    let at = Widget::leaf().at(Vec2::new(-5.0, 7.0));
    assert_eq!(at.node.pos, Vec2::new(-5.0, 7.0));
    let cell =
        GridCell::at(1, 2).with_span(NonZeroU16::new(3).unwrap(), NonZeroU16::new(4).unwrap());
    assert_eq!(
        (cell.row(), cell.col(), cell.row_span(), cell.col_span()),
        (
            1,
            2,
            NonZeroU16::new(3).unwrap(),
            NonZeroU16::new(4).unwrap()
        ),
    );
}

/// A split, and which half of its node each setter lands on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Half {
    Frame,
    Body,
    /// The one the caller split, a frame or a body.
    Split,
}

/// What a caller sets on a widget goes, exactly, to one node of the two a split leaves: its place
/// and its size to the frame, what lays out its children to the body, and its input to the one
/// that keeps its id. Each row's expectation is the bare split with only that field changed, so a
/// field given to both, to the wrong one or to neither fails. [`Widget::configured_as`] keeps each
/// under another panel.
#[test]
fn a_split_gives_each_setting_to_one_half() {
    type Row = (&'static str, fn(Widget) -> Widget, Half, fn(&mut Node));
    let rows: [Row; 25] = [
        (
            "size",
            |w| w.size((120.0, Sizing::HUG)),
            Half::Frame,
            |n| n.size = Some((Sizing::fixed(120.0), Sizing::HUG).into()),
        ),
        (
            "min_size",
            |w| w.min_size(Size::new(10.0, 20.0)),
            Half::Frame,
            |n| n.min_size = Some(Size::new(10.0, 20.0)),
        ),
        (
            "max_size",
            |w| w.max_size(Size::new(300.0, 400.0)),
            Half::Frame,
            |n| n.max_size = Some(Size::new(300.0, 400.0)),
        ),
        (
            "padding",
            |w| w.padding(4.0),
            Half::Body,
            |n| n.padding = Some(Spacing::all(4.0)),
        ),
        (
            "margin",
            |w| w.margin(-2.0),
            Half::Frame,
            |n| n.margin = Some(Spacing::all(-2.0)),
        ),
        (
            "position",
            |w| w.at(Vec2::new(7.0, 9.0)),
            Half::Frame,
            |n| n.pos = Vec2::new(7.0, 9.0),
        ),
        (
            "grid_cell",
            |w| {
                w.grid_cell(
                    GridCell::at(1, 2)
                        .with_span(NonZeroU16::new(2).unwrap(), NonZeroU16::new(3).unwrap()),
                )
            },
            Half::Frame,
            |n| {
                n.grid = GridCell::at(1, 2)
                    .with_span(NonZeroU16::new(2).unwrap(), NonZeroU16::new(3).unwrap());
            },
        ),
        ("gap", |w| w.gap(3.0), Half::Body, |n| n.gaps.set_gap(3.0)),
        (
            "line_gap",
            |w| w.line_gap(5.0),
            Half::Body,
            |n| n.gaps.set_line_gap(5.0),
        ),
        (
            "justify",
            |w| w.justify(Justify::SpaceBetween),
            Half::Body,
            |n| n.justify = Some(Justify::SpaceBetween),
        ),
        (
            "align",
            |w| w.align(Align::CENTER),
            Half::Frame,
            |n| n.align = Align::CENTER,
        ),
        (
            "child_align",
            |w| w.child_align(Align::CENTER),
            Half::Body,
            |n| n.child_align = Align::CENTER,
        ),
        (
            "sense",
            |w| w.sense(Sense::CLICK),
            Half::Split,
            |n| n.flags.set_sense(Sense::CLICK),
        ),
        (
            "disabled",
            |w| w.disabled(true),
            Half::Split,
            |n| n.flags.set_disabled(true),
        ),
        (
            "focusable",
            |w| w.focusable(true),
            Half::Split,
            |n| n.flags.set_focusable(true),
        ),
        (
            "tab_stop",
            |w| w.tab_stop(false),
            Half::Split,
            |n| n.flags.set_tab_stop(false),
        ),
        (
            "arrow_focus",
            |w| w.arrow_focus(Axis::Y),
            Half::Split,
            |n| n.flags.set_arrow_focus(Some(Axis::Y)),
        ),
        (
            "tab_idx",
            |w| w.tab_idx(-3),
            Half::Split,
            |n| n.tab_idx = -3,
        ),
        (
            "input_scope",
            |w| w.input_scope(KeyFilter::ALL),
            Half::Split,
            |n| n.flags.set_key_filter(KeyFilter::ALL),
        ),
        (
            "visibility",
            |w| w.visibility(Visibility::Hidden),
            Half::Frame,
            |n| n.visibility = Visibility::Hidden,
        ),
        (
            "collapsed",
            |w| w.visibility(Visibility::Collapsed),
            Half::Frame,
            |n| n.visibility = Visibility::Collapsed,
        ),
        (
            "clip",
            |w| w.clip(ClipMode::None),
            Half::Body,
            |n| n.clip = Some(ClipMode::None),
        ),
        (
            "rounded clip",
            |w| w.clip(ClipMode::Rounded),
            Half::Body,
            |n| n.clip = Some(ClipMode::Rounded),
        ),
        // A themed default writes the same field as the setter; one row proves it routes too.
        (
            "default_padding",
            |w| w.default_padding(6.0),
            Half::Body,
            |n| n.padding = Some(Spacing::all(6.0)),
        ),
        (
            "transform",
            |w| w.transform(TranslateScale::from_scale(2.0)),
            Half::Body,
            |n| n.transform = TranslateScale::from_scale(2.0),
        ),
    ];

    let part_id = WidgetId::from_hash("part");
    let bare = || Widget::vstack().id(WidgetId::from_hash("own"));
    // The two nodes of a split of `widget`, and which of them is the caller's.
    let split = |mut widget: Widget, own: Half| {
        let own_id = id_recipe(&widget).raw_id(None);
        let part = match own {
            Half::Body => widget.split_frame(part_id),
            _ => widget.split_body(part_id),
        };
        assert_eq!(id_recipe(&part).raw_id(None), part_id);
        assert_eq!(id_recipe(&widget).raw_id(None), own_id);
        match own {
            Half::Body => [part.node, widget.node],
            _ => [widget.node, part.node],
        }
    };
    let as_canvas = |widget: Widget| Widget::canvas().configured_as(widget);

    for own in [Half::Frame, Half::Body] {
        let [frame, body] = split(bare(), own);
        assert_eq!(frame, Widget::zstack().node);
        assert_eq!(body, Widget::vstack().size(SizeSpec::FILL).node);
        for (setter, apply, half, expect) in rows {
            let [mut want_frame, mut want_body] = [frame, body];
            expect(match if half == Half::Split { own } else { half } {
                Half::Frame => &mut want_frame,
                _ => &mut want_body,
            });
            assert!(
                want_frame != frame || want_body != body,
                "`{setter}` row expects the bare split",
            );
            let [got_frame, got_body] = split(apply(bare()), own);
            assert_eq!(got_frame, want_frame, "`{setter}` on the frame");
            assert_eq!(got_body, want_body, "`{setter}` on the body");
        }
    }
    for (setter, apply, _, expect) in rows {
        let got = as_canvas(apply(bare()));
        let mut want = Widget::canvas().node;
        expect(&mut want);
        assert_eq!(got.node, want, "`{setter}` under another panel");
        assert_eq!(id_recipe(&got).raw_id(None), WidgetId::from_hash("own"));
    }
}

#[test]
fn a_viewport_flows_along_one_axis_or_layers() {
    let mode = |widget: Widget| widget.node.mode;
    let scroll = |axes| NodeMode::Resolved(LayoutMode::Scroll(axes));
    assert_eq!(
        mode(Widget::scroll(Axis::X)),
        scroll(ScrollAxes::HORIZONTAL)
    );
    assert_eq!(mode(Widget::scroll(Axis::Y)), scroll(ScrollAxes::VERTICAL));
    assert_eq!(
        mode(Widget::scroll_layers(BVec2::TRUE)),
        scroll(ScrollAxes::BOTH)
    );
}
