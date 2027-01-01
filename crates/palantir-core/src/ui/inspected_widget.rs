//! [`InspectedWidget`]: the last frame's interactive widgets, as a test or an agent reads them.

use crate::cascade::Cascade;
use crate::cascade::plane_cascade::PlaneCascade;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::{WidgetId, WidgetIdSet};
use crate::primitives::input::sense::Sense;
use crate::scene::forest::Forest;
use crate::scene::tree::Tree;
use crate::shape::record::ShapeRecord;
use crate::shape::record_store::RecordStore;
use crate::ui::shown_frame::ShownFrame;

/// One widget of the last frame that senses the pointer or takes focus.
#[derive(Clone, Debug, PartialEq)]
pub struct InspectedWidget {
    /// The widget, as its `Response` names it.
    pub id: WidgetId,
    /// The visible screen rect: after transforms, cut by the ancestors' clips.
    pub rect: Rect,
    /// The pointer interactions it takes, as the hit test reads them.
    pub sense: Sense,
    /// Whether a press or Tab can focus it.
    pub focusable: bool,
    /// Disabled itself or under a disabled ancestor.
    pub disabled: bool,
    /// The ancestors' clips hide all of it, so no pointer reaches it.
    pub clipped: bool,
    /// The text its subtree paints, in record order joined by a space, clipped or not. Hidden or
    /// collapsed descendants, and those a panel put nowhere, are left out, as CSS's
    /// `visibility: hidden` leaves an element out of `innerText`; a nested listed widget's text is
    /// its own.
    pub text: String,
}

impl InspectedWidget {
    /// Every interactive widget of the frame `cascade` was built from, in paint order, into `out`.
    pub(crate) fn collect(forest: &Forest, cascade: &Cascade, out: &mut Vec<Self>) {
        out.clear();
        let rows = &cascade.hits;
        let listed: WidgetIdSet = rows.iter().map(|row| row.widget_id).collect();
        out.extend(rows.iter().map(|row| {
            let endpoint = cascade
                .endpoint(row.widget_id)
                .expect("a hit row's widget was recorded this frame");
            Self {
                id: row.widget_id,
                rect: row.rect,
                sense: row.sense,
                focusable: row.focusable,
                disabled: row.disabled,
                clipped: row.rect.is_paint_empty(),
                text: own_text(
                    &forest.trees[endpoint.plane],
                    &cascade.planes[endpoint.plane],
                    &forest.record_store,
                    endpoint.node.idx(),
                    &listed,
                ),
            }
        }));
    }
}

/// The visible interactive widgets of `frame` whose text holds `filter`, ignoring
/// case, in paint order.
pub fn visible(frame: ShownFrame<'_>, filter: Option<&str>) -> Vec<InspectedWidget> {
    let mut widgets = Vec::new();
    frame.inspect(&mut widgets);
    let filter = filter.map(str::to_lowercase);
    widgets.retain(|widget| {
        !widget.clipped
            && filter
                .as_deref()
                .is_none_or(|filter| widget.text.to_lowercase().contains(filter))
    });
    widgets
}

/// The text shapes under node `root`, leaving out the subtrees of the listed widgets inside it and
/// of the descendants that do not paint. `root` paints.
fn own_text(
    tree: &Tree,
    cascade: &PlaneCascade,
    store: &RecordStore,
    root: usize,
    listed: &WidgetIdSet,
) -> String {
    let ids = tree.cur.nodes.widget_id();
    let spans = tree.cur.nodes.shape_span();
    let end = tree.subtree_end_of(root);
    // The shape spans of the nearest skipped descendants, ascending: pre-order puts a node's span
    // after its earlier siblings' and inside its parent's.
    let mut skipped = Vec::new();
    let mut node = root + 1;
    while node < end {
        if listed.contains(&ids[node]) || cascade.cascade_inputs[node].invisible() {
            skipped.push(spans[node].range());
            node = tree.subtree_end_of(node);
        } else {
            node += 1;
        }
    }
    let mut text = String::new();
    let mut skip = skipped.iter().peekable();
    for idx in spans[root].range() {
        while skip.next_if(|range| range.end <= idx).is_some() {}
        if skip.peek().is_some_and(|range| range.contains(&idx)) {
            continue;
        }
        if let ShapeRecord::Text { text: recorded, .. } = &tree.shapes[idx] {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(store.text.interned().resolve(recorded.span));
        }
    }
    text
}
