//! The dock tree's invariants: the six operations, the re-pack after each
//! structural change, the depth cap, what `validate` refuses, and pane geometry.

use crate::ui::recorder::Recorder;
use std::convert::Infallible;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::internals::panic_probe;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::text::interned_str::InternedStr;
use crate::theme::Theme;
use crate::theme::close_shown::CloseShown;
use crate::theme::color_scheme::ColorScheme;
use crate::ui;
use crate::ui::internals::Ui;
use crate::ui::overlay_close::OverlayClose;
use crate::ui::record_pass::RecordPass;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::dock::allowed_splits::AllowedSplits;
use crate::widgets::dock::dock_layout::DockLayout;
use crate::widgets::dock::dock_node::{DockNode, DockSplit, NodeIdx};
use crate::widgets::dock::dock_operation::{DockDrop, DockOperation};
use crate::widgets::dock::dock_path::DockPath;
use crate::widgets::dock::dock_state::{DockState, RATIO_MIN};
use crate::widgets::dock::dock_tabs::{DockTabMenu, DockTabs};
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::dock::error::DockError;
use crate::widgets::dock::pane_geometry::{DropTarget, PaneGeometry};
use crate::widgets::dock::split_side::SplitSide;
use crate::widgets::dock::tab_group::{TabGroup, TabGroupId};
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::scroll::Scroll;
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_strip::{TabOverflow, TabStrip};
use ron::ser;
use std::cell::Cell;
use std::mem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
enum Tab {
    Main,
    Preferences,
    Viewer(u32),
}

fn viewer(n: u32) -> Tab {
    Tab::Viewer(n)
}

fn dock() -> WidgetId {
    WidgetId::from_hash("test.dock")
}

/// One pane holding `Main`, plus `Preferences` and one viewer.
fn seeded() -> DockState<Tab> {
    let mut d = DockState::new(Tab::Main);
    let primary = d.primary().id;
    d.insert_into(Tab::Preferences, primary);
    d.insert_into(viewer(1), primary);
    d
}

#[derive(Debug)]
struct RootSplit<'a> {
    split: DockSplit,
    first: &'a DockNode<Tab>,
    second: &'a DockNode<Tab>,
}

fn root_split(d: &DockState<Tab>) -> RootSplit<'_> {
    let DockNode::Split(split) = d.node(DockState::<Tab>::ROOT) else {
        panic!("root is a split");
    };
    RootSplit {
        split: *split,
        first: d.node(split.first),
        second: d.node(split.second),
    }
}

fn group_of(d: &DockState<Tab>, id: TabGroupId) -> &TabGroup<Tab> {
    d.group(id).expect("group is live")
}

fn split_off(d: &mut DockState<Tab>, tab: Tab, group: TabGroupId, side: SplitSide) {
    d.apply(DockOperation::MoveTab {
        tab,
        to: DockDrop::Split {
            group,
            side,
            size: SplitSize::HALF,
        },
    });
}

#[test]
fn a_new_dock_is_a_single_pinned_group() {
    let d = DockState::new(Tab::Main);
    d.validate().unwrap();
    assert_eq!(d.groups().count(), 1);
    assert_eq!(d.primary().tabs, [Tab::Main]);
    assert_eq!(d.focused(), d.primary().id);
    assert_eq!(d.all_tabs().collect::<Vec<_>>(), [Tab::Main]);
    assert_eq!(d.pinned(), Tab::Main);
}

/// A refused close leaves the tree alone; an unopened tab resolves to nothing.
#[test]
fn close_is_dropped_for_the_pinned_tab_or_one_that_is_not_open() {
    let mut d = seeded();
    let before = d.clone();
    d.apply(DockOperation::CloseTab { tab: Tab::Main });
    d.apply(DockOperation::CloseTab { tab: viewer(99) });
    assert_eq!(d, before, "neither operation removed a tab");
}

/// An operation names its tab, not its slot, so a strip rearrangement between
/// building and applying it cannot redirect it.
#[test]
fn tab_ops_follow_their_tab_across_a_rearrangement() {
    let mut d = seeded();
    let primary = d.primary().id;
    assert_eq!(
        group_of(&d, primary).tabs,
        [Tab::Main, Tab::Preferences, viewer(1)]
    );

    // Built with the viewer at slot 2, applied after it slid to slot 1.
    let close_viewer = DockOperation::CloseTab { tab: viewer(1) };
    d.apply(DockOperation::CloseTab {
        tab: Tab::Preferences,
    });
    assert_eq!(group_of(&d, primary).tabs, [Tab::Main, viewer(1)]);

    d.apply(close_viewer);
    assert_eq!(
        group_of(&d, primary).tabs,
        [Tab::Main],
        "the operation closed the viewer, not whatever now occupies slot 2"
    );
}

/// Pointer-driven focus moves `focused` only, and a vanished group leaves it
/// alone rather than stranding a dead id.
#[test]
fn focus_moves_only_the_focused_group() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let fresh = d.focused();
    assert_ne!(fresh, primary, "the new pane took focus");
    let actives: Vec<Tab> = d.active_tabs().collect();

    d.apply(DockOperation::FocusGroup { group: primary });
    d.validate().unwrap();
    assert_eq!(d.focused(), primary);
    assert_eq!(
        d.active_tabs().collect::<Vec<_>>(),
        actives,
        "focus alone moved — no pane switched tabs"
    );

    d.apply(DockOperation::FocusGroup { group: primary });
    assert_eq!(d.focused(), primary, "re-focusing the same pane is inert");

    let gone = d.absent_group();
    d.apply(DockOperation::FocusGroup { group: gone });
    assert_eq!(
        d.focused(),
        primary,
        "a group that is gone leaves focus where it was"
    );
    d.validate().unwrap();
}

/// `OpenTab` lands the tab in the focused group only when not already open;
/// otherwise it focuses the pane holding it.
#[test]
fn open_tab_reuses_an_existing_tab_and_focuses_its_pane() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let fresh = d.focused();

    d.apply(DockOperation::FocusGroup { group: primary });
    d.apply(DockOperation::OpenTab { tab: viewer(1) });
    assert_eq!(
        d.all_tabs().collect::<Vec<_>>(),
        [Tab::Main, Tab::Preferences, viewer(1)],
        "no duplicate tab was inserted into the focused group"
    );
    assert_eq!(d.focused(), fresh, "focus followed the tab to its pane");
    assert_eq!(group_of(&d, fresh).active_tab(), viewer(1));

    d.apply(DockOperation::OpenTab { tab: viewer(2) });
    assert_eq!(
        group_of(&d, fresh).tabs,
        [viewer(1), viewer(2)],
        "the new tab joined the focused pane"
    );
    assert_eq!(group_of(&d, fresh).active_tab(), viewer(2));
    d.validate().unwrap();
}

#[test]
fn split_move_and_collapse_roundtrip() {
    let mut d = seeded();
    let primary = d.primary().id;

    // A split along x, primary first, new single-tab group second and focused;
    // pre-order `[split, primary, new]`.
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    d.validate().unwrap();
    let root = root_split(&d);
    assert_eq!(root.split.axis, Axis::X);
    assert_eq!(root.split.size(), SplitSize::HALF);
    let DockNode::Group(first) = root.first else {
        panic!("primary stays first for a Right split");
    };
    assert_eq!(first.id, primary);
    assert_eq!(first.tabs, [Tab::Main, Tab::Preferences]);
    let DockNode::Group(second) = root.second else {
        panic!("the new pane is a group");
    };
    assert_eq!(second.tabs, [viewer(1)]);
    assert_eq!(d.focused(), second.id, "the new pane takes focus");

    d.apply(DockOperation::MoveTab {
        tab: viewer(1),
        to: DockDrop::Join {
            group: primary,
            idx: 1,
        },
    });
    d.validate().unwrap();
    assert!(
        matches!(d.node(DockState::<Tab>::ROOT), DockNode::Group(_)),
        "the split collapsed"
    );
    assert_eq!(
        d.primary().tabs,
        [Tab::Main, viewer(1), Tab::Preferences],
        "the tab was re-inserted at the requested index"
    );
    assert_eq!(d.primary().active, 1, "the moved tab becomes active");
    assert_eq!(d.focused(), primary, "focus follows the destination");
}

#[test]
fn each_side_splits_along_its_axis_with_the_new_pane_on_its_half() {
    for (side, axis, new_first) in [
        (SplitSide::Left, Axis::X, true),
        (SplitSide::Right, Axis::X, false),
        (SplitSide::Top, Axis::Y, true),
        (SplitSide::Bottom, Axis::Y, false),
    ] {
        let mut d = seeded();
        let primary = d.primary().id;
        split_off(&mut d, viewer(1), primary, side);
        d.validate().unwrap();
        let root = root_split(&d);
        assert_eq!(root.split.axis, axis, "{side:?}");
        let (DockNode::Group(first), DockNode::Group(second)) = (root.first, root.second) else {
            panic!("{side:?}: both children are groups");
        };
        let (fresh, kept) = if new_first {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(fresh.tabs, [viewer(1)], "{side:?}: the new pane's half");
        assert_eq!(kept.id, primary, "{side:?}: the primary keeps the other");
    }
}

#[test]
fn degenerate_and_forbidden_moves_change_nothing() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let lone = d.focused();
    let before = d.clone();

    // A lone tab split off its own group would re-create the same shape.
    split_off(&mut d, viewer(1), lone, SplitSide::Bottom);
    assert_eq!(d, before, "a lone-tab self-split is a no-op");

    let gone = d.absent_group();
    d.apply(DockOperation::MoveTab {
        tab: Tab::Preferences,
        to: DockDrop::Join {
            group: gone,
            idx: 0,
        },
    });
    assert_eq!(d, before, "an unknown drop target is ignored");
}

#[test]
fn closing_the_last_tab_collapses_and_refocuses() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Bottom);
    d.apply(DockOperation::CloseTab { tab: viewer(1) });
    d.validate().unwrap();
    assert!(
        matches!(d.node(DockState::<Tab>::ROOT), DockNode::Group(_)),
        "the emptied pane collapsed"
    );
    assert_eq!(
        d.focused(),
        primary,
        "a dangling focus falls back to the primary group"
    );
}

/// A strip is addressed by index and read by identity, so removing a tab keeps
/// the pane on the tab it showed; only removing that tab picks the neighbor
/// that took its slot.
///
/// Fixture: `[Main, Preferences, v1, v2]` showing v1 at slot 2. Dropping Preferences
/// slides v1 down; a held index would wrongly show v2.
#[test]
fn a_close_and_a_filter_keep_the_pane_on_its_own_tab() {
    let showing_v1 = || {
        let mut d = seeded();
        let primary = d.primary().id;
        d.insert_into(viewer(2), primary);
        d.apply(DockOperation::ActivateTab { tab: viewer(1) });
        assert_eq!(
            d.primary().tabs,
            [Tab::Main, Tab::Preferences, viewer(1), viewer(2)]
        );
        assert_eq!(d.primary().active_tab(), viewer(1));
        d
    };

    let mut d = showing_v1();
    d.apply(DockOperation::CloseTab {
        tab: Tab::Preferences,
    });
    d.validate().unwrap();
    assert_eq!(d.primary().tabs, [Tab::Main, viewer(1), viewer(2)]);
    assert_eq!(
        d.primary().active_tab(),
        viewer(1),
        "a close ahead of the shown tab must not switch it",
    );

    let mut d = showing_v1();
    d.apply(DockOperation::CloseTab { tab: viewer(2) });
    d.validate().unwrap();
    assert_eq!(
        d.primary().active_tab(),
        viewer(1),
        "and a close behind it moves nothing at all",
    );

    let mut d = showing_v1();
    d.apply(DockOperation::CloseTab { tab: viewer(1) });
    d.validate().unwrap();
    assert_eq!(
        d.primary().active_tab(),
        viewer(2),
        "closing the shown tab falls to the one that took its slot",
    );

    // The last slot's neighbor is behind it.
    let mut d = showing_v1();
    d.apply(DockOperation::ActivateTab { tab: viewer(2) });
    d.apply(DockOperation::CloseTab { tab: viewer(2) });
    d.validate().unwrap();
    assert_eq!(d.primary().active_tab(), viewer(1));

    // A filter removes by the same rule.
    let mut d = showing_v1();
    d.retain_tabs(|tab| tab != Tab::Preferences);
    d.validate().unwrap();
    assert_eq!(d.primary().tabs, [Tab::Main, viewer(1), viewer(2)]);
    assert_eq!(
        d.primary().active_tab(),
        viewer(1),
        "a filter ahead of the shown tab must not switch it either",
    );
}

/// The pinned tab is never offered to a filter: filtering everything leaves
/// the one pinned tab, not a state `validate` rejects.
#[test]
fn retain_tabs_never_drops_the_pinned_tab() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    assert_eq!(d.groups().count(), 2, "premise: two panes to empty");

    d.retain_tabs(|_| false);
    d.validate().unwrap();
    assert_eq!(d.primary().tabs, [Tab::Main]);
    assert_eq!(d.primary().active_tab(), Tab::Main);
    assert_eq!(d.groups().count(), 1, "the emptied pane collapsed away");
}

#[test]
fn a_same_group_reorder_uses_pre_move_indices() {
    // Strip `[Main, Preferences, v1, v2]`; indices are slots in that strip, as
    // drop-zone arithmetic computes them.
    let reordered = |from: Tab, idx: usize| {
        let mut d = seeded();
        let primary = d.primary().id;
        d.insert_into(viewer(2), primary);
        d.apply(DockOperation::MoveTab {
            tab: from,
            to: DockDrop::Join {
                group: primary,
                idx,
            },
        });
        d.validate().unwrap();
        d.primary().tabs.clone()
    };

    // Rightward: "Preferences before v2" (slot 3) must not overshoot after Preferences leaves.
    assert_eq!(
        reordered(Tab::Preferences, 3),
        [Tab::Main, viewer(1), Tab::Preferences, viewer(2)]
    );
    // Leftward needs no compensation: "v2 before Preferences" (slot 1).
    assert_eq!(
        reordered(viewer(2), 1),
        [Tab::Main, viewer(2), Tab::Preferences, viewer(1)]
    );
    assert_eq!(
        reordered(Tab::Preferences, 99),
        [Tab::Main, viewer(1), viewer(2), Tab::Preferences]
    );
}

#[test]
fn dock_path_packs_distinct_addresses() {
    // The sentinel bit keeps `[first]` (0b10), `[second]` (0b11),
    // `[first, first]` (0b100) and the root (0b1) distinct.
    let paths = [
        DockPath::ROOT,
        DockPath::ROOT.first(),
        DockPath::ROOT.second(),
        DockPath::ROOT.first().first(),
        DockPath::ROOT.first().second(),
        DockPath::ROOT.second().first(),
        DockPath::ROOT.second().second(),
    ];
    for (i, a) in paths.iter().enumerate() {
        for b in &paths[i + 1..] {
            assert_ne!(a, b, "packed paths must not alias");
        }
    }
    assert_eq!(
        DockPath::ROOT.second().first().dirs().collect::<Vec<_>>(),
        [SplitHalf::Second, SplitHalf::First],
        "turns replay in root-to-leaf order"
    );
    assert_eq!(DockPath::ROOT.dirs().count(), 0);
    assert_eq!(DockPath::default(), DockPath::ROOT);
}

/// A size lands on the split at its path: a ratio clamped, centered when not finite; pixels as
/// they are, and none that are not a finite length. A path landing on a group or walking past a
/// leaf changes nothing.
#[test]
fn set_size_admits_a_split_size_and_survives_stale_paths() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let set = |d: &mut DockState<Tab>, split: DockPath, size: SplitSize| {
        d.apply(DockOperation::SetSize { split, size });
    };

    set(&mut d, DockPath::ROOT, SplitSize::Ratio(0.7));
    assert_eq!(root_split(&d).split.size(), SplitSize::Ratio(0.7));
    set(&mut d, DockPath::ROOT, SplitSize::Ratio(0.01));
    assert_eq!(
        root_split(&d).split.size(),
        SplitSize::Ratio(RATIO_MIN),
        "the ratio clamps to the floor"
    );
    // A non-finite ratio centers the split rather than landing NaN.
    for ratio in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        set(&mut d, DockPath::ROOT, SplitSize::Ratio(ratio));
        assert_eq!(root_split(&d).split.size(), SplitSize::HALF, "{ratio}");
        d.validate().unwrap();
    }

    let sidebar = SplitSize::Fixed {
        half: SplitHalf::Second,
        px: 450.0,
    };
    set(&mut d, DockPath::ROOT, sidebar);
    assert_eq!(root_split(&d).split.size(), sidebar, "pixels have no clamp");
    for px in [f32::NAN, f32::INFINITY, -1.0] {
        set(
            &mut d,
            DockPath::ROOT,
            SplitSize::Fixed {
                half: SplitHalf::First,
                px,
            },
        );
        assert_eq!(root_split(&d).split.size(), sidebar, "{px} is no length");
    }

    set(&mut d, DockPath::ROOT.first(), SplitSize::HALF);
    set(&mut d, DockPath::ROOT.first().second(), SplitSize::HALF);
    d.validate().unwrap();
    assert_eq!(
        root_split(&d).split.size(),
        sidebar,
        "stale paths change nothing"
    );
}

/// A split made fixed keeps its pane's size where it is made, below the root as at it, and a size
/// a split cannot hold opens it at half: a sidebar split off a pane that is itself one side of a
/// split holds `Fixed { Second, 450 }` at the path `ROOT.first()`.
#[test]
fn a_split_is_sized_where_it_is_made_at_any_depth() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let sidebar = SplitSize::Fixed {
        half: SplitHalf::Second,
        px: 450.0,
    };
    d.apply(DockOperation::MoveTab {
        tab: Tab::Preferences,
        to: DockDrop::Split {
            group: primary,
            side: SplitSide::Right,
            size: sidebar,
        },
    });
    d.validate().unwrap();
    let DockNode::Split(inner) = d.node(NodeIdx(1)) else {
        panic!("the root's first child is the new split");
    };
    assert_eq!(inner.size(), sidebar);
    assert_eq!(
        root_split(&d).split.size(),
        SplitSize::HALF,
        "the root kept its half"
    );

    let refused = SplitSize::Fixed {
        half: SplitHalf::First,
        px: f32::NAN,
    };
    d.apply(DockOperation::MoveTab {
        tab: viewer(1),
        to: DockDrop::Split {
            group: primary,
            side: SplitSide::Bottom,
            size: refused,
        },
    });
    d.validate().unwrap();
    let held: Vec<SplitSize> = d
        .layout()
        .nodes
        .iter()
        .filter_map(|node| match node {
            DockNode::Split(split) => Some(split.size()),
            DockNode::Group(_) => None,
        })
        .collect();
    assert!(held.contains(&SplitSize::HALF), "{held:?}");
    assert!(!held.contains(&refused), "{held:?}");
}

#[test]
fn split_depth_is_capped_without_losing_the_tab() {
    let mut d = seeded();
    let primary = d.primary().id;
    for n in 2..=5 {
        d.insert_into(viewer(n), primary);
    }

    // Each split nests one level deeper, up to the default cap of four.
    let mut target = primary;
    for n in 1..=4 {
        assert!(d.can_split(target), "depth {} is under the cap", n - 1);
        split_off(&mut d, viewer(n), target, SplitSide::Right);
        target = d.focused();
    }
    d.validate().unwrap();
    assert_eq!(d.groups().count(), 5);
    assert!(!d.can_split(target), "the chain reached the cap");
    assert!(
        !d.can_split(TabGroupId(u64::MAX)),
        "a group the state does not hold"
    );

    // The fifth split exceeds the cap: refused, tree untouched.
    let before = d.clone();
    split_off(&mut d, viewer(5), target, SplitSide::Bottom);
    assert_eq!(d, before, "an over-deep split is a no-op");
    assert!(
        d.primary().tabs.contains(&viewer(5)),
        "the refused split must not lose the tab"
    );
}

/// A drop is judged in the tree the tab's leaving makes: at a cap of 1, a lone viewer beside the
/// main pane moves under it, as its pane goes and the split over it. The preferences beside the
/// viewer keep their pane, so a split of the main one would be the second level.
#[test]
fn a_lone_tab_turns_its_split_at_the_cap() {
    let mut d = seeded().with_max_depth(1);
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    assert_eq!(root_split(&d).split.axis, Axis::X, "premise");
    let mut kept = d.clone();
    let right = d.focused();
    kept.insert_into(viewer(2), right);
    let before = kept.clone();
    split_off(&mut kept, viewer(1), primary, SplitSide::Bottom);
    assert_eq!(kept, before, "a pane that stays keeps its split");

    split_off(&mut d, viewer(1), primary, SplitSide::Bottom);
    d.validate().unwrap();
    let RootSplit {
        split,
        first,
        second,
    } = root_split(&d);
    assert_eq!(split.axis, Axis::Y);
    let tabs = |node: &DockNode<Tab>| match node {
        DockNode::Group(group) => group.tabs.clone(),
        DockNode::Split(_) => panic!("one split"),
    };
    assert_eq!(tabs(first), [Tab::Main, Tab::Preferences]);
    assert_eq!(tabs(second), [viewer(1)]);
    assert!(!d.can_split(primary), "the cap still holds for a new pane");

    // The view offers a drag that drop, and makes it.
    let mut d = seeded().with_max_depth(1);
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let lone = d.focused();
    let mut shown = Labels;
    let mut h = Harness::mono(UVec2::new(400, 400));
    let mut frames = |h: &mut Harness, d: &mut DockState<Tab>| {
        h.prime(2, |ui| {
            DockView::new(dock(), d).show(ui, &mut shown);
        });
    };
    frames(&mut h, &mut d);
    let chip = TabStrip::chip_id(lone.strip_id(dock()), TabKey::of(viewer(1)));
    h.press(chip, PointerButton::Left);
    frames(&mut h, &mut d);
    let main = h.rect(primary.content_id(dock())).unwrap();
    h.drag_to(Vec2::new(main.center().x, main.max().y - 4.0));
    frames(&mut h, &mut d);
    assert!(h.rect(dock().with("preview")).is_some(), "the wash");
    h.release(PointerButton::Left);
    frames(&mut h, &mut d);
    let made = root_split(&d);
    assert_eq!(made.split.axis, Axis::Y);
    assert_eq!(tabs(made.first), [Tab::Main, Tab::Preferences]);
    assert_eq!(tabs(made.second), [viewer(1)]);
}

/// A lower cap refuses sooner, in the model as well as the widget, or a drag
/// would offer a drop `apply` then dropped. The split directions are the view's alone, which
/// `PaneGeometry::classify` holds to.
#[test]
fn a_lower_cap_refuses_sooner() {
    let mut d = DockState::new(Tab::Main).with_max_depth(1);
    let primary = d.primary().id;
    d.insert_into(Tab::Preferences, primary);
    d.insert_into(viewer(1), primary);
    split_off(&mut d, Tab::Preferences, primary, SplitSide::Right);
    let target = d.focused();
    let before = d.clone();
    split_off(&mut d, viewer(1), target, SplitSide::Right);
    assert_eq!(d, before, "depth 1 refuses the second level");
}

#[test]
fn retain_prunes_across_groups_and_collapses() {
    let mut d = seeded();
    let primary = d.primary().id;
    d.insert_into(viewer(2), primary);
    split_off(&mut d, viewer(2), primary, SplitSide::Right);

    d.retain_tabs(|t| t != viewer(2));
    d.validate().unwrap();
    assert!(matches!(d.node(DockState::<Tab>::ROOT), DockNode::Group(_)));
    assert_eq!(
        d.all_tabs().collect::<Vec<_>>(),
        [Tab::Main, Tab::Preferences, viewer(1)]
    );
}

#[test]
fn nested_splits_stay_canonical() {
    let mut d = seeded();
    let primary = d.primary().id;
    d.insert_into(viewer(2), primary);
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let right = d.focused();
    split_off(&mut d, viewer(2), right, SplitSide::Bottom);
    d.validate().unwrap();
    assert_eq!(d.groups().count(), 3);
    assert_eq!(
        d.all_tabs().collect::<Vec<_>>(),
        [Tab::Main, Tab::Preferences, viewer(1), viewer(2)],
        "pane order is left to right, top to bottom"
    );

    d.apply(DockOperation::MoveTab {
        tab: viewer(2),
        to: DockDrop::Join {
            group: primary,
            idx: 99,
        },
    });
    d.validate().unwrap();
    assert_eq!(d.groups().count(), 2);
    let DockNode::Group(second) = root_split(&d).second else {
        panic!("the inner split dissolved into the surviving group");
    };
    assert_eq!(second.tabs, [viewer(1)]);
    assert_eq!(
        d.primary().tabs,
        [Tab::Main, Tab::Preferences, viewer(2)],
        "the clamped index appended the tab"
    );
}

/// A layout round-trips through RON, a ratio split and a fixed one each as written.
#[test]
fn serde_roundtrips_through_ron() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Bottom);
    d.apply(DockOperation::MoveTab {
        tab: Tab::Preferences,
        to: DockDrop::Split {
            group: primary,
            side: SplitSide::Right,
            size: SplitSize::Fixed {
                half: SplitHalf::Second,
                px: 450.0,
            },
        },
    });
    let text = ser::to_string(d.layout()).expect("serialize");
    assert!(text.contains("size:Ratio(0.5)"), "{text}");
    assert!(text.contains("size:Fixed(half:Second,px:450.0)"), "{text}");
    let layout: DockLayout<Tab> = ron::from_str(&text).expect("deserialize");
    assert_eq!(DockState::load(layout, Tab::Main), Ok(d));

    let stray = text.replace("px:450.0", "px:450.0,extra:1");
    let error = ron::from_str::<DockLayout<Tab>>(&stray).expect_err("a field no size has");
    assert!(error.to_string().contains("extra"), "{error}");
}

/// A saved layout that breaks an invariant fails to load with that error.
#[test]
fn loading_rejects_each_corruption() {
    type Corrupt = fn(&mut DockLayout<Tab>);

    // Base: `[split, primary(Main, Preferences), viewer-pane(v1)]`, its layout corrupted one
    // invariant at a time, saved and read back.
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    d.validate().unwrap();
    let base = d.layout().clone();
    let pane = d.focused();
    let absent = d.absent_group();

    let cases: [(&str, Corrupt, DockError<Tab>); 14] = [
        (
            "duplicate group id",
            |layout| {
                let pid = layout.focused;
                for n in &mut layout.nodes {
                    if let DockNode::Group(g) = n {
                        g.id = pid;
                    }
                }
            },
            DockError::DuplicateGroup { group: pane },
        ),
        (
            "dangling focused",
            |layout| layout.focused = TabGroupId(layout.next_group + 1000),
            DockError::MissingFocusedGroup { group: absent },
        ),
        (
            "active out of range",
            |layout| {
                let DockNode::Group(g) = &mut layout.nodes[1] else {
                    panic!("slot 1 is the primary group");
                };
                g.active = g.tabs.len();
            },
            DockError::ActiveTabOutOfRange { group: primary },
        ),
        (
            "ratio out of bounds",
            |layout| {
                let DockNode::Split(s) = &mut layout.nodes[0] else {
                    panic!("the root is a split");
                };
                s.size = SplitSize::Ratio(0.95);
            },
            DockError::SplitSize {
                size: SplitSize::Ratio(0.95),
            },
        ),
        (
            "pixels not a length",
            |layout| {
                let DockNode::Split(s) = &mut layout.nodes[0] else {
                    panic!("the root is a split");
                };
                s.size = SplitSize::Fixed {
                    half: SplitHalf::First,
                    px: -1.0,
                };
            },
            DockError::SplitSize {
                size: SplitSize::Fixed {
                    half: SplitHalf::First,
                    px: -1.0,
                },
            },
        ),
        (
            // The next split would mint an id a group already holds.
            "group counter repeats a live id",
            |layout| layout.next_group = 0,
            DockError::GroupAllocator { next_group: 0 },
        ),
        (
            "group counter has nowhere left to count",
            |layout| layout.next_group = u64::MAX / 2,
            DockError::GroupAllocator {
                next_group: u64::MAX / 2,
            },
        ),
        (
            "children out of pre-order",
            |layout| {
                let DockNode::Split(s) = &mut layout.nodes[0] else {
                    panic!("the root is a split");
                };
                mem::swap(&mut s.first, &mut s.second);
            },
            DockError::NonCanonical,
        ),
        (
            "child index past the end",
            |layout| layout.nodes.truncate(2),
            DockError::NodeOutOfRange { idx: 2 },
        ),
        (
            "both children one slot",
            |layout| {
                let DockNode::Split(s) = &mut layout.nodes[0] else {
                    panic!("the root is a split");
                };
                *s = DockSplit {
                    first: NodeIdx(1),
                    second: NodeIdx(1),
                    ..*s
                };
            },
            DockError::NonCanonical,
        ),
        (
            "a slot past the tree",
            |layout| {
                let spare = layout.nodes[1].clone();
                layout.nodes = vec![spare.clone(), spare];
            },
            DockError::UnreachableSlots,
        ),
        (
            "empty group",
            |layout| {
                let DockNode::Group(g) = &mut layout.nodes[2] else {
                    panic!("slot 2 is the split-off viewer pane");
                };
                g.tabs.clear();
            },
            DockError::EmptyGroup { group: pane },
        ),
        (
            "no pinned tab anywhere",
            |layout| {
                let DockNode::Group(g) = &mut layout.nodes[1] else {
                    panic!("slot 1 is the primary group");
                };
                g.tabs.retain(|t| *t != Tab::Main);
                g.active = 0;
            },
            DockError::MissingPinnedTab,
        ),
        (
            "a tab in two groups",
            |layout| {
                let DockNode::Group(g) = &mut layout.nodes[1] else {
                    panic!("slot 1 is the primary group");
                };
                g.tabs.push(viewer(1));
            },
            DockError::DuplicateTab { tab: viewer(1) },
        ),
    ];
    for (name, corrupt, expected) in cases {
        let mut layout = base.clone();
        corrupt(&mut layout);
        assert_eq!(load_err(&layout), expected, "{name}");
    }
}

/// What a saved and reread `layout` fails to load with.
fn load_err(layout: &DockLayout<Tab>) -> DockError<Tab> {
    let text = ser::to_string(layout).expect("a corrupt tree still serializes");
    let layout: DockLayout<Tab> = ron::from_str(&text).expect("a corrupt tree still parses");
    DockState::load(layout, Tab::Main).expect_err("a corrupt layout must not load")
}

/// Pure rectangle arithmetic, checked against hand-computed geometry.
///
/// The pane is `(0, 0)` to `(400, 300)` with a 30 px strip on top, so the
/// content is `(0, 30)` to `(400, 300)`. At `edge_fraction = 0.25` the join
/// box is `(100, 97.5)` to `(300, 232.5)`.
#[test]
fn a_drop_classifies_into_strip_slots_join_and_wedges() {
    let group = TabGroupId(7);
    let geometry = |can_split, allowed, edge_fraction| PaneGeometry {
        group,
        pane: Rect::new(0.0, 0.0, 400.0, 300.0),
        strip: Rect::new(0.0, 0.0, 400.0, 30.0),
        strip_slot: 1,
        tabs: 2,
        can_split,
        allowed,
        edge_fraction,
    };
    let classify = |p: Vec2| geometry(true, AllowedSplits::ALL, 0.25).classify(p);

    // Over the strip, the strip's own slot; it marks the caret, so nothing washes.
    let hit = classify(Vec2::new(50.0, 15.0));
    assert_eq!(hit, DropTarget::Slot { group, idx: 1 });
    assert_eq!(hit.caret_in(group), Some(1));
    assert_eq!(
        hit.caret_in(TabGroupId(8)),
        None,
        "another strip shows no caret"
    );

    // The inner box appends to the strip and washes the whole content rect.
    let content = Rect::new(0.0, 30.0, 400.0, 270.0);
    let hit = classify(Vec2::new(200.0, 165.0));
    assert_eq!(
        hit,
        DropTarget::Region {
            drop: DockDrop::Join { group, idx: 2 },
            wash: content,
        }
    );
    assert_eq!(hit.caret_in(group), None);

    // Near the left edge, normalized distance picks Left over Top.
    let left = DropTarget::Region {
        drop: DockDrop::Split {
            group,
            side: SplitSide::Left,
            size: SplitSize::HALF,
        },
        wash: Rect::new(0.0, 30.0, 200.0, 270.0),
    };
    assert_eq!(classify(Vec2::new(20.0, 60.0)), left);

    // The reach is the dock's policy: (90, 165) is 90 / 400 = 0.225 in from the left,
    // inside a 0.25 wedge and outside a 0.2 one.
    let p = Vec2::new(90.0, 165.0);
    assert_eq!(classify(p).drop(), left.drop());
    let narrow = geometry(true, AllowedSplits::ALL, 0.2).classify(p);
    assert_eq!(narrow.drop(), DockDrop::Join { group, idx: 2 });

    // At the cap, or where the policy forbids the nearest edge, wedges join.
    let at = Vec2::new(20.0, 60.0);
    let capped = geometry(false, AllowedSplits::ALL, 0.25).classify(at);
    assert_eq!(capped.drop(), DockDrop::Join { group, idx: 2 });
    let col_only = geometry(true, AllowedSplits::COL, 0.25).classify(at);
    assert_eq!(
        col_only.drop(),
        DockDrop::Split {
            group,
            side: SplitSide::Top,
            size: SplitSize::HALF,
        },
        "the nearest *offered* edge wins when Left is refused"
    );
    let none = geometry(true, AllowedSplits::NONE, 0.25).classify(at);
    assert_eq!(none.drop(), DockDrop::Join { group, idx: 2 });

    // A refused edge gives its wedge to the join, not to an edge out of reach: (20, 165) is halfway
    // down, 0.5 of the height from the top and from the bottom.
    let beside = geometry(true, AllowedSplits::COL, 0.25).classify(Vec2::new(20.0, 165.0));
    assert_eq!(beside.drop(), DockDrop::Join { group, idx: 2 });
}

#[derive(Debug, Default)]
struct Labels;

/// [`Labels`], with no tab draggable.
#[derive(Debug)]
struct Fixed;

impl DockTabs for Fixed {
    type Tab = Tab;

    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, size: Option<Size>) {
        Labels.body(ui, tab, size);
    }

    fn draggable(&mut self, _tab: Tab) -> bool {
        false
    }
}

impl DockTabs for Labels {
    type Tab = Tab;

    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        ui.intern(match tab {
            Tab::Main => "main",
            Tab::Preferences => "prefs",
            Tab::Viewer(_) => "viewer",
        })
    }

    fn body(&mut self, ui: &mut Ui, _tab: Tab, _size: Option<Size>) {
        Panel::vstack()
            .id_salt("body")
            .size(SizeSpec::FILL)
            .show(ui, |_| {});
    }
}

const SURFACE: UVec2 = UVec2::new(600, 400);

/// Two panes tile the surface: each gets half the width, its strip along its
/// top edge, and every chip lands inside its own strip.
#[test]
fn a_split_dock_tiles_its_panes_and_strips() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let right = d.focused();

    let mut h = Harness::mono(SURFACE);
    let mut tabs = Labels;
    h.prime(3, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });

    let left_pane = h
        .rect(primary.pane_id(dock()))
        .expect("the left pane arranged");
    let right_pane = h
        .rect(right.pane_id(dock()))
        .expect("the right pane arranged");
    // 0.5 halves the 600 px less the splitter's 1 px rule; full height each.
    assert_eq!(left_pane, Rect::new(0.0, 0.0, 299.5, 400.0));
    assert_eq!(right_pane, Rect::new(300.5, 0.0, 299.5, 400.0));

    // One 36 px chip row (the 19.2 px line's 20 px block, 8 px padding each side) under 4 px of top
    // padding; content takes the rest.
    for (group, pane) in [(primary, left_pane), (right, right_pane)] {
        let strip = h.rect(group.strip_id(dock())).expect("the strip arranged");
        assert_eq!(
            strip,
            Rect {
                size: Size::new(pane.size.w, 40.0),
                ..pane
            }
        );
        let content = h.layout_rect(group.content_id(dock())).unwrap();
        assert_eq!(
            content,
            Rect::new(
                pane.min.x,
                strip.max().y,
                pane.size.w,
                pane.size.h - strip.size.h
            ),
        );
    }

    // Chip ids are the strip's, keyed on the tab, as the navigation scan polls.
    let chip = TabStrip::chip_id(primary.strip_id(dock()), TabKey::of(Tab::Preferences));
    let chip_rect = h.rect(chip).expect("the Preferences chip arranged");
    let strip = h
        .rect(primary.strip_id(dock()))
        .expect("the strip arranged");
    // The Preferences chip sits below the 4 px padding, down to the strip's bottom. A chip is 12 px
    // of padding, its mono label at 8 px a char, an 8 px gap, the 16 px close and a 4 px trailing
    // inset. The pinned chip before it has no close button, and 12 + 32 + 12 is under the 64 px a
    // chip takes at least, so Preferences starts at 8 + 64 + 4 = 76 and is 12 + 40 + 8 + 16 + 4 = 80
    // px wide.
    assert_eq!(chip_rect, Rect::new(76.0, 4.0, 80.0, strip.size.h - 4.0));
}

/// A tab that notes the size each record hands its body.
#[derive(Debug, Default)]
struct Sizes(Vec<Option<Size>>);

impl DockTabs for Sizes {
    type Tab = Tab;

    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, size: Option<Size>) {
        self.0.push(size);
        Labels.body(ui, tab, size);
    }
}

/// A body draws from the size its pane has in the same frame: the frame that opens the dock and each
/// that resizes it records again with the new one, and a still one records once. The pane is the
/// surface less the 40 px strip; one with no room, a surface as low as the strip, has no size, and
/// asks for no more records than another.
#[test]
fn a_body_gets_the_size_its_pane_has_in_that_frame() {
    let mut d = DockState::new(Tab::Main);
    let mut h = Harness::mono(SURFACE);
    let mut handed = |h: &mut Harness| {
        let mut tabs = Sizes::default();
        let report = h.step(|ui| {
            DockView::new(dock(), &mut d).show(ui, &mut tabs);
        });
        assert!(!report.repaint_requested);
        tabs.0
    };
    let mut held = None;
    for (surface, size) in [
        (SURFACE, Some(Size::new(600.0, 360.0))),
        (UVec2::new(400, 300), Some(Size::new(400.0, 260.0))),
        (UVec2::new(400, 40), None),
        (UVec2::new(500, 300), Some(Size::new(500.0, 260.0))),
    ] {
        h.resize(surface);
        assert_eq!(handed(&mut h), [held, size], "{surface}");
        assert_eq!(handed(&mut h), [size], "{surface}, still");
        held = size;
    }
}

/// A divider dragged past the split clamp stops at it, so the release keeps what the drag drew:
/// the left pane holds `RATIO_MIN` of the 599 px free span on every frame.
#[test]
fn an_over_dragged_divider_keeps_its_width_through_the_release() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let mut h = Harness::mono(SURFACE);
    let mut tabs = Labels;
    let mut run = |h: &mut Harness, d: &mut DockState<Tab>| {
        h.frame(|ui| {
            DockView::new(dock(), d).show(ui, &mut tabs);
        });
        h.layout_rect(primary.pane_id(dock())).unwrap().size.w
    };
    for _ in 0..3 {
        run(&mut h, &mut d);
    }
    h.press(
        DockPath::ROOT.splitter_id(dock()).with("divider"),
        PointerButton::Left,
    );
    run(&mut h, &mut d);
    h.drag_to(Vec2::new(5.0, 200.0));
    let mut widths = vec![run(&mut h, &mut d), run(&mut h, &mut d)];
    h.release(PointerButton::Left);
    widths.extend([run(&mut h, &mut d), run(&mut h, &mut d)]);

    let floor = RATIO_MIN * 599.0;
    assert!(
        (widths[0] - floor).abs() < 1e-3,
        "the drag stops at the clamp: {widths:?}, within an f32 rounding of the Fill split",
    );
    assert!(
        widths.iter().all(|w| *w == widths[0]),
        "no frame moves the divider: {widths:?}",
    );
    assert_eq!(root_split(&d).split.size(), SplitSize::Ratio(RATIO_MIN));
}

/// A pane closed under a held divider hands the split's place, and so its splitter's id, to the
/// split beside it, which keeps its own size: neither the drag nor the size it owed is that one's.
#[test]
fn a_drag_does_not_pass_to_the_split_that_takes_its_place() {
    let mut d = seeded();
    let primary = d.primary().id;
    d.insert_into(viewer(2), primary);
    split_off(&mut d, viewer(1), primary, SplitSide::Left);
    d.apply(DockOperation::MoveTab {
        tab: viewer(2),
        to: DockDrop::Split {
            group: primary,
            side: SplitSide::Right,
            size: SplitSize::Ratio(0.3),
        },
    });
    let mut h = Harness::mono(SURFACE);
    let mut tabs = Labels;
    let mut run = |h: &mut Harness, d: &mut DockState<Tab>| {
        h.frame(|ui| {
            DockView::new(dock(), d).show(ui, &mut tabs);
        });
    };
    for _ in 0..3 {
        run(&mut h, &mut d);
    }
    h.press(
        DockPath::ROOT.splitter_id(dock()).with("divider"),
        PointerButton::Left,
    );
    run(&mut h, &mut d);
    h.drag_to(Vec2::new(450.0, 200.0));
    run(&mut h, &mut d);
    assert_ne!(root_split(&d).split.size(), SplitSize::HALF, "premise");
    d.apply(DockOperation::CloseTab { tab: viewer(1) });
    for _ in 0..2 {
        run(&mut h, &mut d);
    }
    h.drag_to(Vec2::new(400.0, 200.0));
    run(&mut h, &mut d);
    run(&mut h, &mut d);
    assert_eq!(root_split(&d).split.size(), SplitSize::Ratio(0.3));
}

/// A tab carried over a strip marks its slot with the strip's caret and washes nothing; over
/// the content it washes the region and the caret goes.
#[test]
fn a_carried_tab_marks_a_strip_slot_or_washes_a_region() {
    let mut d = seeded();
    let mut tabs = Labels;
    let mut h = Harness::mono(SURFACE);
    h.prime(3, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    let strip = d.primary().id.strip_id(dock());
    let caret = strip.with("caret");
    let wash = dock().with("preview");

    h.press(
        TabStrip::chip_id(strip, TabKey::of(Tab::Main)),
        PointerButton::Left,
    );
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    let last = h.center_of(TabStrip::chip_id(strip, TabKey::of(viewer(1))));
    h.drag_to(last + Vec2::new(4.0, 0.0));
    h.prime(2, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert!(h.rect(caret).is_some(), "over the strip, its caret");
    assert!(h.rect(wash).is_none(), "and no wash");

    h.drag_to(Vec2::new(300.0, 200.0));
    h.prime(2, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert!(h.rect(caret).is_none(), "over the content, no caret");
    assert!(h.rect(wash).is_some(), "but a wash");
}

/// The lone tab of a pane carried over its own pane promises no drop: no wash over its content,
/// whose join or split the move would refuse, and a release there leaves the dock as it was.
#[test]
fn a_lone_tab_over_its_own_pane_washes_nothing() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let lone = d.focused();
    let before = d.clone();
    let mut tabs = Labels;
    let mut h = Harness::mono(SURFACE);
    h.prime(3, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    let strip = lone.strip_id(dock());
    let wash = dock().with("preview");

    h.press(
        TabStrip::chip_id(strip, TabKey::of(viewer(1))),
        PointerButton::Left,
    );
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    let pane = h
        .rect(lone.pane_id(dock()))
        .expect("the lone pane is arranged");
    for at in [pane.center(), pane.min + Vec2::new(4.0, pane.size.h - 4.0)] {
        h.drag_to(at);
        h.prime(2, |ui| {
            DockView::new(dock(), &mut d).show(ui, &mut tabs);
        });
        assert!(h.rect(wash).is_none(), "no wash at {at:?}");
    }
    h.release(PointerButton::Left);
    h.prime(2, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert_eq!(d, before, "the release moves nothing");
}

/// A chip click goes through the navigation scan, so the new pane draws on
/// the frame of the click.
#[test]
fn a_chip_click_switches_the_pane_on_the_same_frame() {
    let mut d = seeded();
    let mut h = Harness::mono(SURFACE);
    let mut tabs = Labels;
    h.prime(3, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert_eq!(d.primary().active_tab(), Tab::Main);

    let chip = TabStrip::chip_id(
        d.primary().id.strip_id(dock()),
        TabKey::of(Tab::Preferences),
    );
    h.click(chip);
    let content = h.frame_value(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
        ui.response_for(d.primary().id.content_id(dock())).rect
    });
    assert_eq!(
        d.primary().active_tab(),
        Tab::Preferences,
        "the scan applied the activation before the record"
    );
    assert!(content.is_some(), "the pane kept its content area");
}

/// The close button wins over the activation the same press would be read as, and the pinned tab,
/// whose close is refused, has none.
#[test]
fn a_close_click_removes_the_tab_and_does_not_activate_it() {
    let mut d = seeded();
    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
    let mut tabs = Labels;
    h.prime(3, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });

    let strip = d.primary().id.strip_id(dock());
    let pinned = TabStrip::close_id(strip, TabKey::of(Tab::Main));
    assert_eq!(h.rect(pinned), None, "the pinned tab has no close button");
    let close = TabStrip::close_id(strip, TabKey::of(Tab::Preferences));
    h.click(close);
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });

    assert_eq!(
        d.all_tabs().collect::<Vec<_>>(),
        [Tab::Main, viewer(1)],
        "the close removed the tab"
    );
    assert_ne!(
        d.primary().active_tab(),
        Tab::Preferences,
        "the closed tab is not the active one"
    );
    d.validate().unwrap();
}

/// A view moved off the id it was built with would record where the scan never reads, so `show`
/// refuses it; the same id set again is no move.
#[test]
fn a_view_moved_off_its_id_is_refused() {
    const RULE: &str = "a dock view records under the id it was built with";
    let d = seeded();
    let mut tabs = Labels;

    Harness::mono(SURFACE).frame(|ui| {
        let mut operations = Vec::new();
        DockView::emitting(dock(), &d, &mut operations)
            .id(dock())
            .show(ui, &mut tabs);
    });
    panic_probe::assert_panics_with(RULE, || {
        Harness::mono(SURFACE).frame(|ui| {
            let mut operations = Vec::new();
            DockView::emitting(dock(), &d, &mut operations)
                .id(WidgetId::from_hash("elsewhere"))
                .show(ui, &mut tabs);
        });
    });
    panic_probe::assert_panics_with(RULE, || {
        Harness::mono(SURFACE).frame(|ui| {
            let mut operations = Vec::new();
            DockView::emitting(dock(), &d, &mut operations)
                .id_salt("elsewhere")
                .show(ui, &mut tabs);
        });
    });
}

/// A tab chosen from the overflow menu activates like a chip click. The
/// navigation scan reads chip ids before the strip records and a popup entry
/// has none, so the pick must arrive through the strip's own report.
#[test]
fn a_pick_from_the_overflow_menu_activates_its_tab() {
    fn frame(h: &mut Harness, d: &mut DockState<Tab>, tabs: &mut Labels) {
        h.frame(|ui| {
            let mut operations = Vec::new();
            DockView::scan(ui, dock(), d, &mut operations);
            #[expect(clippy::iter_with_drain, reason = "the buffer is filled again below")]
            for operation in operations.drain(..) {
                d.apply(operation);
            }
            DockView::emitting(dock(), &*d, &mut operations)
                .id(dock())
                .overflow(TabOverflow::Menu)
                .show(ui, tabs);
            for operation in operations {
                d.apply(operation);
            }
        });
    }

    let mut d = seeded();
    d.apply(DockOperation::ActivateTab { tab: Tab::Main });
    let mut tabs = Labels;
    // Narrow enough that three chips cannot all show, putting the chevron on.
    let mut h = Harness::mono(UVec2::new(120, 200));
    for _ in 0..3 {
        frame(&mut h, &mut d, &mut tabs);
    }

    let strip = d.primary().id.strip_id(dock());
    let chevron = strip.with("overflow");
    assert!(
        h.rect(chevron).is_some(),
        "premise: the strip cannot show every chip, so it offers a menu",
    );
    assert_eq!(d.primary().active_tab(), Tab::Main);

    h.click(chevron);
    frame(&mut h, &mut d, &mut tabs);

    let entry = strip.with("overflow").with(TabKey::of(viewer(1)));
    assert!(h.rect(entry).is_some(), "the menu lists every tab");
    h.click(entry);
    frame(&mut h, &mut d, &mut tabs);

    assert_eq!(
        d.primary().active_tab(),
        viewer(1),
        "the chosen tab is the one the pane shows",
    );
}

/// A viewer that offers a menu on one tab only, whose one item closes it.
#[derive(Debug)]
struct MenuOn(Tab);

impl MenuOn {
    fn item_id() -> WidgetId {
        WidgetId::from_hash("dock-tab-menu-close")
    }
}

impl DockTabs for MenuOn {
    type Tab = Tab;

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, _: &mut ui::Ui<DockOperation<Tab>>, _: Tab, _: Option<Size>) {}

    fn has_tab_menu(&mut self, tab: Tab) -> bool {
        tab == self.0
    }

    fn tab_menu(&mut self, ui: &mut ui::Ui<DockOperation<Tab>>, menu: DockTabMenu<Tab>) {
        let tab = menu.tab;
        let item = MenuItem::new("Close").id(Self::item_id()).show(ui);
        item.on_click(ui, move |_| DockOperation::CloseTab { tab });
    }
}

/// A right-click opens a menu only on a chip whose tab declares one, and an item there acts on
/// the right-clicked tab: Main declares none, so its right-click records nothing, while the
/// Preferences menu closes that tab and then closes itself. A menu whose tab the app removes closes
/// with it.
#[test]
fn a_right_click_opens_the_tab_menu_only_where_one_is_declared() {
    let mut d = seeded();
    let mut tabs = MenuOn(Tab::Preferences);
    let mut h = Harness::acting(SURFACE);
    h.prime(3, |ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    let strip = d.primary().id.strip_id(dock());
    let chip = |tab| TabStrip::chip_id(strip, TabKey::of(tab));

    let at = h
        .rect(chip(Tab::Main))
        .expect("the Main chip arranged")
        .center();
    h.right_click(at);
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert!(!Menu::is_open(h.ui(), chip(Tab::Main)));
    assert!(h.rect(MenuOn::item_id()).is_none(), "Main has no menu");

    let at = h
        .rect(chip(Tab::Preferences))
        .expect("the Preferences chip arranged")
        .center();
    h.right_click(at);
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert!(Menu::is_open(h.ui(), chip(Tab::Preferences)));
    assert!(
        h.rect(MenuOn::item_id()).is_some(),
        "Preferences's menu shows its item"
    );

    h.click(MenuOn::item_id());
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    for operation in h.take_actions() {
        d.apply(operation);
    }
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert_eq!(
        d.all_tabs().collect::<Vec<_>>(),
        [Tab::Main, viewer(1)],
        "the item closed the right-clicked tab"
    );
    assert!(!Menu::is_open(h.ui(), chip(Tab::Preferences)));
    assert!(
        h.rect(MenuOn::item_id()).is_none(),
        "the menu closed with its pick"
    );

    tabs.0 = viewer(1);
    let at = h
        .rect(chip(viewer(1)))
        .expect("the viewer chip arranged")
        .center();
    h.right_click(at);
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert!(Menu::is_open(h.ui(), chip(viewer(1))));
    d.retain_tabs(|tab| tab != viewer(1));
    h.frame(|ui| {
        DockView::new(dock(), &mut d).show(ui, &mut tabs);
    });
    assert!(!Menu::is_open(h.ui(), chip(viewer(1))));
    assert!(
        h.rect(MenuOn::item_id()).is_none(),
        "a menu whose tab the app removed closes"
    );
}

/// An app that raised the cap can load layouts it saved: five nested splits
/// exceed the default cap of four, yet load, and the loaded state's own cap
/// refuses a further split. The load itself refuses a chain past the seven
/// levels a [`DockPath`] addresses: seven get past that check, to the group the
/// chain here repeats, and eight do not.
#[test]
fn a_layout_deeper_than_the_default_cap_loads() {
    let mut d = DockState::new(Tab::Main).with_max_depth(6);
    let mut group = d.primary().id;
    for n in 1..=5 {
        d.insert_into(viewer(n), group);
        split_off(&mut d, viewer(n), group, SplitSide::Right);
        group = d
            .find_tab(viewer(n))
            .expect("the split pane holds the tab")
            .group;
    }
    let text = ser::to_string(d.layout()).expect("serialize");
    let layout: DockLayout<Tab> = ron::from_str(&text).expect("deserialize");
    let mut deeper = layout.clone();
    let loaded = DockState::load(layout, Tab::Main).expect("a depth-5 layout loads");
    assert_eq!(loaded.groups().count(), 6);
    assert!(
        !loaded.can_split(group),
        "the default cap applies to new splits on the loaded state",
    );
    assert!(loaded.with_max_depth(6).can_split(group));

    let DockNode::Split(root) = deeper.nodes[0] else {
        panic!("the root is a split");
    };
    let mut deepen = || {
        let last = deeper.nodes.len() - 1;
        let pane = deeper.nodes[last].clone();
        deeper.nodes[last] = DockNode::Split(DockSplit {
            first: NodeIdx::at(last + 1),
            second: NodeIdx::at(last + 2),
            ..root
        });
        deeper.nodes.extend([pane.clone(), pane]);
        load_err(&deeper)
    };
    deepen();
    let seven = deepen();
    assert!(
        matches!(seven, DockError::DuplicateGroup { .. }),
        "{seven:?}"
    );
    assert_eq!(deepen(), DockError::SplitNesting);
}

/// [`Labels`] in a dialog, which tells how it closes.
#[derive(Debug)]
struct InDialog;

impl DockTabs for InDialog {
    type Tab = Tab;

    type Action = OverlayClose;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, _: &mut ui::Ui<OverlayClose>, _: Tab, _: Option<Size>) {}
}

/// Esc ends a chip drag where the dock records, at the window's root and inside a dialog, and is
/// the strip's own: the dialog stays, from the frame after the drag started on, and the next Esc
/// closes it. It also ends a drag the focus has moved away from.
#[test]
fn escape_ends_a_chip_drag_at_the_root_and_inside_a_dialog() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::widgets::dock::tab_drag::TabDrag;
    use crate::widgets::modal::Modal;

    /// Whether the dialog closed.
    fn frame(h: &mut Harness<OverlayClose>, d: &mut DockState<Tab>, dialog: bool) -> bool {
        h.frame(|ui| {
            if !dialog {
                DockView::new(dock(), d).show(ui, &mut InDialog);
                return;
            }
            Modal::new()
                .id(WidgetId::from_hash("dialog"))
                .show(ui, |ui| {
                    Panel::zstack()
                        .auto_id()
                        .size((600.0, 300.0))
                        .show(ui, |ui| {
                            DockView::new(dock(), d).show(ui, &mut InDialog);
                        });
                })
                .response
                .on_close(ui, |how| how);
        });
        !h.take_actions().is_empty()
    }

    for (dialog, moved) in [(false, false), (false, true), (true, false)] {
        let mut d = seeded();
        let mut h = Harness::acting(UVec2::new(800, 400));
        for _ in 0..3 {
            frame(&mut h, &mut d, dialog);
        }
        let strip = d.primary().id.strip_id(dock());
        let chip = TabStrip::chip_id(strip, TabKey::of(Tab::Preferences));
        let at = h.rect(chip).expect("the chip is arranged").center();
        h.press(at, PointerButton::Left);
        frame(&mut h, &mut d, dialog);
        h.drag_to(at + Vec2::new(0.0, 60.0));
        frame(&mut h, &mut d, dialog);
        let carried =
            |h: &Harness<OverlayClose>| h.ui().state::<TabDrag<Tab>>(dock()).map(|drag| drag.tab);
        assert_eq!(
            carried(&h),
            Some(Tab::Preferences),
            "dialog {dialog}: carried"
        );
        if moved {
            h.ui_mut().clear_focus();
            frame(&mut h, &mut d, dialog);
        }

        h.key(Key::Escape);
        let closed = frame(&mut h, &mut d, dialog);
        assert_eq!(carried(&h), None, "dialog {dialog}: Esc ends the drag");
        assert!(!closed, "the dialog stays");
        h.release(PointerButton::Left);
        frame(&mut h, &mut d, dialog);
        h.key(Key::Escape);
        assert_eq!(frame(&mut h, &mut d, dialog), dialog, "the next Esc");
    }
}

/// A tab an operation moves to another group mid-drag ends its carry, as the chip that held the
/// pointer is gone, and the release moves nothing; one reordered in its strip stays carried.
#[test]
fn a_tab_moved_to_another_group_mid_drag_ends_its_carry() {
    use crate::widgets::dock::tab_drag::TabDrag;

    let group = seeded().primary().id;
    let split = DockDrop::Split {
        group,
        side: SplitSide::Right,
        size: SplitSize::HALF,
    };
    for (to, stays) in [(split, false), (DockDrop::Join { group, idx: 3 }, true)] {
        let mut d = seeded();
        let mut h = Harness::mono(SURFACE);
        let mut tabs = Labels;
        let mut record = |h: &mut Harness, d: &mut DockState<Tab>| {
            h.prime(2, |ui| {
                DockView::new(dock(), d).show(ui, &mut tabs);
            });
        };
        record(&mut h, &mut d);
        let chip = TabStrip::chip_id(group.strip_id(dock()), TabKey::of(Tab::Preferences));
        let at = h.center_of(chip);
        h.press(at, PointerButton::Left);
        record(&mut h, &mut d);
        h.drag_to(at + Vec2::new(0.0, 200.0));
        record(&mut h, &mut d);
        let carried = |h: &Harness| h.ui().state::<TabDrag<Tab>>(dock()).map(|drag| drag.tab);
        assert_eq!(carried(&h), Some(Tab::Preferences), "premise");

        d.apply(DockOperation::MoveTab {
            tab: Tab::Preferences,
            to,
        });
        let moved = d.clone();
        record(&mut h, &mut d);
        assert_eq!(carried(&h), stays.then_some(Tab::Preferences), "{to:?}");
        if !stays {
            h.release(PointerButton::Left);
            record(&mut h, &mut d);
            assert_eq!(carried(&h), None);
            assert_eq!(d.layout().nodes, moved.layout().nodes, "nothing moved");
        }
    }
}

/// A tab dropped on the pane's right wedge splits it, and one its application keeps in place is not
/// carried and moves nothing.
#[test]
fn only_a_draggable_tab_moves() {
    fn drop_right(mut tabs: impl DockTabs<Tab = Tab, Action = Infallible>) -> usize {
        let mut d = seeded();
        let mut h = Harness::mono(SURFACE);
        let strip = d.primary().id.strip_id(dock());
        let mut record = |h: &mut Harness| {
            h.prime(2, |ui| {
                DockView::new(dock(), &mut d).show(ui, &mut tabs);
            });
        };
        record(&mut h);
        h.press(
            TabStrip::chip_id(strip, TabKey::of(Tab::Preferences)),
            PointerButton::Left,
        );
        record(&mut h);
        h.drag_to(Vec2::new(SURFACE.x as f32 - 4.0, 200.0));
        record(&mut h);
        h.release(PointerButton::Left);
        record(&mut h);
        d.groups().count()
    }
    assert_eq!(drop_right(Labels), 2);
    assert_eq!(drop_right(Fixed), 1);
}

/// A chip drag's carried tab is kept on the dock's own id and leaves with it.
#[test]
fn a_carried_tab_leaves_with_the_dock() {
    use crate::widgets::dock::tab_drag::TabDrag;
    use crate::widgets::tabs::tab_strip::TabStrip;

    let mut d = seeded();
    let mut tabs = Labels;
    let mut h = Harness::mono(UVec2::new(400, 200));
    let record = |h: &mut Harness, d: &mut DockState<Tab>, tabs: &mut Labels| {
        h.frame(|ui| {
            DockView::new(dock(), d).show(ui, tabs);
        });
    };
    for _ in 0..2 {
        record(&mut h, &mut d, &mut tabs);
    }
    let dock_id = dock();
    let strip = d.primary().id.strip_id(dock_id);
    let chip = TabStrip::chip_id(strip, TabKey::of(Tab::Preferences));
    let at = h.center_of(chip);
    h.press(at, PointerButton::Left);
    record(&mut h, &mut d, &mut tabs);
    h.drag_to(at + Vec2::new(0.0, 60.0));
    record(&mut h, &mut d, &mut tabs);
    let carried = |h: &Harness| h.ui().state::<TabDrag<Tab>>(dock_id).map(|drag| drag.tab);
    assert_eq!(
        carried(&h),
        Some(Tab::Preferences),
        "the drag carries the tab"
    );
    h.frame(|_| {});
    assert_eq!(carried(&h), None, "and leaves with the dock");
}

/// The builder sets no size the caller did not: `show` lays the fill under the caller's.
#[test]
fn a_new_dock_view_has_no_authored_size() {
    let d = DockState::new(Tab::Main);
    let mut operations = Vec::new();
    let mut view = DockView::emitting(dock(), &d, &mut operations);
    assert_eq!(view.configure().widget.authored().size(), None);
}

/// `tabs_style` restyles every pane's strip and `menu_style` the tab menus: a chip padding 5 px
/// taller on each edge makes the strip 2 × 5 taller, and a menu padding 9 px wider on each edge
/// makes the tab menu 2 × 9 taller.
#[test]
fn the_dock_restyles_its_strips_and_tab_menus() {
    let measure = |styled: bool| {
        let d = seeded();
        let mut tabs = MenuOn(Tab::Preferences);
        let mut ops = Vec::new();
        let mut strips = Theme::stock(ColorScheme::Dark).tabs;
        strips.chip_padding = strips.chip_padding + Spacing::new(0.0, 5.0, 0.0, 5.0);
        let mut menu = Theme::stock(ColorScheme::Dark).menu;
        menu.padding = menu.padding + Spacing::all(9.0);
        let strip = d.primary().id.strip_id(dock());
        let chip = TabStrip::chip_id(strip, TabKey::of(Tab::Preferences));
        let mut h = Harness::acting(SURFACE);
        let mut scene = |ui: &mut ui::Ui<DockOperation<Tab>>| {
            DockView::emitting(dock(), &d, &mut ops)
                .id(dock())
                .tabs_style(styled.then_some(&strips))
                .menu_style(styled.then_some(&menu))
                .show(ui, &mut tabs);
        };
        h.prime(3, &mut scene);
        let at = h
            .rect(chip)
            .expect("the Preferences chip arranged")
            .center();
        h.right_click(at);
        h.frame(&mut scene);
        let strip_h = h.rect(strip).expect("the strip arranged").size.h;
        let menu_h = h
            .rect(Menu::menu_id(chip))
            .expect("the tab menu is open")
            .size
            .h;
        [strip_h, menu_h]
    };
    let [plain_strip, plain_menu] = measure(false);
    let [styled_strip, styled_menu] = measure(true);
    assert_eq!(styled_strip - plain_strip, 2.0 * 5.0);
    assert_eq!(styled_menu - plain_menu, 2.0 * 9.0);
}

/// A pane split off fixed keeps its width as the dock grows, below the root as at it: `Preferences`
/// split off the right of the primary pane, itself the left half of the root, at `Fixed { Second,
/// 120 }`, is 120 px wide in a 600 px dock and in a 1000 px one; the primary pane beside it takes
/// the change: the root halves what its 1 px rule leaves, and the inner split's rule and the 120 go
/// out of that, (600 − 1) / 2 − 1 − 120 = 178.5 and (1000 − 1) / 2 − 1 − 120 = 378.5.
#[test]
fn a_fixed_pane_keeps_its_width_as_the_dock_grows() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    d.apply(DockOperation::MoveTab {
        tab: Tab::Preferences,
        to: DockDrop::Split {
            group: primary,
            side: SplitSide::Right,
            size: SplitSize::Fixed {
                half: SplitHalf::Second,
                px: 120.0,
            },
        },
    });
    let preferences = d.find_tab(Tab::Preferences).unwrap().group;
    let mut h = Harness::mono(SURFACE);
    let mut tabs = Labels;
    for (width, widths) in [(600, [178.5, 120.0]), (1000, [378.5, 120.0])] {
        h.resize(UVec2::new(width, SURFACE.y));
        for _ in 0..2 {
            h.frame(|ui| {
                DockView::new(dock(), &mut d).show(ui, &mut tabs);
            });
        }
        let pane = |group: TabGroupId| h.layout_rect(group.pane_id(dock())).unwrap().size.w;
        assert_eq!([pane(primary), pane(preferences)], widths, "{width}");
    }
}

/// Keyboard focus and the focused group move together, whichever moved: a press in a pane focuses
/// its group, and an operation that focuses another group takes keyboard focus out of the pane it
/// left, so the next scan does not undo it. With focus outside the dock an operation takes none.
#[test]
fn an_operation_that_focuses_a_group_takes_keyboard_focus_along() {
    let outside = WidgetId::from_hash("outside");
    let mut tabs = Labels;
    let [item, inert] = ["overlay-item", "overlay-inert"].map(WidgetId::from_hash);
    let overlay = Cell::new(false);
    let mut frames = |h: &mut Harness, d: &mut DockState<Tab>, count: u32| {
        h.prime(count, |ui| {
            Panel::vstack()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Panel::hstack()
                        .id(outside)
                        .size((Sizing::FILL, 20.0))
                        .focusable(true)
                        .show(ui, |_| {});
                    DockView::new(dock(), d).show(ui, &mut tabs);
                    if overlay.get() {
                        Popup::new()
                            .id(WidgetId::from_hash("overlay"))
                            .anchor(Anchor::at_point(Vec2::new(200.0, 200.0)))
                            .show(ui, |ui| {
                                Panel::hstack()
                                    .id(item)
                                    .size(20.0)
                                    .focusable(true)
                                    .show(ui, |_| {});
                                Panel::hstack()
                                    .id(inert)
                                    .size(20.0)
                                    .sense(Sense::CLICK)
                                    .show(ui, |_| {});
                            });
                    }
                });
        });
    };
    let mut d = seeded();
    let left = d.primary().id;
    split_off(&mut d, viewer(1), left, SplitSide::Right);
    let right = d.focused();
    let pane = |group: TabGroupId| Some(group.pane_id(dock()));
    let content = |h: &Harness, group: TabGroupId| h.center_of(group.content_id(dock()));

    let mut h = Harness::mono(SURFACE);
    frames(&mut h, &mut d, 3);
    let activate = DockOperation::ActivateTab { tab: viewer(1) };

    h.click(content(&h, left));
    frames(&mut h, &mut d, 1);
    assert_eq!(d.focused(), left, "a press focuses its group");
    assert_eq!(h.ui().focused(), pane(left));

    d.apply(activate);
    frames(&mut h, &mut d, 3);
    assert_eq!(d.focused(), right, "an operation stands");
    assert_eq!(h.ui().focused(), pane(right));

    h.click(content(&h, left));
    frames(&mut h, &mut d, 3);
    assert_eq!(d.focused(), left, "and the next press moves it back");

    // A chip dropped on the other pane: its group stays focused.
    h.press(
        TabStrip::chip_id(left.strip_id(dock()), TabKey::of(Tab::Preferences)),
        PointerButton::Left,
    );
    frames(&mut h, &mut d, 1);
    h.drag_to(content(&h, right));
    frames(&mut h, &mut d, 2);
    h.release(PointerButton::Left);
    for frame in 0..4 {
        frames(&mut h, &mut d, 1);
        assert_eq!(d.focused(), right, "frame {frame} after the drop");
    }
    assert!(group_of(&d, right).tabs.contains(&Tab::Preferences));
    assert_eq!(h.ui().focused(), pane(right));

    // Dropped on a wedge it splits, and the pane it makes takes focus.
    h.press(
        TabStrip::chip_id(right.strip_id(dock()), TabKey::of(Tab::Preferences)),
        PointerButton::Left,
    );
    frames(&mut h, &mut d, 1);
    let bottom = h.rect(right.content_id(dock())).unwrap();
    h.drag_to(Vec2::new(bottom.center().x, bottom.max().y - 4.0));
    frames(&mut h, &mut d, 2);
    h.release(PointerButton::Left);
    frames(&mut h, &mut d, 3);
    let split = d.find_tab(Tab::Preferences).unwrap().group;
    assert!(split != left && split != right, "premise: a new pane");
    assert_eq!(d.focused(), split);
    assert_eq!(h.ui().focused(), pane(split));

    // An operation made from an overlay that holds focus, as a pick in a menu, stands when the
    // overlay closes and gives focus back to the pane it came from.
    h.click(content(&h, left));
    frames(&mut h, &mut d, 2);
    overlay.set(true);
    frames(&mut h, &mut d, 1);
    h.ui_mut().set_focus(item);
    frames(&mut h, &mut d, 2);
    assert_eq!(h.ui().focused(), Some(item), "premise");
    assert_eq!(d.focused(), left, "premise");
    d.apply(activate);
    frames(&mut h, &mut d, 1);
    overlay.set(false);
    frames(&mut h, &mut d, 3);
    assert_eq!(d.focused(), right);
    assert_eq!(h.ui().focused(), pane(right));

    // The same where the dock never sees the overlay take the focus: the item gets it in the frame
    // that first records it, or a press on a part of the overlay that takes none leaves none.
    for pressed in [false, true] {
        h.click(content(&h, left));
        frames(&mut h, &mut d, 2);
        overlay.set(true);
        if pressed {
            frames(&mut h, &mut d, 2);
            h.click(inert);
            frames(&mut h, &mut d, 1);
            assert_eq!(h.ui().focused(), None, "premise");
        } else {
            h.ui_mut().set_focus(item);
            frames(&mut h, &mut d, 1);
            assert_eq!(h.ui().focused(), Some(item), "premise");
        }
        assert_eq!(d.focused(), left, "premise");
        d.apply(activate);
        frames(&mut h, &mut d, 1);
        overlay.set(false);
        frames(&mut h, &mut d, 3);
        assert_eq!(d.focused(), right, "pressed {pressed}");
        assert_eq!(h.ui().focused(), pane(right), "pressed {pressed}");
    }

    // A caller that applies the operations only after its frame: the press still moves the group,
    // though the frame's second pass scans before the operation lands.
    let late = |h: &mut Harness, d: &mut DockState<Tab>| {
        let mut operations = Vec::new();
        h.frame(|ui| {
            ui.request_relayout();
            DockView::scan(ui, dock(), d, &mut operations);
            DockView::emitting(dock(), d, &mut operations).show(ui, &mut Labels);
        });
        for operation in operations {
            d.apply(operation);
        }
    };
    late(&mut h, &mut d);
    h.click(content(&h, left));
    for frame in 0..3 {
        late(&mut h, &mut d);
        assert_eq!(d.focused(), left, "frame {frame} after the press");
        assert_eq!(
            h.ui().focused(),
            pane(left),
            "frame {frame} after the press"
        );
    }
    frames(&mut h, &mut d, 2);

    h.ui_mut().set_focus(outside);
    frames(&mut h, &mut d, 1);
    d.apply(activate);
    frames(&mut h, &mut d, 2);
    assert_eq!(d.focused(), right);
    assert_eq!(
        h.ui().focused(),
        Some(outside),
        "focus outside the dock stays"
    );
}

/// [`Labels`], each body a list whose scroll offset it reports, and sets where asked.
#[derive(Debug, Default)]
struct Lists {
    set: Option<f32>,
    shown: Vec<(Tab, f32)>,
}

impl DockTabs for Lists {
    type Tab = Tab;

    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, _size: Option<Size>) {
        let shown = Scroll::vertical()
            .id_salt("list")
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Block::new().id_salt("tall").size((20.0, 2000.0)).show(ui);
            });
        let id = shown.response.id;
        if let Some(offset) = self.set {
            Scroll::set_offset(ui, id, Vec2::new(0.0, offset));
        }
        self.shown.push((tab, Scroll::offset(ui, id).y));
    }
}

/// A body's widget state is its tab's: scrolled to 100 in one tab, the next tab of the pane shows
/// at 0, and a tab moved to a pane of its own keeps its 100 there.
#[test]
fn a_tabs_body_keeps_its_own_state_wherever_it_shows() {
    let mut d = seeded();
    let primary = d.primary().id;
    let mut h = Harness::mono(SURFACE);
    let mut frames = |d: &mut DockState<Tab>, set: Option<f32>| {
        let mut tabs = Lists {
            set,
            ..Lists::default()
        };
        h.prime(2, |ui| {
            tabs.shown.clear();
            DockView::new(dock(), d).show(ui, &mut tabs);
        });
        tabs.shown
    };
    let active = d.primary().active_tab();
    assert_eq!(frames(&mut d, Some(100.0)), [(active, 100.0)]);

    split_off(&mut d, active, primary, SplitSide::Right);
    let other = group_of(&d, primary).active_tab();
    assert_ne!(other, active, "premise");
    assert_eq!(frames(&mut d, None), [(other, 0.0), (active, 100.0)]);

    d.apply(DockOperation::MoveTab {
        tab: active,
        to: DockDrop::Join {
            group: primary,
            idx: 0,
        },
    });
    assert_eq!(frames(&mut d, None), [(active, 100.0)]);
    d.apply(DockOperation::ActivateTab { tab: other });
    assert_eq!(frames(&mut d, None), [(other, 0.0)]);
}

/// [`Labels`], each body one focusable field.
#[derive(Debug)]
struct Fields;

impl Fields {
    fn field(tab: Tab) -> WidgetId {
        WidgetId::from_hash(("field", tab))
    }
}

impl DockTabs for Fields {
    type Tab = Tab;

    type Action = Infallible;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui, tab: Tab, _size: Option<Size>) {
        Block::new()
            .id(Self::field(tab))
            .size(20.0)
            .focusable(true)
            .show(ui);
    }
}

/// Keyboard focus in a body goes to its pane as the pane shows another tab, activated or left as
/// the active one closes, in a view that applies its operations and in one that hands them out. A
/// tab moved to another pane keeps the focus in its body, whether the pane it leaves stays or goes.
#[test]
fn focus_in_a_body_stays_with_the_pane_or_goes_with_the_tab() {
    let mut d = seeded();
    let primary = d.primary().id;
    d.apply(DockOperation::ActivateTab { tab: viewer(1) });
    let split = |tab: Tab, group: TabGroupId| DockOperation::MoveTab {
        tab,
        to: DockDrop::Split {
            group,
            side: SplitSide::Right,
            size: SplitSize::HALF,
        },
    };
    let pane = Some(primary.pane_id(dock()));
    let field = Some(Fields::field(viewer(1)));
    let join = DockOperation::MoveTab {
        tab: viewer(1),
        to: DockDrop::Join {
            group: primary,
            idx: 0,
        },
    };
    for emitting in [false, true] {
        let frame = |h: &mut Harness, d: &mut DockState<Tab>| {
            h.frame(|ui| {
                if emitting {
                    let mut operations = Vec::new();
                    DockView::scan(ui, dock(), d, &mut operations);
                    DockView::emitting(dock(), d, &mut operations).show(ui, &mut Fields);
                    for operation in operations {
                        d.apply(operation);
                    }
                } else {
                    DockView::new(dock(), d).show(ui, &mut Fields);
                }
            });
        };
        for (operations, want) in [
            (&[DockOperation::ActivateTab { tab: Tab::Main }][..], pane),
            (&[DockOperation::CloseTab { tab: viewer(1) }], pane),
            (&[split(viewer(1), primary)], field),
            (&[split(viewer(1), primary), join], field),
        ] {
            let mut d = d.clone();
            let mut h = Harness::mono(SURFACE);
            frame(&mut h, &mut d);
            h.ui_mut().set_focus(Fields::field(viewer(1)));
            frame(&mut h, &mut d);
            for &operation in operations {
                assert_eq!(h.ui().focused(), field, "premise, {operation:?}");
                d.apply(operation);
                for _ in 0..3 {
                    frame(&mut h, &mut d);
                }
            }
            assert_eq!(
                h.ui().focused(),
                want,
                "{operations:?}, emitting {emitting}"
            );
            assert_eq!(
                d.focused(),
                d.find_tab(viewer(1)).map_or(primary, |at| {
                    if want == field { at.group } else { primary }
                }),
                "{operations:?}, emitting {emitting}"
            );
        }
    }
}

/// Keyboard focus does not go with the pane that held it: whichever way its last tab closes, the
/// focused group's pane takes it, also in a dock inside an overlay. Focus elsewhere stays.
#[test]
fn a_closed_pane_hands_its_keyboard_focus_to_the_focused_one() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Close {
        Button,
        Operation,
        LateOperation,
    }

    let outside = WidgetId::from_hash("outside");
    for in_overlay in [false, true] {
        for close in [Close::Button, Close::Operation, Close::LateOperation] {
            for held in [true, false] {
                let label = format!("{close:?}, held {held}, in an overlay {in_overlay}");
                let mut d = seeded();
                let left = d.primary().id;
                split_off(&mut d, viewer(1), left, SplitSide::Right);
                let right = d.focused();
                let mut h = Harness::mono(SURFACE);
                h.ui_mut().theme_mut().tabs.close_shown = CloseShown::Always;
                let mut operations = Vec::new();
                let content = |ui: &mut Ui, d: &mut DockState<Tab>, late: &mut Vec<_>| {
                    Panel::vstack()
                        .auto_id()
                        .size((Sizing::fixed(500.0), Sizing::fixed(300.0)))
                        .show(ui, |ui| {
                            Block::new()
                                .id(outside)
                                .size((Sizing::FILL, 20.0))
                                .focusable(true)
                                .show(ui);
                            if close == Close::LateOperation {
                                if ui.record_pass() != RecordPass::Second {
                                    ui.request_relayout();
                                }
                                DockView::scan(ui, dock(), d, late);
                                DockView::emitting(dock(), d, late).show(ui, &mut Labels);
                            } else {
                                DockView::new(dock(), d).show(ui, &mut Labels);
                            }
                        });
                };
                let mut frames = |h: &mut Harness, d: &mut DockState<Tab>, count: u32| {
                    for _ in 0..count {
                        h.frame(|ui| {
                            if in_overlay {
                                Popup::new()
                                    .id(WidgetId::from_hash("overlay"))
                                    .anchor(Anchor::at_point(Vec2::ZERO))
                                    .show(ui, |ui| content(ui, d, &mut operations));
                            } else {
                                content(ui, d, &mut operations);
                            }
                        });
                        for operation in mem::take(&mut operations) {
                            d.apply(operation);
                        }
                    }
                };
                frames(&mut h, &mut d, 2);
                h.ui_mut().set_focus(right.pane_id(dock()));
                frames(&mut h, &mut d, 2);
                assert_eq!(d.focused(), right, "{label}: premise");
                if !held {
                    h.ui_mut().set_focus(outside);
                    frames(&mut h, &mut d, 2);
                }
                if close == Close::Button {
                    let strip = right.strip_id(dock());
                    h.click(TabStrip::close_id(strip, TabKey::of(viewer(1))));
                    if !held {
                        h.ui_mut().set_focus(outside);
                    }
                } else {
                    d.apply(DockOperation::CloseTab { tab: viewer(1) });
                }
                frames(&mut h, &mut d, 3);
                assert!(d.group(right).is_none(), "{label}: premise");
                let want = if held { left.pane_id(dock()) } else { outside };
                assert_eq!(h.ui().focused(), Some(want), "{label}");
                assert_eq!(d.focused(), left, "{label}");
            }
        }
    }
}
