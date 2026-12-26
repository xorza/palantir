//! Per-frame post-arrange state.
//!
//! [`CascadeEngine`](engine::CascadeEngine) updates a retained [`Cascade`]: while structure holds,
//! geometry and paint changes refresh moved rows in place; a structural change rebuilds all rows.
//! Downstream phases take `&Cascade` as their frozen-state handle.

#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod blur_plan;
pub(crate) mod cascade_input_hash;
pub(crate) mod cascade_key;
pub(crate) mod cascade_source;
mod counters;
pub(crate) mod engine;
pub(crate) mod paint;
mod paint_rect;
pub(crate) mod plane_backdrop;
pub(crate) mod plane_cascade;
pub(crate) mod rows;

use crate::cascade::cascade_key::CascadeKey;
use crate::cascade::plane_cascade::PlaneCascade;
use crate::cascade::rows::arrow_group_row::ArrowGroupRow;
use crate::cascade::rows::entry_row::EntryRow;
use crate::cascade::rows::focus_row::FocusRow;
use crate::cascade::rows::hit_row::HitRow;
use crate::cascade::rows::root_row::RootRow;
use crate::cascade::rows::scope_row::ScopeRow;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::backdrop_keys::BackdropKeys;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::tab_end::TabEnd;
use crate::scene::endpoint::Endpoint;
use crate::scene::forest::Forest;
use crate::scene::layer::Layer;
use crate::scene::per_plane::PerPlane;
use crate::scene::plane::Plane;
use crate::scene::seen_ids::ResolvedRow;
use glam::Vec2;
use std::time::Duration;

/// Read-only artifact of `CascadeEngine::run`: per-plane state ([`PlaneCascade`]) plus the
/// [`Self::by_id`] snapshot.
#[derive(Debug, Default)]
pub(crate) struct Cascade {
    pub(crate) planes: PerPlane<PlaneCascade>,
    /// One row per recorded node, node-aligned within each plane's block
    /// (`planes[p].entries_base + node.0`); planes append in paint order. Read through
    /// [`Self::entry`].
    entries: Vec<EntryRow>,
    /// Interactive rows only, in paint order, reverse-scanned by hit tests; see [`HitRow`].
    hits: Vec<HitRow>,
    /// Declared input scopes in paint order — see [`ScopeRow`].
    pub(crate) scopes: Vec<ScopeRow>,
    /// Focusable nodes in paint order — see [`FocusRow`].
    pub(crate) focus_rows: Vec<FocusRow>,
    /// Plane roots in paint order — see [`RootRow`].
    pub(crate) roots: Vec<RootRow>,
    /// Arrow groups in record order — see [`ArrowGroupRow`].
    pub(crate) arrow_groups: Vec<ArrowGroupRow>,
    /// The key of every plane's backdrops, listed after each run.
    pub(crate) backdrop_keys: BackdropKeys,
    /// The ids of the pass this cascade was built from, in resolve order: [`Self::endpoint_at`]
    /// reads a reading pass's id at its own position here first. A snapshot because
    /// `response_for` runs mid-record, after `SeenIds::pre_record` cleared `cur`, and a
    /// relayout's second pass must still see pass A's entries. Refused: a positional read of
    /// `SeenIds`' `prev`, a second owner that agreed with this one only while a flag said the
    /// cascade was last frame's.
    resolved: Vec<ResolvedRow>,
    /// `WidgetId → Endpoint` index over the recorded rows of [`Self::resolved`].
    by_id: WidgetIdMap<Endpoint>,
    /// The inputs this cascade was built from; `None` before the first run.
    pub(crate) key: Option<CascadeKey>,
}

/// Which way a Tab press moves focus: Tab forward, Shift+Tab back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabDir {
    Next,
    Prev,
}

/// The stops one Tab press may reach; see
/// [`Cascade::next_tab_stop`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabDomain {
    Root(WidgetId),
    Main,
    /// The stops recorded under one widget: an arrow group, or an overlay focus enters.
    Within(WidgetId),
}

/// What a press lands on: the topmost clickable row under the point, and the topmost focusable
/// one that is it, an ancestor of it, or above it, from a single reverse scan. A focusable widget
/// the press target covers takes nothing, as the press does not reach it. A disabled row absorbs
/// the press, so `focus` is whatever sat above it, `None` if nothing did.
#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct PressTargets {
    pub(crate) click: Option<PressTarget>,
    pub(crate) focus: Option<WidgetId>,
}

/// The widget a press lands on, and what it senses, which decides whether the press may drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PressTarget {
    pub(crate) id: WidgetId,
    pub(crate) sense: Sense,
}

/// Topmost interactive row under a point for each independent sense filter
/// (hover, each wheel axis, pinch), from one reverse scan.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HitTargets {
    pub(crate) hover: Option<WidgetId>,
    pub(crate) scroll: ScrollTargets,
    /// Apart from scroll, so a widget can pan without pinch-zooming.
    pub(crate) pinch: Option<WidgetId>,
}

impl HitTargets {
    pub(crate) const fn any(self) -> bool {
        self.hover.is_some() || self.scroll.any() || self.pinch.is_some()
    }
}

impl Cascade {
    /// The earliest `next_wake` of a paint animation that shows on `surface`, or `None` when none
    /// wants a wake. One a clip or the surface edge hides paints nothing, so its phase flips owe
    /// no frame.
    pub(crate) fn min_paint_animation_wake(
        &self,
        forest: &Forest,
        surface: Rect,
        now: Duration,
    ) -> Option<Duration> {
        forest
            .trees
            .iter_paint_order()
            .flat_map(|(plane, tree)| {
                let arena = &self.planes[plane].paint_arena;
                tree.paint_animations
                    .entries
                    .iter()
                    .filter(move |entry| arena.shown_animation_row(entry, surface).is_some())
            })
            .filter_map(|entry| entry.animation.next_wake(now))
            .min()
    }

    pub(crate) fn hit_rows(&self) -> &[HitRow] {
        &self.hits
    }

    /// Where `id` was recorded in the latest run, as the `(plane, node)` pair layout columns are
    /// indexed by, or `None`.
    #[inline]
    pub(crate) fn endpoint(&self, id: WidgetId) -> Option<Endpoint> {
        self.by_id.get(&id).copied()
    }

    #[inline]
    pub(crate) fn contains(&self, id: WidgetId) -> bool {
        self.by_id.contains_key(&id)
    }

    /// The entry row of the widget recorded at `at`, an endpoint of the latest run.
    #[inline]
    pub(crate) fn entry(&self, at: Endpoint) -> &EntryRow {
        &self.entries[(self.planes[at.plane].entries_base + at.node.0) as usize]
    }

    /// Whether the latest run holds `id` in no hidden or collapsed subtree.
    pub(crate) fn shows(&self, id: WidgetId) -> bool {
        self.endpoint(id)
            .is_some_and(|at| !self.entry(at).invisible)
    }

    /// Where `id` stands on the surface, or `None` where the latest run holds no such widget.
    pub(crate) fn screen_rect(&self, id: WidgetId) -> Option<Rect> {
        self.endpoint(id).map(|at| self.entry(at).rect)
    }

    /// [`Self::endpoint`], answered with no probe when this cascade's pass resolved `id` at
    /// `resolved_at`, the position the reading pass resolved it at. An id names one entry of a
    /// pass, so a match there is the answer, an endpoint or none.
    #[inline]
    pub(crate) fn endpoint_at(&self, id: WidgetId, resolved_at: usize) -> Option<Endpoint> {
        match self.resolved.get(resolved_at) {
            Some(row) if row.id == id => row.endpoint,
            _ => self.endpoint(id),
        }
    }

    /// True when `descendant` sits inside `ancestor`'s subtree: same plane, within
    /// `[node, subtree_end)`. Self-inclusive; `false` if either id is missing from the latest run.
    pub(crate) fn is_within(&self, descendant: WidgetId, ancestor: WidgetId) -> bool {
        let (Some(d), Some(a)) = (self.by_id.get(&descendant), self.by_id.get(&ancestor)) else {
            return false;
        };
        d.plane == a.plane
            && d.node.0 >= a.node.0
            && d.node.0 < self.planes[a.plane].subtree_ends[a.node.idx()]
    }

    /// Interactive rows under `pos`, topmost first, by reverse scan of the paint-ordered table.
    #[inline]
    fn hits_under(&self, pos: Vec2) -> impl Iterator<Item = &HitRow> {
        self.hits
            .iter()
            .rev()
            .filter(move |row| row.rect.contains(pos))
    }

    /// Topmost row under `pos` whose `Sense` passes `filter`: what that input reaches there.
    pub(crate) fn hit_row(&self, pos: Vec2, filter: impl Fn(Sense) -> bool) -> Option<&HitRow> {
        self.hits_under(pos).find(|row| filter(row.sense))
    }

    pub(crate) fn hit_test(&self, pos: Vec2, filter: impl Fn(Sense) -> bool) -> Option<WidgetId> {
        self.hit_row(pos, filter).map(|row| row.widget_id)
    }

    /// Whether a row over `widget` at `pos`, not inside it, passes `filter`, so the input it names
    /// goes there and not to `widget`, which stands under `pos`.
    pub(crate) fn is_covered(
        &self,
        pos: Vec2,
        widget: WidgetId,
        filter: impl Fn(Sense) -> bool,
    ) -> bool {
        self.hits_under(pos)
            .take_while(|row| row.widget_id != widget)
            .any(|row| filter(row.sense) && !self.is_within(row.widget_id, widget))
    }

    /// One reverse walk finding the topmost hover, scroll and pinch targets;
    /// [`Self::hit_test_press`] is the press twin. The walk stops once all slots are filled.
    pub(crate) fn hit_test_targets(&self, pos: Vec2) -> HitTargets {
        let mut targets = HitTargets::default();
        for row in self.hits_under(pos) {
            if targets.hover.is_none() && Sense::hovers(row.sense) {
                targets.hover = Some(row.widget_id);
            }
            if targets.scroll.x.is_none() && row.sense.contains(Sense::SCROLL_X) {
                targets.scroll.x = Some(row.widget_id);
            }
            if targets.scroll.y.is_none() && row.sense.contains(Sense::SCROLL_Y) {
                targets.scroll.y = Some(row.widget_id);
            }
            if targets.pinch.is_none() && Sense::pinches(row.sense) {
                targets.pinch = Some(row.widget_id);
            }
            if targets.hover.is_some()
                && targets.scroll.x.is_some()
                && targets.scroll.y.is_some()
                && targets.pinch.is_some()
            {
                break;
            }
        }
        targets
    }

    /// The press and focus targets in one reverse walk; see [`PressTargets`]. The predicates
    /// differ (`Sense::clicks` vs `HitRow::focusable`). Focus goes to the press target or a
    /// focusable ancestor of it, and a disabled target ends both.
    pub(crate) fn hit_test_press(&self, pos: Vec2) -> PressTargets {
        let mut targets = PressTargets::default();
        for row in self.hits_under(pos) {
            if targets.click.is_none() && Sense::clicks(row.sense) {
                targets.click = Some(PressTarget {
                    id: row.widget_id,
                    sense: row.sense,
                });
                if row.disabled {
                    break;
                }
            }
            if targets.focus.is_none()
                && row.focusable
                && targets
                    .click
                    .is_none_or(|click| self.is_within(click.id, row.widget_id))
            {
                targets.focus = Some(row.widget_id);
            }
            if targets.click.is_some() && targets.focus.is_some() {
                break;
            }
        }
        targets
    }

    /// The stop a Tab press moves focus to from `focused`, or `None` when `domain` holds no stop.
    /// Order is ascending `idx`, ties in record order; `Next`/`Prev` wrap. A `focused` outside the
    /// domain enters at the first stop, or the last going back; one in it that is no stop goes on
    /// from where it stands, as HTML's [sequential focus navigation starting
    /// point](https://html.spec.whatwg.org/multipage/interaction.html#sequential-focus-navigation-starting-point).
    pub(crate) fn next_tab_stop(
        &self,
        domain: TabDomain,
        focused: Option<WidgetId>,
        dir: TabDir,
    ) -> Option<WidgetId> {
        let cur = focused.and_then(|id| {
            self.rows_in(domain)
                .find(|(_, row)| row.id == id)
                .map(|(key, _)| key)
        });
        let step = cur.and_then(|from| match dir {
            TabDir::Next => self
                .stops_in(domain)
                .filter(|&(key, _)| key > from)
                .min_by_key(|&(key, _)| key),
            TabDir::Prev => self
                .stops_in(domain)
                .filter(|&(key, _)| key < from)
                .max_by_key(|&(key, _)| key),
        });
        step.map(|(_, id)| id).or_else(|| {
            let wrap = match dir {
                TabDir::Next => TabEnd::First,
                TabDir::Prev => TabEnd::Last,
            };
            self.tab_stop_at(domain, wrap)
        })
    }

    pub(crate) fn tab_stop_at(&self, domain: TabDomain, end: TabEnd) -> Option<WidgetId> {
        let stops = self.stops_in(domain);
        match end {
            TabEnd::First => stops.min_by_key(|&(key, _)| key),
            TabEnd::Last => stops.max_by_key(|&(key, _)| key),
        }
        .map(|(_, id)| id)
    }

    /// `domain`'s Tab stops, keyed as [`Self::rows_in`] keys them.
    fn stops_in(&self, domain: TabDomain) -> impl Iterator<Item = ((i16, usize), WidgetId)> + '_ {
        self.rows_in(domain)
            .filter(|(_, row)| row.stop)
            .map(|(key, row)| (key, row.id))
    }

    /// `domain`'s focusable nodes, each keyed by its place in Tab order: ascending `idx`, ties in
    /// record order.
    fn rows_in(&self, domain: TabDomain) -> impl Iterator<Item = ((i16, usize), &FocusRow)> + '_ {
        self.focus_rows
            .iter()
            .enumerate()
            .filter(move |(_, row)| self.in_domain(domain, row))
            .map(|(pos, row)| ((row.idx, pos), row))
    }

    /// Whether Tab has anywhere to go.
    pub(crate) fn has_tab_stop(&self) -> bool {
        self.focus_rows.iter().any(|row| row.stop)
    }

    fn in_domain(&self, domain: TabDomain, row: &FocusRow) -> bool {
        match domain {
            TabDomain::Root(root) => row.root == root,
            TabDomain::Main => row.plane == Plane::MAIN,
            TabDomain::Within(ancestor) => self.is_within(row.id, ancestor),
        }
    }

    /// The plane root `id` was recorded under, or `None` when `id` is not in the latest run or its
    /// root is invisible.
    pub(crate) fn root_of(&self, id: WidgetId) -> Option<&RootRow> {
        let plane = self.endpoint(id)?.plane;
        self.roots
            .iter()
            .rev()
            .find(|row| row.plane == plane && self.is_within(id, row.id))
    }

    /// The overlay `id` sits in: its plane root, unless that root is ordinary content.
    pub(crate) fn overlay_root_of(&self, id: WidgetId) -> Option<WidgetId> {
        self.root_of(id)
            .filter(|row| row.layer != Layer::Main)
            .map(|row| row.id)
    }

    pub(crate) fn modal_root(&self) -> Option<&RootRow> {
        self.roots
            .iter()
            .rev()
            .find(|row| row.layer == Layer::Modal)
    }

    /// Whether `id` can hold focus: recorded in the latest run, focusable, and neither disabled
    /// nor invisible.
    pub(crate) fn is_focusable(&self, id: WidgetId) -> bool {
        self.endpoint(id)
            .and_then(|at| self.planes[at.plane].hit_rows[at.node.idx()])
            .is_some_and(|hit| self.hits[hit.idx()].focusable)
    }

    /// The innermost arrow group `focused` sits in, or `None`; groups are in pre-order, so the last match.
    pub(crate) fn arrow_group_of(&self, focused: WidgetId) -> Option<ArrowGroupRow> {
        self.arrow_groups
            .iter()
            .rev()
            .find(|row| self.is_within(focused, row.id))
            .copied()
    }

    /// The stops a Tab press from `focused` may reach, where `blocking` is the root of the overlay
    /// whose claim cuts the planes below it off the keyboard, by priority:
    ///
    /// - The overlay that blocks, where focus sits below it or nowhere: Tab enters what holds the
    ///   keys, though a press opened it.
    /// - A `Menu` root holding the focus traps it.
    /// - Otherwise the topmost open `Modal` traps it, pulling focus in.
    /// - Otherwise a `Popup` root holding the focus traps it, unless a dialog sits above it; one that claims nothing and does not hold focus (an autocomplete list) takes nothing.
    /// - Otherwise every stop in `Main`.
    ///
    /// Each root is read by the layer it asked for, not its plane's: a dropdown nested in a dialog records on a `Modal` plane and still traps as a popup.
    pub(crate) fn tab_domain(
        &self,
        focused: Option<WidgetId>,
        blocking: Option<WidgetId>,
    ) -> TabDomain {
        if let Some(root) = blocking
            && let Some(blocks) = self.endpoint(root)
            && focused
                .and_then(|id| self.endpoint(id))
                .is_none_or(|at| at.plane < blocks.plane)
        {
            return TabDomain::Root(root);
        }
        let modal = self.modal_root();
        if let Some(root) = focused.and_then(|id| self.root_of(id)) {
            let traps = match root.layer {
                Layer::Menu => true,
                Layer::Modal => modal == Some(root),
                Layer::Popup => modal.is_none_or(|modal| modal.plane < root.plane),
                Layer::Main | Layer::Tooltip | Layer::Debug | Layer::Pointer => false,
            };
            if traps {
                return TabDomain::Root(root.id);
            }
        }
        match modal {
            Some(root) => TabDomain::Root(root.id),
            None => TabDomain::Main,
        }
    }
}

/// What test harness assertions read; production uses the fused walks above.
#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::cascade::Cascade;
    use crate::cascade::plane_cascade::internals::OwnedPaints;
    use crate::common::content_hash::ContentHash;
    use crate::display::Display;
    use crate::layout::Layout;
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::geometry::translate_scale::TranslateScale;
    use crate::primitives::identity::widget_id::{WidgetId, WidgetIdMap};
    use crate::scene::endpoint::Endpoint;
    use crate::scene::forest::Forest;

    /// One paint row with its owning widget; what the damage oracle diffs.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(crate) struct OwnedPaint {
        pub(crate) owner: WidgetId,
        /// The row's place among its owner's, child markers counted, as a backdrop's key names it.
        pub(crate) row: u32,
        pub(crate) screen: Rect,
        pub(crate) hash: ContentHash,
        /// What the pixels follow from, taken past the row's own hash: the screen rect no clip has
        /// cut, and a text row's shaped key. Under `hash_visual`'s tolerance, as a move no pixel
        /// shows is no change.
        pub(crate) truth: ContentHash,
        pub(crate) rank: u32,
    }

    impl Cascade {
        /// The id lookup, which an oracle compares with the forest's last frame.
        pub(crate) const fn by_id(&self) -> &WidgetIdMap<Endpoint> {
            &self.by_id
        }

        /// Append every painting row with its widget in encoder draw order. Child markers are left out.
        pub(crate) fn owned_paints(
            &self,
            forest: &Forest,
            layout: &Layout,
            display: Display,
            out: &mut Vec<OwnedPaint>,
        ) {
            for (plane, tree) in forest.trees.iter_paint_order() {
                let mut walk = OwnedPaints {
                    plane: &self.planes[plane],
                    tree,
                    layout: &layout[plane],
                    display_scale: display.scale_factor(),
                    out: &mut *out,
                };
                for slot in &tree.roots {
                    walk.subtree(slot.first_node, TranslateScale::IDENTITY);
                }
            }
        }

        /// Assert this cascade equals `cold`, a full rebuild over the same forest and layout: its
        /// key, every table, and per plane every column that outlives the walk, as each node's
        /// contract reads it, each failure named after `label`. The id lookup is left out, as it
        /// snapshots the ids seen live.
        pub(crate) fn assert_same_as(&self, cold: &Self, forest: &Forest, label: &str) {
            assert_eq!(
                self.key, cold.key,
                "{label}: the key the cascade was built from"
            );
            assert_eq!(self.entries, cold.entries, "{label}: entry rows");
            assert_eq!(self.hits, cold.hits, "{label}: hit rows");
            assert_eq!(self.scopes, cold.scopes, "{label}: scope rows");
            assert_eq!(self.focus_rows, cold.focus_rows, "{label}: focus rows");
            assert_eq!(self.roots, cold.roots, "{label}: root rows");
            assert_eq!(
                self.arrow_groups, cold.arrow_groups,
                "{label}: arrow group rows"
            );
            for (plane, tree) in forest.trees.iter_paint_order() {
                let (warm, full) = (&self.planes[plane], &cold.planes[plane]);
                assert_eq!(
                    warm.entries_base, full.entries_base,
                    "{label}: {plane:?} entry base"
                );
                assert_eq!(
                    warm.backdrops, full.backdrops,
                    "{label}: {plane:?} backdrops"
                );
                for (node, id) in tree.records.widget_id().iter().enumerate() {
                    let at = || format!("{plane:?} node {node} ({id:?})");
                    assert_eq!(
                        warm.cascade_inputs[node],
                        full.cascade_inputs[node],
                        "{label}: cascade input of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.offer_classes[node],
                        full.offer_classes[node],
                        "{label}: offer class of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.subtree_paint_rects[node],
                        full.subtree_paint_rects[node],
                        "{label}: subtree paint rect of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.subtree_ends[node],
                        full.subtree_ends[node],
                        "{label}: subtree end of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.arena_hashes[node],
                        full.arena_hashes[node],
                        "{label}: arena hash of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.hit_rows[node],
                        full.hit_rows[node],
                        "{label}: hit row of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.shape_scales[node].to_bits(),
                        full.shape_scales[node].to_bits(),
                        "{label}: shape scale of {}",
                        at(),
                    );
                    assert_eq!(
                        warm.paint_arena.rows_of(node),
                        full.paint_arena.rows_of(node),
                        "{label}: paint rows of {}",
                        at(),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::cascade::Cascade;
    use crate::primitives::identity::widget_id::WidgetId;

    impl Cascade {
        /// Every interactive row's widget in paint order, for tests asserting what reached the hit table.
        pub(crate) fn hit_ids(&self) -> impl Iterator<Item = WidgetId> + '_ {
            self.hits.iter().map(|row| row.widget_id)
        }
    }
}

#[cfg(test)]
mod tests;
