//! Differential oracles: each retained result (measure cache, incremental cascade, damage diff)
//! checked against one computed from scratch, since a gate that misses an input paints stale pixels
//! silently. [`Oracle::step`] runs a frame and then all of them.

use std::cmp;
use std::mem;

use palantir_core::internals::{OwnedPaint, widget_id};
use palantir_core::parts::{
    Cascade, CascadeEngine, CascadeSource, Damage, FrameLayout, LayoutEngine, NodeId,
    PlaneBackdrop, PlaneLayout, RecordedFrame, ShapedText,
};
use palantir_core::{App, ContentHash, FrameReport, Rect};
use palantir_host::Harness;
use palantir_render::internals::repaint_scissors;

/// The previous frame's paint rows, and the scratch the next check fills.
#[derive(Debug, Default)]
pub struct Oracle {
    prev: Vec<OwnedPaint>,
    cur: Vec<OwnedPaint>,
    prev_backdrops: Vec<PlacedBackdrop>,
    cur_backdrops: Vec<PlacedBackdrop>,
    /// Whether `prev` holds a frame yet; the first checked frame has nothing to diff.
    primed: bool,
}

impl Oracle {
    /// Run exactly one frame of `record` on `h`, delivering nothing held, and every oracle over it.
    /// The oracle sees each frame of `h`: one run past it leaves changes this one's damage does
    /// not hold.
    ///
    /// # Panics
    ///
    /// When a retained result differs from its cold counterpart, the damage misses a changed row or
    /// a backdrop keeps a capture of what is no longer under it, naming `label` and the node or row.
    pub fn step<A: 'static>(
        &mut self,
        h: &mut Harness<A>,
        label: &str,
        app: &mut impl App<Action = A>,
    ) -> FrameReport {
        let recorded = h.step_recorded(app);
        self.check_frame(h, &recorded, label);
        recorded.report()
    }

    /// Run every oracle against the frame `h` just ran, recorded as `recorded`; panics as
    /// [`Self::step`].
    pub(crate) fn check_frame<A: 'static>(
        &mut self,
        h: &Harness<A>,
        recorded: &RecordedFrame,
        label: &str,
    ) {
        assert_layout_matches_cold(h, label);
        assert_cascade_matches_cold(h, label);
        self.check_damage(h, recorded, label);
    }

    /// Rows in one frame and not the other, and overlaps whose paint order flipped, must sit inside
    /// the painted damage; compared per owner as a multiset of [`RowKey`]s.
    fn check_damage<A: 'static>(&mut self, h: &Harness<A>, recorded: &RecordedFrame, label: &str) {
        self.cur.clear();
        h.ui().cascade().owned_paints(
            h.ui().forest(),
            h.ui().layout(),
            h.ui().display(),
            &mut self.cur,
        );
        self.cur_backdrops.clear();
        for (plane, _) in h.ui().forest().trees.iter_paint_order() {
            for backdrop in &h.ui().cascade().planes[plane].backdrops {
                self.cur_backdrops
                    .push(PlacedBackdrop::of(*backdrop, &self.cur));
            }
        }
        if self.primed {
            let surface = h.ui().display().logical_rect();
            let margin = repaint_scissors::cull_margin(h.ui().display().scale_factor());
            let damage: Vec<Rect> = match recorded.plan.as_ref().map(|plan| &plan.damage) {
                None => Vec::new(),
                Some(Damage::Full) => vec![surface],
                Some(Damage::Partial(collapsed)) => collapsed
                    .region
                    .iter_rects()
                    .map(|rect| rect.inflated(margin))
                    .collect(),
            };
            sort_rows(&mut self.prev);
            sort_rows(&mut self.cur);
            let RowDiff { changed, mut kept } = diff_rows(&self.prev, &self.cur);
            for (row, side) in changed {
                let Some(visible) = row.screen.intersect(surface) else {
                    continue;
                };
                assert!(
                    covered(visible, &damage),
                    "{label}: {side} paint row of {:?} at {:?} (hash {:?}) changed but lies outside \
                     this frame's damage {damage:?}",
                    row.owner,
                    row.screen,
                    row.hash,
                );
            }
            kept.sort_unstable_by_key(|pair| pair.cur_rank);
            for (later, b) in kept.iter().enumerate() {
                for a in &kept[..later] {
                    if a.prev_rank < b.prev_rank {
                        continue;
                    }
                    let Some(overlap) = a.screen.intersect(b.screen) else {
                        continue;
                    };
                    let Some(visible) = overlap.intersect(surface) else {
                        continue;
                    };
                    assert!(
                        covered(visible, &damage),
                        "{label}: rows at {:?} and {:?} swapped paint order but their overlap \
                         {visible:?} lies outside this frame's damage {damage:?}",
                        a.screen,
                        b.screen,
                    );
                }
            }
            if !matches!(
                recorded.plan.as_ref().map(|plan| &plan.damage),
                Some(Damage::Full)
            ) {
                self.check_backdrops(h, surface, label);
            }
        }
        mem::swap(&mut self.prev, &mut self.cur);
        mem::swap(&mut self.prev_backdrops, &mut self.cur_backdrops);
        self.primed = true;
    }

    /// Every backdrop a partial frame keeps the capture of must show what stood under that capture:
    /// the last frame had a backdrop of its key, and over the footprint it now reads the same rows
    /// paint before it in the same order, none of them a backdrop found stale itself. A backdrop
    /// that reads past the footprint its key had is left out, as the ledger captures it whatever
    /// the damage says. Takes both frames' rows sorted.
    fn check_backdrops<A: 'static>(&self, h: &Harness<A>, surface: Rect, label: &str) {
        let dirty = h.frames().damage().dirty_backdrops();
        for (above, placed) in self.cur_backdrops.iter().enumerate() {
            let PlaneBackdrop { key, plan, .. } = placed.backdrop;
            if dirty.contains(key) {
                continue;
            }
            let held = self
                .prev_backdrops
                .iter()
                .find(|held| held.backdrop.key == key);
            let Some(held) = held else {
                panic!("{label}: backdrop {key:?} is new and not stale");
            };
            let Some(read) = placed.backdrop.footprint.intersect(surface) else {
                continue;
            };
            let covered = held.backdrop.footprint.intersect(surface);
            if held.backdrop.plan != plan
                || covered.is_none_or(|covered| covered.union(read) != covered)
            {
                continue;
            }
            for below in &self.cur_backdrops[..above] {
                assert!(
                    !dirty.contains(below.backdrop.key)
                        || !below.backdrop.rect.intersects(placed.backdrop.footprint),
                    "{label}: backdrop {key:?} reads {:?}, which is stale, and is not stale itself",
                    below.backdrop.key,
                );
            }
            let (was, is) = (held.under(&self.prev, read), placed.under(&self.cur, read));
            let RowDiff { changed, mut kept } = diff_rows(&was, &is);
            assert!(
                changed.is_empty(),
                "{label}: backdrop {key:?} is not stale, but the rows under it changed: {changed:?}"
            );
            kept.sort_unstable_by_key(|pair| pair.cur_rank);
            for (later, b) in kept.iter().enumerate() {
                for a in &kept[..later] {
                    let overlap = a.screen.intersect(b.screen);
                    assert!(
                        a.prev_rank < b.prev_rank
                            || !overlap.is_some_and(|overlap| shows(overlap, read)),
                        "{label}: backdrop {key:?} is not stale, but the rows at {:?} and {:?} \
                         swapped under it",
                        a.screen,
                        b.screen,
                    );
                }
            }
        }
    }
}

/// A backdrop and its own row's rank among its frame's.
#[derive(Clone, Copy, Debug)]
struct PlacedBackdrop {
    backdrop: PlaneBackdrop,
    rank: u32,
}

impl PlacedBackdrop {
    fn of(backdrop: PlaneBackdrop, rows: &[OwnedPaint]) -> Self {
        let own = rows
            .iter()
            .find(|row| row.owner == backdrop.key.owner && row.row == backdrop.key.shape)
            .expect("a listed backdrop paints a row");
        Self {
            backdrop,
            rank: own.rank,
        }
    }

    /// The rows of `rows`, its frame's, that paint before it and show in `read`.
    fn under(&self, rows: &[OwnedPaint], read: Rect) -> Vec<OwnedPaint> {
        rows.iter()
            .filter(|row| row.rank < self.rank && shows(row.screen, read))
            .copied()
            .collect()
    }
}

/// Whether `rect` covers some of `within`.
fn shows(rect: Rect, within: Rect) -> bool {
    rect.intersect(within)
        .is_some_and(|shown| !shown.is_paint_empty())
}

/// Lay `h`'s forest out again with a cold engine, no measure cache and no last run, and assert
/// every plane's result equals the last frame's: each node's arranged rect, scroll content and
/// content floor, and each shaped run's extent and buffer key, as a stale measure can arrange at
/// the right rect while it paints the text it was shaped to. `label` names the failure.
pub(crate) fn assert_layout_matches_cold<A: 'static>(h: &Harness<A>, label: &str) {
    let mut engine = LayoutEngine::new(h.ui().shaper().clone());
    let mut cold = FrameLayout::default();
    engine.run(h.ui().forest(), h.ui().display().logical_rect(), &mut cold);
    for (plane, tree) in h.ui().forest().trees.iter_paint_order() {
        let (warm, cold) = (&h.ui().layout()[plane], &cold[plane]);
        assert_eq!(
            warm.nowhere, cold.nowhere,
            "{label}: {plane:?}: what was put nowhere"
        );
        for (node, id) in tree.cur.nodes.widget_id().iter().enumerate() {
            let at = || format!("{label}: {plane:?} node {node} ({id:?})");
            assert_eq!(warm.rect[node], cold.rect[node], "rect of {}", at());
            assert_eq!(
                warm.scroll_content[node],
                cold.scroll_content[node],
                "scroll content of {}",
                at(),
            );
            assert_eq!(
                warm.content_floors()[node],
                cold.content_floors()[node],
                "content floor of {}",
                at(),
            );
            let runs = |layout: &PlaneLayout| {
                layout
                    .node_texts(tree, NodeId(node as u32))
                    .iter()
                    .map(|shaped: &ShapedText| (shaped.extent, shaped.key))
                    .collect::<Vec<_>>()
            };
            assert_eq!(runs(warm), runs(cold), "shaped text of {}", at());
        }
    }
}

/// Rebuild the cascade in full over the frame's layout and assert the retained one equals it; the
/// layout oracle reports layout disagreements.
fn assert_cascade_matches_cold<A: 'static>(h: &Harness<A>, label: &str) {
    let mut cold = Cascade::default();
    CascadeEngine::default().run(
        CascadeSource {
            forest: h.ui().forest(),
            layout: h.ui().layout(),
            display: h.ui().display(),
            font_epoch: h.ui().font_epoch(),
        },
        &mut cold,
    );
    h.ui()
        .cascade()
        .assert_same_as(&cold, h.ui().forest(), label);
    assert_eq!(
        *h.ui().cascade().by_id(),
        h.ui().forest().ids.last_frame(),
        "{label}: id lookup"
    );
}

fn sort_rows(rows: &mut [OwnedPaint]) {
    rows.sort_unstable_by_key(row_key);
}

/// The order two frames' rows merge in: owner, content by the cascade's hash and by
/// [`OwnedPaint::truth`], exact screen rect.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RowKey {
    owner: ContentHash,
    hash: ContentHash,
    truth: ContentHash,
    screen: [u32; 4],
}

const fn row_key(row: &OwnedPaint) -> RowKey {
    RowKey {
        owner: widget_id::as_hash(row.owner),
        hash: row.hash,
        truth: row.truth,
        screen: [
            row.screen.min.x.to_bits(),
            row.screen.min.y.to_bits(),
            row.screen.size.w.to_bits(),
            row.screen.size.h.to_bits(),
        ],
    }
}

/// A row in both frames, with its place in each frame's paint order.
#[derive(Debug)]
struct KeptRow {
    screen: Rect,
    prev_rank: u32,
    cur_rank: u32,
}

#[derive(Debug)]
struct RowDiff<'a> {
    changed: Vec<(&'a OwnedPaint, &'static str)>,
    kept: Vec<KeptRow>,
}

/// Merge two sorted multisets of rows.
fn diff_rows<'a>(prev: &'a [OwnedPaint], cur: &'a [OwnedPaint]) -> RowDiff<'a> {
    let mut diff = RowDiff {
        changed: Vec::new(),
        kept: Vec::new(),
    };
    let (mut i, mut j) = (0, 0);
    while i < prev.len() || j < cur.len() {
        match (prev.get(i), cur.get(j)) {
            (Some(a), Some(b)) => match row_key(a).cmp(&row_key(b)) {
                cmp::Ordering::Equal => {
                    diff.kept.push(KeptRow {
                        screen: b.screen,
                        prev_rank: a.rank,
                        cur_rank: b.rank,
                    });
                    i += 1;
                    j += 1;
                }
                cmp::Ordering::Less => {
                    diff.changed.push((a, "previous"));
                    i += 1;
                }
                cmp::Ordering::Greater => {
                    diff.changed.push((b, "current"));
                    j += 1;
                }
            },
            (Some(a), None) => {
                diff.changed.push((a, "previous"));
                i += 1;
            }
            (None, Some(b)) => {
                diff.changed.push((b, "current"));
                j += 1;
            }
            (None, None) => unreachable!("the loop condition admits one side"),
        }
    }
    diff
}

/// Whether `rect` lies inside the union of `cover`, exactly.
fn covered(rect: Rect, cover: &[Rect]) -> bool {
    if rect.size.w <= 0.0 || rect.size.h <= 0.0 {
        return true;
    }
    let Some((first, rest)) = cover.split_first() else {
        return false;
    };
    let Some(overlap) = rect.intersect(*first) else {
        return covered(rect, rest);
    };
    let (x0, y0, x1, y1) = (rect.min.x, rect.min.y, rect.max().x, rect.max().y);
    let (ox0, oy0, ox1, oy1) = (
        overlap.min.x,
        overlap.min.y,
        overlap.max().x,
        overlap.max().y,
    );
    let pieces = [
        Rect::new(x0, y0, x1 - x0, oy0 - y0),
        Rect::new(x0, oy1, x1 - x0, y1 - oy1),
        Rect::new(x0, oy0, ox0 - x0, oy1 - oy0),
        Rect::new(ox1, oy0, x1 - ox1, oy1 - oy0),
    ];
    pieces.into_iter().all(|piece| covered(piece, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_is_exact_over_a_union() {
        let left = Rect::new(0.0, 0.0, 50.0, 100.0);
        let right = Rect::new(50.0, 0.0, 50.0, 100.0);
        let whole = Rect::new(0.0, 0.0, 100.0, 100.0);
        assert!(covered(whole, &[left, right]), "two halves cover the whole");
        assert!(!covered(whole, &[left]), "one half does not");
        assert!(!covered(whole, &[]), "nothing covers nothing but empty");
        assert!(
            covered(Rect::new(10.0, 10.0, 0.0, 5.0), &[]),
            "an empty rect is covered"
        );
        let gap = Rect::new(52.0, 0.0, 48.0, 100.0);
        assert!(!covered(whole, &[left, gap]), "a 2 px seam is uncovered");
    }
}
