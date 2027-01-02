//! The dock tree's invariants: the six operations, the re-pack after each
//! structural change, the depth cap, what `validate` refuses, and pane geometry.

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Moves};
use std::cell::Cell;
use std::mem;

use glam::{UVec2, Vec2};
use ron::ser;

use crate::theme::Theme;
use crate::widgets::block::Block;
use crate::widgets::dock::allowed_splits::AllowedSplits;
use crate::widgets::dock::dock_layout::DockLayout;
use crate::widgets::dock::dock_node::{DockNode, DockSplit, NodeIdx};
use crate::widgets::dock::dock_operation::{DockDrop, DockOperation};
use crate::widgets::dock::dock_path::DockPath;
use crate::widgets::dock::dock_state::{DockState, RATIO_MIN};
use crate::widgets::dock::dock_tab;
use crate::widgets::dock::dock_tabs::DockTabs;
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::dock::error::DockError;
use crate::widgets::dock::pane_geometry::{DropTarget, PaneGeometry};
use crate::widgets::dock::split_side::SplitSide;
use crate::widgets::dock::tab_drag::TabDrag;
use crate::widgets::dock::tab_group::{TabGroup, TabGroupId};
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::scroll::Scroll;
use crate::widgets::scroll::scroll_state::ScrollState;
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_strip::{TabOverflow, TabStrip};
use crate::widgets::tabs::tabs_theme::CloseShown;
use palantir_core::widget::Recorder;
use palantir_core::{
    Anchor, Axis, ColorScheme, Configure, InternedStr, OverlayClose, PointerButton, Recording,
    Rect, Sense, Size, Sizing, Spacing, Ui, UiCommands, WidgetId,
};
use palantir_host::Harness;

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

const DOCK: WidgetId = WidgetId::named("test.dock");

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
    let mut h = harness_kit::acting(UVec2::new(400, 400));
    frames(&mut h, &mut d, &mut Labels, 1);
    let chip = TabStrip::chip_id(DockView::strip_id(DOCK, lone), TabKey::from_hash(viewer(1)));
    h.press(chip, PointerButton::Left);
    let main = h.rect(DockView::content_id(DOCK, primary)).unwrap();
    h.drag_to(Vec2::new(main.center().x, main.max().y - 4.0));
    frames(&mut h, &mut d, &mut Labels, 1);
    assert!(h.rect(DOCK.with("preview")).is_some(), "the wash");
    h.release(PointerButton::Left);
    frames(&mut h, &mut d, &mut Labels, 1);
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

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui<DockOperation<Tab>>, tab: Tab, size: Option<Size>) {
        Labels.body(ui, tab, size);
    }

    fn is_draggable(&mut self, _tab: Tab) -> bool {
        false
    }
}

impl DockTabs for Labels {
    type Tab = Tab;

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        ui.intern(match tab {
            Tab::Main => "main",
            Tab::Preferences => "prefs",
            Tab::Viewer(_) => "viewer",
        })
    }

    fn body(&mut self, ui: &mut Ui<DockOperation<Tab>>, _tab: Tab, _size: Option<Size>) {
        Panel::vstack()
            .id_salt("body")
            .size(Sizing::FILL)
            .show(ui, |_| {});
    }
}

const SURFACE: UVec2 = UVec2::new(600, 400);

type Docks = Harness<DockOperation<Tab>>;

/// The tests' theme with every close button shown.
fn closes_shown() -> Theme {
    let mut theme = harness_kit::theme();
    theme.widgets.tabs.close_shown = CloseShown::Always;
    theme
}

impl Moves<DockState<Tab>> for DockOperation<Tab> {
    fn apply(&self, dock: &mut DockState<Tab>) {
        dock.apply(*self);
    }
}

/// `count` frames of an app that shows `d` through `tabs` and applies what its dock gives, which is
/// handed back.
fn frames(
    h: &mut Docks,
    d: &mut DockState<Tab>,
    tabs: &mut impl DockTabs<Tab = Tab, Action = DockOperation<Tab>>,
    count: u32,
) -> Vec<DockOperation<Tab>> {
    let mut given = Vec::new();
    for _ in 0..count {
        given.extend(h.frame_moving(d, |ui, d| {
            DockView::new(d)
                .id(DOCK)
                .show(ui, tabs)
                .on_event(ui, |operation| operation);
        }));
    }
    given
}

/// Two panes tile the surface: each gets half the width, its strip along its
/// top edge, and every chip lands inside its own strip.
#[test]
fn a_split_dock_tiles_its_panes_and_strips() {
    let mut d = seeded();
    let primary = d.primary().id;
    split_off(&mut d, viewer(1), primary, SplitSide::Right);
    let right = d.focused();

    let mut h = harness_kit::acting(SURFACE);
    frames(&mut h, &mut d, &mut Labels, 1);

    let left_pane = h
        .rect(DockView::pane_id(DOCK, primary))
        .expect("the left pane arranged");
    let right_pane = h
        .rect(DockView::pane_id(DOCK, right))
        .expect("the right pane arranged");
    // 0.5 halves the 600 px less the splitter's 1 px rule; full height each.
    assert_eq!(left_pane, Rect::new(0.0, 0.0, 299.5, 400.0));
    assert_eq!(right_pane, Rect::new(300.5, 0.0, 299.5, 400.0));

    // One 36 px chip row (the 19.2 px line's 20 px block, 8 px padding each side) under 4 px of top
    // padding; content takes the rest.
    for (group, pane) in [(primary, left_pane), (right, right_pane)] {
        let strip = h
            .rect(DockView::strip_id(DOCK, group))
            .expect("the strip arranged");
        assert_eq!(
            strip,
            Rect {
                size: Size::new(pane.size.w, 40.0),
                ..pane
            }
        );
        let content = h.layout_rect(DockView::content_id(DOCK, group)).unwrap();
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
    let chip = TabStrip::chip_id(
        DockView::strip_id(DOCK, primary),
        TabKey::from_hash(Tab::Preferences),
    );
    let chip_rect = h.rect(chip).expect("the Preferences chip arranged");
    let strip = h
        .rect(DockView::strip_id(DOCK, primary))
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

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui<DockOperation<Tab>>, tab: Tab, size: Option<Size>) {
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
    let d = DockState::new(Tab::Main);
    let mut h = harness_kit::acting(SURFACE);
    let handed = |h: &mut Docks| {
        let mut tabs = Sizes::default();
        let report = h.frame(|ui| {
            DockView::new(&d).id(DOCK).show(ui, &mut tabs);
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
    let mut h = harness_kit::acting(SURFACE);
    let run = |h: &mut Docks, d: &mut DockState<Tab>| {
        let given = frames(h, d, &mut Labels, 1);
        let width = h
            .layout_rect(DockView::pane_id(DOCK, primary))
            .unwrap()
            .size
            .w;
        (given, width)
    };
    run(&mut h, &mut d);
    h.press(
        DockView::splitter_id(DOCK, DockPath::ROOT).with("divider"),
        PointerButton::Left,
    );
    h.drag_to(Vec2::new(5.0, 200.0));
    let (split, size) = (DockPath::ROOT, SplitSize::Ratio(RATIO_MIN));
    let (given, width) = run(&mut h, &mut d);
    assert_eq!(given, [DockOperation::SetSize { split, size }]);
    let floor = RATIO_MIN * 599.0;
    assert!(
        (width - floor).abs() < 1e-3,
        "the drag stops at the clamp: {width}, within an f32 rounding of the Fill split",
    );
    assert_eq!(run(&mut h, &mut d), (vec![], width), "held");
    h.release(PointerButton::Left);
    assert_eq!(run(&mut h, &mut d), (vec![], width), "let go");
    assert_eq!(root_split(&d).split.size(), size);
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
    let mut h = harness_kit::acting(SURFACE);
    frames(&mut h, &mut d, &mut Labels, 1);
    h.press(
        DockView::splitter_id(DOCK, DockPath::ROOT).with("divider"),
        PointerButton::Left,
    );
    h.drag_to(Vec2::new(450.0, 200.0));
    let given = frames(&mut h, &mut d, &mut Labels, 1);
    assert_eq!(given.len(), 1, "premise");
    assert_ne!(root_split(&d).split.size(), SplitSize::HALF, "premise");
    d.apply(DockOperation::CloseTab { tab: viewer(1) });
    frames(&mut h, &mut d, &mut Labels, 1);
    h.drag_to(Vec2::new(400.0, 200.0));
    assert_eq!(frames(&mut h, &mut d, &mut Labels, 2), []);
    assert_eq!(root_split(&d).split.size(), SplitSize::Ratio(0.3));
}

/// A tab carried over a strip marks its slot with the strip's caret and washes nothing; over
/// the content it washes the region and the caret goes.
#[test]
fn a_carried_tab_marks_a_strip_slot_or_washes_a_region() {
    let mut d = seeded();
    let mut h = harness_kit::acting(SURFACE);
    frames(&mut h, &mut d, &mut Labels, 1);
    let strip = DockView::strip_id(DOCK, d.primary().id);
    let caret = strip.with("caret");
    let wash = DOCK.with("preview");

    h.press(
        TabStrip::chip_id(strip, TabKey::from_hash(Tab::Main)),
        PointerButton::Left,
    );
    frames(&mut h, &mut d, &mut Labels, 1);
    let last = h.center(TabStrip::chip_id(strip, TabKey::from_hash(viewer(1))));
    h.drag_to(last + Vec2::new(4.0, 0.0));
    frames(&mut h, &mut d, &mut Labels, 1);
    assert!(h.rect(caret).is_some(), "over the strip, its caret");
    assert!(h.rect(wash).is_none(), "and no wash");

    h.drag_to(Vec2::new(300.0, 200.0));
    frames(&mut h, &mut d, &mut Labels, 1);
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
    let mut h = harness_kit::acting(SURFACE);
    frames(&mut h, &mut d, &mut Labels, 1);
    let strip = DockView::strip_id(DOCK, lone);
    let wash = DOCK.with("preview");

    h.press(
        TabStrip::chip_id(strip, TabKey::from_hash(viewer(1))),
        PointerButton::Left,
    );
    frames(&mut h, &mut d, &mut Labels, 1);
    let pane = h
        .rect(DockView::pane_id(DOCK, lone))
        .expect("the lone pane is arranged");
    for at in [pane.center(), pane.min + Vec2::new(4.0, pane.size.h - 4.0)] {
        h.drag_to(at);
        frames(&mut h, &mut d, &mut Labels, 1);
        assert!(h.rect(wash).is_none(), "no wash at {at:?}");
    }
    h.release(PointerButton::Left);
    frames(&mut h, &mut d, &mut Labels, 1);
    assert_eq!(d, before, "the release moves nothing");
}

/// What a chip drag gives as it lets go is the drop the last frame showed: a slot of a strip, the
/// end of a pane by its middle, a new pane by its edge, and off the panes nothing. The dock shows
/// it in the release's own frame.
#[test]
fn a_chip_drag_gives_the_drop_it_showed() {
    let mut dock_of_two = seeded();
    let left = dock_of_two.primary().id;
    split_off(&mut dock_of_two, viewer(1), left, SplitSide::Right);
    let right = dock_of_two.focused();
    // The right pane is 299.5 wide from 300.5, its content 360 tall under a 40 px strip. Its chip
    // is past the start of its strip, and the pointer at the strip's end past its center.
    for (label, at, to) in [
        (
            "the strip's start",
            Vec2::new(301.0, 20.0),
            Some(DockDrop::Join {
                group: right,
                idx: 0,
            }),
        ),
        (
            "the strip's end",
            Vec2::new(590.0, 20.0),
            Some(DockDrop::Join {
                group: right,
                idx: 1,
            }),
        ),
        (
            "the middle",
            Vec2::new(450.0, 220.0),
            Some(DockDrop::Join {
                group: right,
                idx: 1,
            }),
        ),
        (
            "the bottom edge",
            Vec2::new(450.0, 396.0),
            Some(DockDrop::Split {
                group: right,
                side: SplitSide::Bottom,
                size: SplitSize::HALF,
            }),
        ),
        ("off the panes", Vec2::new(450.0, 410.0), None),
    ] {
        let mut d = dock_of_two.clone();
        let mut h = harness_kit::acting(UVec2::new(600, 420));
        let run = |h: &mut Docks, d: &mut DockState<Tab>| {
            h.frame_moving(d, |ui, d| {
                DockView::new(d)
                    .id(DOCK)
                    .size((Sizing::FILL, 400.0))
                    .show(ui, &mut Labels)
                    .on_event(ui, |operation| operation);
            })
        };
        run(&mut h, &mut d);
        let chip = TabStrip::chip_id(
            DockView::strip_id(DOCK, left),
            TabKey::from_hash(Tab::Preferences),
        );
        h.press(chip, PointerButton::Left);
        assert_eq!(
            run(&mut h, &mut d),
            [DockOperation::FocusGroup { group: left }],
            "{label}: the press"
        );
        h.drag_to(at);
        assert_eq!(run(&mut h, &mut d), [], "{label}: carried");
        h.release(PointerButton::Left);
        let tab = Tab::Preferences;
        let want: Vec<_> = to
            .map(|to| DockOperation::MoveTab { tab, to })
            .into_iter()
            .collect();
        assert_eq!(run(&mut h, &mut d), want, "{label}");
        let lands = d.find_tab(tab).unwrap().group;
        assert!(
            h.rect(TabStrip::chip_id(
                DockView::strip_id(DOCK, lands),
                TabKey::from_hash(tab)
            ))
            .is_some(),
            "{label}: shown there"
        );
        assert_eq!(run(&mut h, &mut d), [], "{label}: once");
    }
}

/// A click of a chip shows its tab in the frame that brings the click, and one of its close button
/// closes the tab alone. The pinned tab, whose close is refused, has no such button.
#[test]
fn a_click_shows_or_closes_a_tab_in_its_frame() {
    let mut d = seeded();
    let mut h = harness_kit::themed(SURFACE, closes_shown());
    frames(&mut h, &mut d, &mut Labels, 1);
    assert_eq!(d.primary().active_tab(), Tab::Main, "premise");
    let strip = DockView::strip_id(DOCK, d.primary().id);
    let close = |tab: Tab| TabStrip::close_id(strip, TabKey::from_hash(tab));
    assert_eq!(h.rect(close(Tab::Main)), None);

    let body = |h: &Docks, tab: Tab| h.rect(dock_tab::body_id(DOCK, tab)).is_some();
    let tab = Tab::Preferences;
    h.click(TabStrip::chip_id(strip, TabKey::from_hash(tab)));
    let given = frames(&mut h, &mut d, &mut Labels, 1);
    assert_eq!(given, [DockOperation::ActivateTab { tab }]);
    assert!(body(&h, tab), "shown in the frame of the click");

    h.click(close(viewer(1)));
    let given = frames(&mut h, &mut d, &mut Labels, 1);
    assert_eq!(given, [DockOperation::CloseTab { tab: viewer(1) }]);
    assert_eq!(d.all_tabs().collect::<Vec<_>>(), [Tab::Main, tab]);
    assert!(body(&h, tab), "and shows the same tab still");
    d.validate().unwrap();
}

/// A tab picked from a strip's overflow menu shows as one clicked does.
#[test]
fn a_pick_from_the_overflow_menu_activates_its_tab() {
    let mut d = seeded();
    // Narrow enough that three chips cannot all show, putting the chevron on.
    let mut h = harness_kit::acting(UVec2::new(120, 200));
    let run = |h: &mut Docks, d: &mut DockState<Tab>| {
        h.frame_moving(d, |ui, d| {
            DockView::new(d)
                .id(DOCK)
                .overflow(TabOverflow::Menu)
                .show(ui, &mut Labels)
                .on_event(ui, |operation| operation);
        })
    };
    run(&mut h, &mut d);
    let chevron = DockView::strip_id(DOCK, d.primary().id).with("overflow");
    h.click(chevron);
    assert_eq!(run(&mut h, &mut d), []);
    h.click(chevron.with(TabKey::from_hash(viewer(1))));
    let activate = DockOperation::ActivateTab { tab: viewer(1) };
    assert_eq!(run(&mut h, &mut d), [activate]);
    assert_eq!(d.primary().active_tab(), viewer(1));
}

/// A viewer that offers a menu on one tab only, whose one item closes it.
#[derive(Debug)]
struct MenuOn(Tab);

impl MenuOn {
    const ITEM_ID: WidgetId = WidgetId::named("dock-tab-menu-close");
}

impl DockTabs for MenuOn {
    type Tab = Tab;

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, _: &mut Ui<DockOperation<Tab>>, _: Tab, _: Option<Size>) {}

    fn has_tab_menu(&mut self, tab: Tab) -> bool {
        tab == self.0
    }

    fn tab_menu(&mut self, ui: &mut Ui<DockOperation<Tab>>, tab: Tab, _: TabGroupId) {
        MenuItem::new("Close")
            .id(Self::ITEM_ID)
            .show(ui)
            .on_click(ui, move |_| DockOperation::CloseTab { tab });
    }
}

/// A right-click opens a menu only on a chip whose tab declares one, and an item there acts on
/// the right-clicked tab: Main declares none, so its right-click records nothing, while the
/// Preferences menu closes that tab and then closes itself. A menu closes where its chip goes: as the
/// app moves the tab to another strip, and as it removes it.
#[test]
fn a_right_click_opens_the_tab_menu_only_where_one_is_declared() {
    let mut d = seeded();
    let mut tabs = MenuOn(Tab::Preferences);
    let mut h = harness_kit::acting(SURFACE);
    frames(&mut h, &mut d, &mut tabs, 1);
    let strip = DockView::strip_id(DOCK, d.primary().id);
    let chip = |tab| TabStrip::chip_id(strip, TabKey::from_hash(tab));

    let at = h
        .rect(chip(Tab::Main))
        .expect("the Main chip arranged")
        .center();
    h.right_click(at);
    frames(&mut h, &mut d, &mut tabs, 1);
    assert!(!Menu::is_open(h.window(), chip(Tab::Main)));
    assert!(h.rect(MenuOn::ITEM_ID).is_none(), "Main has no menu");

    let at = h
        .rect(chip(Tab::Preferences))
        .expect("the Preferences chip arranged")
        .center();
    h.right_click(at);
    frames(&mut h, &mut d, &mut tabs, 1);
    assert!(Menu::is_open(h.window(), chip(Tab::Preferences)));
    assert!(
        h.rect(MenuOn::ITEM_ID).is_some(),
        "Preferences's menu shows its item"
    );

    h.click(MenuOn::ITEM_ID);
    frames(&mut h, &mut d, &mut tabs, 1);
    assert_eq!(
        d.all_tabs().collect::<Vec<_>>(),
        [Tab::Main, viewer(1)],
        "the item closed the right-clicked tab"
    );
    assert!(!Menu::is_open(h.window(), chip(Tab::Preferences)));
    assert!(
        h.rect(MenuOn::ITEM_ID).is_none(),
        "the menu closed with its pick"
    );

    tabs.0 = viewer(1);
    let at = h
        .rect(chip(viewer(1)))
        .expect("the viewer chip arranged")
        .center();
    h.right_click(at);
    frames(&mut h, &mut d, &mut tabs, 1);
    assert!(Menu::is_open(h.window(), chip(viewer(1))));
    let group = d.primary().id;
    split_off(&mut d, viewer(1), group, SplitSide::Right);
    frames(&mut h, &mut d, &mut tabs, 1);
    let group = d.find_tab(viewer(1)).expect("the tab moved").group;
    let moved = TabStrip::chip_id(
        DockView::strip_id(DOCK, group),
        TabKey::from_hash(viewer(1)),
    );
    for chip in [chip(viewer(1)), moved] {
        assert!(!Menu::is_open(h.window(), chip));
    }
    assert!(
        h.rect(MenuOn::ITEM_ID).is_none(),
        "a menu whose tab the app moved closes"
    );

    let at = h.rect(moved).expect("the moved chip arranged").center();
    h.right_click(at);
    frames(&mut h, &mut d, &mut tabs, 1);
    assert!(Menu::is_open(h.window(), moved));
    d.retain_tabs(|tab| tab != viewer(1));
    frames(&mut h, &mut d, &mut tabs, 1);
    assert!(!Menu::is_open(h.window(), moved));
    assert!(
        h.rect(MenuOn::ITEM_ID).is_none(),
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

    fn body(&mut self, _: &mut Ui<OverlayClose>, _: Tab, _: Option<Size>) {}
}

/// The tab a drag carries, as the dock keeps it.
fn carried<A: 'static>(h: &Harness<A>) -> Option<Tab> {
    h.state::<TabDrag<Tab>>(DOCK)?.carry.carried()
}

/// Esc ends a chip drag where the dock records, at the window's root and inside a dialog, and is
/// the strip's own: the dialog stays, from the frame after the drag started on, and the next Esc
/// closes it. It also ends a drag the focus has moved away from.
#[test]
fn escape_ends_a_chip_drag_at_the_root_and_inside_a_dialog() {
    use crate::widgets::modal::Modal;
    use palantir_core::Key;

    /// Whether the dialog closed.
    fn frame(h: &mut Harness<OverlayClose>, d: &DockState<Tab>, dialog: bool) -> bool {
        h.frame(|ui| {
            if !dialog {
                DockView::new(d).id(DOCK).show(ui, &mut InDialog);
                return;
            }
            Modal::new()
                .id(WidgetId::from_hash("dialog"))
                .show(ui, |ui| {
                    Panel::zstack()
                        .auto_id()
                        .size((600.0, 300.0))
                        .show(ui, |ui| {
                            DockView::new(d).id(DOCK).show(ui, &mut InDialog);
                        });
                })
                .on_close(ui, |how| how);
        });
        !h.take_actions().is_empty()
    }

    for (dialog, moved) in [(false, false), (false, true), (true, false)] {
        let d = seeded();
        let mut h = harness_kit::acting(UVec2::new(800, 400));
        frame(&mut h, &d, dialog);
        let strip = DockView::strip_id(DOCK, d.primary().id);
        let chip = TabStrip::chip_id(strip, TabKey::from_hash(Tab::Preferences));
        let at = h.rect(chip).expect("the chip is arranged").center();
        h.press(at, PointerButton::Left);
        frame(&mut h, &d, dialog);
        h.drag_to(at + Vec2::new(0.0, 60.0));
        frame(&mut h, &d, dialog);
        assert_eq!(
            carried(&h),
            Some(Tab::Preferences),
            "dialog {dialog}: carried"
        );
        if moved {
            h.command(UiCommands::clear_focus);
            frame(&mut h, &d, dialog);
        }

        h.key(Key::Escape);
        let closed = frame(&mut h, &d, dialog);
        assert_eq!(carried(&h), None, "dialog {dialog}: Esc ends the drag");
        assert!(!closed, "the dialog stays");
        h.release(PointerButton::Left);
        frame(&mut h, &d, dialog);
        h.key(Key::Escape);
        assert_eq!(frame(&mut h, &d, dialog), dialog, "the next Esc");
    }
}

/// A tab an operation moves to another group mid-drag ends its carry, as the chip that held the
/// pointer is gone, and the release moves nothing; one reordered in its strip stays carried.
#[test]
fn a_tab_moved_to_another_group_mid_drag_ends_its_carry() {
    let group = seeded().primary().id;
    let split = DockDrop::Split {
        group,
        side: SplitSide::Right,
        size: SplitSize::HALF,
    };
    for (to, stays) in [(split, false), (DockDrop::Join { group, idx: 3 }, true)] {
        let mut d = seeded();
        let mut h = harness_kit::acting(SURFACE);
        frames(&mut h, &mut d, &mut Labels, 1);
        let tab = Tab::Preferences;
        let chip = TabStrip::chip_id(DockView::strip_id(DOCK, group), TabKey::from_hash(tab));
        let at = h.center(chip);
        h.press(at, PointerButton::Left);
        h.drag_to(at + Vec2::new(0.0, 200.0));
        frames(&mut h, &mut d, &mut Labels, 1);
        assert_eq!(carried(&h), Some(tab), "premise");

        d.apply(DockOperation::MoveTab { tab, to });
        frames(&mut h, &mut d, &mut Labels, 1);
        assert_eq!(carried(&h), stays.then_some(tab), "{to:?}");
        if !stays {
            h.release(PointerButton::Left);
            assert_eq!(frames(&mut h, &mut d, &mut Labels, 1), [], "nothing moves");
        }
    }
}

/// A tab dropped on the pane's right wedge splits it, and one its application keeps in place is not
/// carried and moves nothing.
#[test]
fn only_a_draggable_tab_moves() {
    fn drop_right(
        mut tabs: impl DockTabs<Tab = Tab, Action = DockOperation<Tab>>,
    ) -> Vec<DockOperation<Tab>> {
        let mut d = seeded();
        let mut h = harness_kit::acting(SURFACE);
        frames(&mut h, &mut d, &mut tabs, 1);
        let strip = DockView::strip_id(DOCK, d.primary().id);
        h.press(
            TabStrip::chip_id(strip, TabKey::from_hash(Tab::Preferences)),
            PointerButton::Left,
        );
        h.drag_to(Vec2::new(SURFACE.x as f32 - 4.0, 200.0));
        frames(&mut h, &mut d, &mut tabs, 1);
        h.release(PointerButton::Left);
        frames(&mut h, &mut d, &mut tabs, 1)
    }
    let to = DockDrop::Split {
        group: seeded().primary().id,
        side: SplitSide::Right,
        size: SplitSize::HALF,
    };
    let tab = Tab::Preferences;
    assert_eq!(drop_right(Labels), [DockOperation::MoveTab { tab, to }]);
    assert_eq!(drop_right(Fixed), []);
}

/// A chip drag's carried tab is kept on the dock's own id and leaves with it.
#[test]
fn a_carried_tab_leaves_with_the_dock() {
    let mut d = seeded();
    let mut h = harness_kit::acting(UVec2::new(400, 200));
    frames(&mut h, &mut d, &mut Labels, 1);
    let strip = DockView::strip_id(DOCK, d.primary().id);
    let at = h.center(TabStrip::chip_id(
        strip,
        TabKey::from_hash(Tab::Preferences),
    ));
    h.press(at, PointerButton::Left);
    h.drag_to(at + Vec2::new(0.0, 60.0));
    frames(&mut h, &mut d, &mut Labels, 1);
    assert_eq!(carried(&h), Some(Tab::Preferences));
    h.frame(|_| {});
    assert_eq!(carried(&h), None, "and leaves with the dock");
}

/// The builder sets no size the caller did not: `show` lays the fill under the caller's.
#[test]
fn a_new_dock_view_has_no_authored_size() {
    let d = DockState::new(Tab::Main);
    let mut view = DockView::new(&d);
    assert_eq!(view.configure().authored().width(), None);
    assert_eq!(view.configure().authored().height(), None);
}

/// `tabs_style` restyles every pane's strip and `menu_style` the tab menus: a chip padding 5 px
/// taller on each edge makes the strip 2 × 5 taller, and a menu padding 9 px wider on each edge
/// makes the tab menu 2 × 9 taller.
#[test]
fn the_dock_restyles_its_strips_and_tab_menus() {
    let measure = |styled: bool| {
        let d = seeded();
        let mut tabs = MenuOn(Tab::Preferences);
        let mut strips = Theme::stock(ColorScheme::Dark).widgets.tabs;
        strips.chip_padding = strips.chip_padding + Spacing::new(0.0, 5.0, 0.0, 5.0);
        let mut menu = Theme::stock(ColorScheme::Dark).widgets.menu;
        menu.padding = menu.padding + Spacing::all(9.0);
        let strip = DockView::strip_id(DOCK, d.primary().id);
        let chip = TabStrip::chip_id(strip, TabKey::from_hash(Tab::Preferences));
        let mut h = harness_kit::acting(SURFACE);
        let mut scene = |ui: &mut Ui<DockOperation<Tab>>| {
            DockView::new(&d)
                .id(DOCK)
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
    let mut h = harness_kit::acting(SURFACE);
    for (width, widths) in [(600, [178.5, 120.0]), (1000, [378.5, 120.0])] {
        h.resize(UVec2::new(width, SURFACE.y));
        for _ in 0..2 {
            frames(&mut h, &mut d, &mut Labels, 1);
        }
        let pane = |group: TabGroupId| {
            h.layout_rect(DockView::pane_id(DOCK, group))
                .unwrap()
                .size
                .w
        };
        assert_eq!([pane(primary), pane(preferences)], widths, "{width}");
    }
}

/// Keyboard focus and the focused group move together, whichever moved: a press in a pane focuses
/// its group ahead of the record, and an operation that focuses another group takes the keyboard
/// focus there. With the focus outside the dock an operation takes none.
#[test]
fn keyboard_focus_and_the_focused_group_move_together() {
    let outside = WidgetId::from_hash("outside");
    let [item, inert] = ["overlay-item", "overlay-inert"].map(WidgetId::from_hash);
    let overlay = Cell::new(false);
    let run = |h: &mut Docks, d: &mut DockState<Tab>| {
        h.frame_moving(d, |ui, d| {
            Panel::vstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
                Panel::hstack()
                    .id(outside)
                    .size((Sizing::FILL, 20.0))
                    .focusable(true)
                    .show(ui, |_| {});
                DockView::new(d)
                    .id(DOCK)
                    .show(ui, &mut Labels)
                    .on_event(ui, |operation| operation);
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
        })
    };
    let mut d = seeded();
    let left = d.primary().id;
    split_off(&mut d, viewer(1), left, SplitSide::Right);
    let right = d.focused();
    let focus = |group: TabGroupId| DockOperation::FocusGroup { group };
    let content = |h: &Docks, group: TabGroupId| h.center(DockView::content_id(DOCK, group));
    // The dock's group and the keyboard focus are at `group`, and stay as nothing moves.
    let settled = |h: &mut Docks, d: &mut DockState<Tab>, group: TabGroupId, label: &str| {
        for frame in 0..3 {
            assert_eq!(d.focused(), group, "{label}, {frame}");
            assert_eq!(
                h.window().focused(),
                Some(DockView::pane_id(DOCK, group)),
                "{label}, {frame}"
            );
            assert_eq!(run(h, d), [], "{label}, {frame}");
        }
    };

    let mut h = harness_kit::acting(SURFACE);
    run(&mut h, &mut d);
    let activate = DockOperation::ActivateTab { tab: viewer(1) };

    h.click(content(&h, left));
    assert_eq!(run(&mut h, &mut d), [focus(left)], "a press");
    settled(&mut h, &mut d, left, "a press");
    d.apply(activate);
    run(&mut h, &mut d);
    settled(&mut h, &mut d, right, "an operation");
    h.click(content(&h, left));
    assert_eq!(run(&mut h, &mut d), [focus(left)], "the next press");
    settled(&mut h, &mut d, left, "the next press");
    h.command(|commands| commands.focus(DockView::pane_id(DOCK, right)));
    assert_eq!(run(&mut h, &mut d), [focus(right)], "the app's own");
    settled(&mut h, &mut d, right, "the app's own");

    // A chip dropped on the other pane, and on a wedge that makes a pane: its group takes the
    // focus.
    let carry = |h: &mut Docks, d: &mut DockState<Tab>, from: TabGroupId, to: Vec2| {
        h.press(
            TabStrip::chip_id(
                DockView::strip_id(DOCK, from),
                TabKey::from_hash(Tab::Preferences),
            ),
            PointerButton::Left,
        );
        h.drag_to(to);
        run(h, d);
        h.release(PointerButton::Left);
        run(h, d);
        d.find_tab(Tab::Preferences).unwrap().group
    };
    let onto = content(&h, right);
    assert_eq!(carry(&mut h, &mut d, left, onto), right);
    settled(&mut h, &mut d, right, "a drop");
    let bottom = h.rect(DockView::content_id(DOCK, right)).unwrap();
    let onto = Vec2::new(bottom.center().x, bottom.max().y - 4.0);
    let split = carry(&mut h, &mut d, right, onto);
    assert!(split != left && split != right, "premise: a new pane");
    settled(&mut h, &mut d, split, "a drop on a wedge");

    // An operation made from an overlay that took the focus, as a pick in a menu, stands when the
    // overlay closes and gives the focus back to the pane it came from. The dock sees the overlay's
    // item take it or not, as the frame that shows the overlay is the first to focus it; a press on
    // a part of the overlay that takes none leaves none.
    for taken in ["by the item", "with the overlay", "by none"] {
        h.click(content(&h, left));
        run(&mut h, &mut d);
        overlay.set(true);
        match taken {
            "by the item" => {
                run(&mut h, &mut d);
                h.command(|commands| commands.focus(item));
                run(&mut h, &mut d);
            }
            "with the overlay" => {
                h.command(|commands| commands.focus(item));
                run(&mut h, &mut d);
            }
            _ => {
                run(&mut h, &mut d);
                h.click(inert);
                run(&mut h, &mut d);
            }
        }
        let holder = (taken != "by none").then_some(item);
        assert_eq!(h.window().focused(), holder, "{taken}");
        assert_eq!(d.focused(), left, "{taken}: premise");
        d.apply(activate);
        assert_eq!(run(&mut h, &mut d), [], "{taken}");
        overlay.set(false);
        run(&mut h, &mut d);
        run(&mut h, &mut d);
        settled(&mut h, &mut d, right, taken);
    }

    h.click(content(&h, left));
    run(&mut h, &mut d);
    h.command(|commands| commands.focus(outside));
    run(&mut h, &mut d);
    d.apply(activate);
    assert_eq!(run(&mut h, &mut d), []);
    assert_eq!(h.window().focused(), Some(outside));
    assert_eq!(d.focused(), right);
}

/// An app that drops the operation of a press keeps its group, and the keyboard focus goes back to
/// it.
#[test]
fn a_refused_focus_goes_back_to_the_focused_pane() {
    let mut d = seeded();
    let left = d.primary().id;
    split_off(&mut d, viewer(1), left, SplitSide::Right);
    let right = d.focused();
    let mut h = harness_kit::acting(SURFACE);
    let run = |h: &mut Docks| {
        h.frame(|ui| {
            DockView::new(&d)
                .id(DOCK)
                .show(ui, &mut Labels)
                .on_event(ui, |operation| operation);
        });
        h.take_actions()
    };
    run(&mut h);
    for _ in 0..2 {
        h.click(h.center(DockView::content_id(DOCK, left)));
        assert_eq!(run(&mut h), [DockOperation::FocusGroup { group: left }]);
        assert_eq!(h.window().focused(), Some(DockView::pane_id(DOCK, right)));
        assert_eq!(run(&mut h), []);
    }
}

/// [`Labels`], each body a list whose scroll offset it reports, and sets where asked.
#[derive(Debug, Default)]
struct Lists {
    set: Option<f32>,
    shown: Vec<(Tab, f32)>,
}

impl DockTabs for Lists {
    type Tab = Tab;

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui<DockOperation<Tab>>, tab: Tab, _size: Option<Size>) {
        let shown = Scroll::vertical()
            .id_salt("list")
            .size(Sizing::FILL)
            .show(ui, |ui| {
                Block::new().id_salt("tall").size((20.0, 2000.0)).show(ui);
            });
        let id = shown.id;
        if let Some(offset) = self.set {
            ui.with_state::<ScrollState, _>(id, |_, state| {
                state.set_offset(Vec2::new(0.0, offset));
            });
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
    let mut h = harness_kit::acting(SURFACE);
    let mut shown = |d: &mut DockState<Tab>, set: Option<f32>| {
        let mut tabs = Lists {
            set,
            ..Lists::default()
        };
        frames(&mut h, d, &mut tabs, 1);
        tabs.shown.clear();
        frames(&mut h, d, &mut tabs, 1);
        tabs.shown
    };
    let active = d.primary().active_tab();
    assert_eq!(shown(&mut d, Some(100.0)), [(active, 100.0)]);

    split_off(&mut d, active, primary, SplitSide::Right);
    let other = group_of(&d, primary).active_tab();
    assert_ne!(other, active, "premise");
    assert_eq!(shown(&mut d, None), [(other, 0.0), (active, 100.0)]);

    d.apply(DockOperation::MoveTab {
        tab: active,
        to: DockDrop::Join {
            group: primary,
            idx: 0,
        },
    });
    assert_eq!(shown(&mut d, None), [(active, 100.0)]);
    d.apply(DockOperation::ActivateTab { tab: other });
    assert_eq!(shown(&mut d, None), [(other, 0.0)]);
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

    type Action = DockOperation<Tab>;

    fn label(&mut self, ui: &mut Recorder, tab: Tab) -> InternedStr {
        Labels.label(ui, tab)
    }

    fn body(&mut self, ui: &mut Ui<DockOperation<Tab>>, tab: Tab, _size: Option<Size>) {
        Block::new()
            .id(Self::field(tab))
            .size(20.0)
            .focusable(true)
            .show(ui);
    }
}

/// Keyboard focus in a body goes to its pane as the pane shows another tab, activated or left as
/// the active one closes. A tab moved to another pane keeps the focus in its body, whether the pane
/// it leaves stays or goes.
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
    let pane = Some(DockView::pane_id(DOCK, primary));
    let field = Some(Fields::field(viewer(1)));
    let join = DockOperation::MoveTab {
        tab: viewer(1),
        to: DockDrop::Join {
            group: primary,
            idx: 0,
        },
    };
    for (operations, want) in [
        (&[DockOperation::ActivateTab { tab: Tab::Main }][..], pane),
        (&[DockOperation::CloseTab { tab: viewer(1) }], pane),
        (&[split(viewer(1), primary)], field),
        (&[split(viewer(1), primary), join], field),
    ] {
        let mut d = d.clone();
        let mut h = harness_kit::acting(SURFACE);
        frames(&mut h, &mut d, &mut Fields, 1);
        h.command(|commands| commands.focus(Fields::field(viewer(1))));
        frames(&mut h, &mut d, &mut Fields, 1);
        for &operation in operations {
            assert_eq!(h.window().focused(), field, "premise, {operation:?}");
            d.apply(operation);
            frames(&mut h, &mut d, &mut Fields, 3);
        }
        assert_eq!(h.window().focused(), want, "{operations:?}");
        let group = match d.find_tab(viewer(1)) {
            Some(at) if want == field => at.group,
            _ => primary,
        };
        assert_eq!(d.focused(), group, "{operations:?}");
    }
}

/// Keyboard focus does not go with the pane that held it: whichever way its last tab closes, the
/// focused group's pane takes it, also in a dock inside an overlay. Focus elsewhere stays.
#[test]
fn a_closed_pane_hands_its_keyboard_focus_to_the_focused_one() {
    let outside = WidgetId::from_hash("outside");
    for (in_overlay, by_button, held) in [
        (false, false, false),
        (false, false, true),
        (false, true, true),
        (true, false, false),
        (true, false, true),
        (true, true, true),
    ] {
        let label = format!("by its button {by_button}, held {held}, in an overlay {in_overlay}");
        let mut d = seeded();
        let left = d.primary().id;
        split_off(&mut d, viewer(1), left, SplitSide::Right);
        let right = d.focused();
        let mut h = harness_kit::themed(SURFACE, closes_shown());
        let content = |ui: &mut Ui<DockOperation<Tab>>, d: &DockState<Tab>| {
            Panel::vstack()
                .auto_id()
                .size((500.0, 300.0))
                .show(ui, |ui| {
                    Block::new()
                        .id(outside)
                        .size((Sizing::FILL, 20.0))
                        .focusable(true)
                        .show(ui);
                    DockView::new(d)
                        .id(DOCK)
                        .show(ui, &mut Labels)
                        .on_event(ui, |operation| operation);
                });
        };
        let run = |h: &mut Docks, d: &mut DockState<Tab>| {
            h.frame_moving(d, |ui, d| {
                if in_overlay {
                    Popup::new()
                        .id(WidgetId::from_hash("overlay"))
                        .anchor(Anchor::at_point(Vec2::ZERO))
                        .show(ui, |ui| content(ui, d));
                } else {
                    content(ui, d);
                }
            })
        };
        run(&mut h, &mut d);
        let focused = if held {
            DockView::pane_id(DOCK, right)
        } else {
            outside
        };
        h.command(|commands| commands.focus(focused));
        run(&mut h, &mut d);
        assert_eq!(d.focused(), right, "{label}: premise");
        if by_button {
            let strip = DockView::strip_id(DOCK, right);
            h.click(TabStrip::close_id(strip, TabKey::from_hash(viewer(1))));
        } else {
            d.apply(DockOperation::CloseTab { tab: viewer(1) });
        }
        run(&mut h, &mut d);
        assert!(d.group(right).is_none(), "{label}: premise");
        let want = if held {
            DockView::pane_id(DOCK, left)
        } else {
            outside
        };
        for _ in 0..2 {
            assert_eq!(h.window().focused(), Some(want), "{label}");
            assert_eq!(d.focused(), left, "{label}");
            run(&mut h, &mut d);
        }
    }
}
