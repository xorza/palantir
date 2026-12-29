use crate::internals::panic_probe;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::layout_mode::{GridDefId, PlacingId};
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::scene::node::*;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use glam::BVec2;

/// Every packed field reads back what it was set to, alone and with every other set, so a bit that
/// leaks into a neighbor shows.
#[test]
fn flag_setters_round_trip_each_field_independently() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Fields {
        sense: Sense,
        disabled: bool,
        clip: ClipMode,
        focusable: bool,
        arrow_focus: Option<Axis>,
        key_filter: KeyFilter,
        blocks_below: bool,
    }
    let unset = Fields {
        sense: Sense::NONE,
        disabled: false,
        clip: ClipMode::None,
        focusable: false,
        arrow_focus: None,
        key_filter: KeyFilter::NONE,
        blocks_below: false,
    };
    let cases = [
        unset,
        Fields {
            sense: Sense::CLICK | Sense::DRAG,
            ..unset
        },
        Fields {
            disabled: true,
            clip: ClipMode::Rounded,
            focusable: true,
            ..unset
        },
        Fields {
            arrow_focus: Some(Axis::X),
            ..unset
        },
        Fields {
            key_filter: KeyFilter::ALL,
            ..unset
        },
        Fields {
            blocks_below: true,
            ..unset
        },
        Fields {
            sense: Sense::CLICK | Sense::DRAG,
            disabled: true,
            clip: ClipMode::Rounded,
            focusable: true,
            arrow_focus: Some(Axis::Y),
            key_filter: KeyFilter::ALL,
            blocks_below: true,
        },
    ];
    for want in cases {
        let mut f = NodeFlags::default();
        f.set_sense(want.sense);
        f.set_disabled(want.disabled);
        f.set_clip(want.clip);
        assert!(f.is_tab_stop(), "{want:?}: a stop by default");
        f.set_focusable(want.focusable);
        // The opposite of `focusable`, so every row tells the two bits apart.
        f.set_tab_stop(!want.focusable);
        f.set_arrow_focus(want.arrow_focus);
        f.set_key_filter(want.key_filter);
        f.set_blocks_below(want.blocks_below);
        let got = Fields {
            sense: f.sense(),
            disabled: f.is_disabled(),
            clip: f.clip_mode(),
            focusable: f.is_focusable(),
            arrow_focus: f.arrow_focus(),
            key_filter: f.key_filter(),
            blocks_below: f.blocks_below(),
        };
        assert_eq!(got, want);
        assert_eq!(f.is_tab_stop(), !want.focusable, "{want:?}: tab stop");
    }
}

#[test]
fn unconfigured_and_explicit_default_values_remain_distinct() {
    let inherited = Widget::leaf();
    assert_eq!(inherited.node.size, None);
    assert_eq!(inherited.node.min_size, None);
    assert_eq!(inherited.node.max_size, None);
    assert_eq!(inherited.node.padding, None);
    assert_eq!(inherited.node.margin, None);
    assert_eq!(inherited.node.clip, None);

    let explicit = Widget::leaf()
        .size(SizeSpec::default())
        .min_size(Size::ZERO)
        .max_size(Size::INF)
        .padding(Spacing::ZERO)
        .margin(Spacing::ZERO)
        .disabled(false)
        .focusable(false)
        .visibility(Visibility::Visible)
        .clip(ClipMode::None);
    assert_eq!(explicit.node.size, Some(SizeSpec::default()));
    assert_eq!(explicit.node.min_size, Some(Size::ZERO));
    assert_eq!(explicit.node.max_size, Some(Size::INF));
    assert_eq!(explicit.node.padding, Some(Spacing::ZERO));
    assert_eq!(explicit.node.margin, Some(Spacing::ZERO));
    assert_eq!(explicit.node.clip, Some(ClipMode::None));

    // Explicitly-set defaults record identically to unset fields.
    let cols = explicit.node.cols(WidgetId::from_hash("explicit-defaults"));
    assert_eq!(cols.attrs, NodeFlags::default());
    assert_eq!(cols.bounds, BoundsExtras::DEFAULT);
}

/// `set_mode` refines a node, never re-kinds it: a pending grid or placed widget takes only its own
/// definition, a resolved mode only a fresh payload of its own kind.
#[test]
fn set_mode_refines_a_node_and_never_rekinds_it() {
    let mut grid = Node::new(NodeMode::PendingGrid);
    panic_probe::assert_panics_with(
        "grid node recorded before its definition was installed",
        || LayoutCore::from_node(&grid),
    );
    let grid_id = GridDefId::from_idx(42);
    grid.set_mode(LayoutMode::Grid(grid_id));
    assert_eq!(grid.mode, NodeMode::Resolved(LayoutMode::Grid(grid_id)));

    let mut placed = Node::new(NodeMode::PendingPlacing);
    panic_probe::assert_panics_with("a placed widget was recorded with no `place_by`", || {
        LayoutCore::from_node(&placed)
    });
    let placing_id = PlacingId::from_idx(3);
    placed.set_mode(LayoutMode::Placed(placing_id));
    assert_eq!(
        placed.mode,
        NodeMode::Resolved(LayoutMode::Placed(placing_id))
    );

    let mut refined = Node::new(NodeMode::Resolved(LayoutMode::Scroll(ScrollAxes::VERTICAL)));
    refined.set_mode(LayoutMode::Scroll(ScrollAxes::BOTH));
    assert_eq!(
        refined.mode,
        NodeMode::Resolved(LayoutMode::Scroll(ScrollAxes::BOTH))
    );
    panic_probe::assert_panics_with("ZStack installed on a PendingGrid node", || {
        Node::new(NodeMode::PendingGrid).set_mode(LayoutMode::ZStack);
    });
    panic_probe::assert_panics_with("installed on a PendingPlacing node", || {
        Node::new(NodeMode::PendingPlacing).set_mode(LayoutMode::Grid(grid_id));
    });
    panic_probe::assert_panics_with("installed on a Resolved(Stack(Y)) node", || {
        Node::new(NodeMode::Resolved(LayoutMode::Stack(Axis::Y)))
            .set_mode(LayoutMode::Grid(grid_id));
    });

    let last_grid = GridDefId::from_idx(65_534);
    assert_eq!(last_grid.idx(), 65_534);
    panic_probe::assert_panics_with("index 65535 is past the index ceiling 65534", || {
        GridDefId::from_idx(65_535)
    });
}

/// `LayoutCore::from_node` packs the node's mode, alignment and visibility; the packing is tested
/// beside `PackedLayoutMeta`.
#[test]
fn layout_core_carries_mode_align_visibility() {
    use crate::primitives::layout::align::{Align, HAlign, VAlign};
    use crate::primitives::layout::visibility::Visibility;
    let mode = LayoutMode::Grid(GridDefId::from_idx(42));
    let align = Align::new(HAlign::Right, VAlign::Bottom);
    let mut node = Node::new(NodeMode::Resolved(mode));
    node.align = align;
    node.visibility = Visibility::Collapsed;
    let core = LayoutCore::from_node(&node);
    assert_eq!(LayoutMode::from(core.meta), mode);
    assert_eq!(core.meta.align(), align);
    assert_eq!(core.meta.visibility(), Visibility::Collapsed);
}

/// The theme fills in only where the caller stayed silent; an authored bound still faces its own
/// check.
#[test]
fn an_authored_value_wins_over_the_theme_default() {
    let mut node = Node::new(NodeMode::Resolved(LayoutMode::Leaf));
    node.set_padding(Spacing::all(3.0));
    node.fill_padding(Spacing::all(9.0));
    assert_eq!(node.padding, Some(Spacing::all(3.0)), "explicit wins");

    let mut untouched = Node::new(NodeMode::Resolved(LayoutMode::Leaf));
    untouched.fill_padding(Spacing::all(9.0));
    assert_eq!(untouched.padding, Some(Spacing::all(9.0)), "theme fills in");

    // Each gap lane fills in alone: an authored gap keeps its 3 beside a defaulted line gap of 9,
    // and an authored line gap keeps its 4 beside a defaulted gap of 8.
    let mut gaps = Node::new(NodeMode::Resolved(LayoutMode::Leaf));
    gaps.gaps.set_gap(3.0);
    gaps.fill_gap(7.0);
    gaps.fill_line_gap(9.0);
    assert_eq!(
        (gaps.gaps.gap(), gaps.gaps.line_gap()),
        (Some(3.0), Some(9.0))
    );
    let mut lines = Node::new(NodeMode::Resolved(LayoutMode::Leaf));
    lines.gaps.set_line_gap(4.0);
    lines.fill_line_gap(6.0);
    lines.fill_gap(8.0);
    assert_eq!(
        (lines.gaps.gap(), lines.gaps.line_gap()),
        (Some(8.0), Some(4.0))
    );
}

/// A themed default never contradicts the caller: a default min above an authored max is clamped
/// to it, a default max below an authored min is raised to it, per axis. Conflicting authored
/// bounds resolve as in CSS (min wins), and a NaN default still reaches the check.
#[test]
fn themed_bounds_yield_to_authored_ones() {
    let leaf = || Node::new(NodeMode::Resolved(LayoutMode::Leaf));

    // Modal: stock min width 280 under an authored max of 240.
    let mut node = leaf();
    node.set_max_size(Size::new(240.0, 400.0));
    node.fill_min_size(Size::new(280.0, 0.0));
    assert_eq!(node.min_size, Some(Size::new(240.0, 0.0)));

    // Tooltip: stock max 280×∞ under an authored min width of 300.
    let mut node = leaf();
    node.set_min_size(Size::new(300.0, 0.0));
    node.fill_max_size(Size::new(280.0, f32::INFINITY));
    assert_eq!(node.max_size, Some(Size::new(300.0, f32::INFINITY)));

    // A default inside the authored bound is taken as it is.
    let mut node = leaf();
    node.set_max_size(Size::new(500.0, 500.0));
    node.fill_min_size(Size::new(280.0, 10.0));
    assert_eq!(node.min_size, Some(Size::new(280.0, 10.0)));

    let mut node = leaf();
    node.set_max_size(Size::new(240.0, 400.0));
    node.set_min_size(Size::new(280.0, 0.0));
    assert_eq!(
        node.max_size,
        Some(Size::new(280.0, 400.0)),
        "the minimum wins"
    );

    panic_probe::assert_panics_with(domain::LENGTH_RULE, || {
        let mut node = leaf();
        node.set_max_size(Size::new(240.0, 400.0));
        node.fill_min_size(Size::new(f32::NAN, 0.0));
    });

    // A bad default panics where the caller set the field too, so a theme's error shows on the
    // first frame, not on the first widget that leaves the field to it.
    let set = || {
        let mut node = leaf();
        node.set_min_size(Size::new(1.0, 1.0));
        node.set_max_size(Size::new(9.0, 9.0));
        node.set_padding(Spacing::all(1.0));
        node.set_margin(Spacing::all(1.0));
        node.gaps.set_gap(1.0);
        node.gaps.set_line_gap(1.0);
        node
    };
    panic_probe::assert_panics_with(domain::LENGTH_RULE, || {
        set().fill_min_size(Size::new(-1.0, 0.0));
    });
    panic_probe::assert_panics_with(domain::EXTENT_RULE, || {
        set().fill_max_size(Size::new(f32::NAN, 0.0));
    });
    panic_probe::assert_panics_with(domain::LENGTH_RULE, || {
        set().fill_padding(Spacing::all(-1.0));
    });
    panic_probe::assert_panics_with(domain::LENGTH_LANE_RULE, || set().fill_gap(f32::NAN));
    panic_probe::assert_panics_with(domain::LENGTH_LANE_RULE, || set().fill_line_gap(f32::NAN));
}

/// A viewport that hugs an axis it pans fits its content on that axis alone, by itself and as the
/// body of a split, whose own size is the frame's.
#[test]
fn a_viewport_fits_its_content_where_it_hugs() {
    let hug = (Sizing::HUG, Sizing::HUG);
    let cases = [
        (hug, [true, true]),
        ((Sizing::HUG, Sizing::FILL), [true, false]),
        ((Sizing::fixed(10.0), Sizing::HUG), [false, true]),
        ((Sizing::FILL, Sizing::fixed(10.0)), [false, false]),
    ];
    for (size, fits) in cases {
        let viewport = || Widget::scroll_layers(BVec2::TRUE).size(size);
        let whole = viewport();
        let body = viewport().split_body(WidgetId::from_hash("body"));
        let mut framed = viewport();
        let _ = framed.split_frame(WidgetId::from_hash("frame"));
        for widget in [whole, body, framed] {
            let core = LayoutCore::from_node(&widget.node);
            let LayoutMode::Scroll(axes) = LayoutMode::from(core.meta) else {
                panic!("a viewport");
            };
            assert_eq!([Axis::X, Axis::Y].map(|axis| axes.contributes(axis)), fits);
        }
    }
}
