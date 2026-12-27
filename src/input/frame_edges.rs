//! [`FrameEdges`]: what the person did this frame, in the order it came.

use crate::common::span::Span;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag::DragPhase;
use crate::primitives::input::interaction::pointer_action::PointerAction;
use crate::primitives::input::interaction::pointer_edge::PointerEdge;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent};
use glam::Vec2;
use std::mem;
use unicode_segmentation::UnicodeSegmentation as _;

/// The frame's edges, each kept in the order the [`InputQueue`] admitted it, so a chord ahead of a
/// click reads ahead of it, and a queue that flushes into one frame hides none behind another.
/// Bounded by the events of a frame, at most [`MAX_HELD`] and the one that flushes them, and by the
/// length of a committed text; what a frame sums, a drag's moves, a scroll and a watched pointer's
/// moves, is one edge for each at the place of the last.
///
/// [`InputQueue`]: crate::input::input_queue::InputQueue
/// [`MAX_HELD`]: crate::input::input_queue::MAX_HELD
#[derive(Debug, Default)]
pub(super) struct FrameEdges {
    order: Vec<Entry>,
    /// The presses of [`Edge::Key`] and [`Edge::Piece`], apart, as a widget reads them as one slice.
    presses: Vec<KeyPress>,
    /// The committed text of the frame, end to end; each [`Edge::Text`] holds its span.
    text: String,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    edge: Edge,
    /// Whether a row or a widget's behavior took it.
    met: bool,
}

/// One edge of a frame, with the input around it as it came.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edge {
    Pointer(PointerStep),
    Scroll(ScrollStep),
    Key(KeyPress),
    /// Text an input method committed, whole, for a behavior; its [`Piece`](Self::Piece)s follow.
    Text(Span),
    /// What one press can carry of the committed text ahead of it, for a reader of presses.
    Piece(KeyPress),
    /// An input method began to compose.
    Compose,
    KeyUp(Key),
    /// A pointer event of a class someone watches, wherever it lands.
    Watched(PointerEvent),
}

/// One thing the pointer did to one widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PointerStep {
    pub(crate) id: WidgetId,
    pub(crate) button: PointerButton,
    pub(crate) kind: StepKind,
    pub(crate) around: PointerAround,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StepKind {
    Pressed {
        count: u8,
    },
    Clicked {
        count: u8,
    },
    /// `travel` since the press, on the surface.
    Dragged {
        phase: DragPhase,
        travel: Vec2,
    },
    /// The press ended with no click and no drag.
    Released,
}

/// What the pointer turned over one widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollStep {
    pub(crate) id: WidgetId,
    pub(crate) delta: ScrollDelta,
    pub(crate) around: PointerAround,
}

/// Where a pointer edge came in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PointerAround {
    pub(crate) at: Vec2,
    /// The topmost widget under the pointer.
    pub(crate) over: Option<WidgetId>,
    pub(crate) mods: Modifiers,
}

impl PointerStep {
    const fn action(self) -> Option<PointerAction> {
        let edge = match self.kind {
            StepKind::Pressed { count } => PointerEdge::Pressed { count },
            StepKind::Clicked { count } => PointerEdge::Clicked { count },
            StepKind::Dragged { phase, .. } => match phase {
                DragPhase::Started => PointerEdge::DragStarted,
                DragPhase::Moved => return None,
                DragPhase::Stopped => PointerEdge::DragStopped,
                DragPhase::Cut => PointerEdge::DragCut,
            },
            StepKind::Released => return None,
        };
        Some(PointerAction {
            id: self.id,
            button: self.button,
            edge,
        })
    }

    const fn is_move(&self) -> bool {
        matches!(
            self.kind,
            StepKind::Dragged {
                phase: DragPhase::Moved,
                ..
            }
        )
    }
}

impl Edge {
    /// Whether the app acts on this edge past the one widget it reached, so a record that reads it
    /// runs again.
    const fn settles(&self) -> bool {
        match self {
            Self::Pointer(step) => match step.kind {
                StepKind::Pressed { .. } | StepKind::Released => false,
                StepKind::Clicked { .. } => true,
                StepKind::Dragged { phase, .. } => !matches!(phase, DragPhase::Moved),
            },
            Self::Key(_) | Self::Piece(_) => true,
            Self::Watched(event) => matches!(
                event,
                PointerEvent::Pressed { .. } | PointerEvent::Released { .. }
            ),
            Self::Scroll(_) | Self::KeyUp(_) | Self::Text(_) | Self::Compose => false,
        }
    }
}

impl FrameEdges {
    fn push(&mut self, edge: Edge) {
        self.order.push(Entry { edge, met: false });
    }

    /// Drop the last edge of the frame that `same` finds, which the next push stands in for.
    fn take(&mut self, same: impl Fn(&Edge) -> bool) -> Option<Edge> {
        let at = self.order.iter().rposition(|entry| same(&entry.edge))?;
        Some(self.order.remove(at).edge)
    }

    /// Keep `step`; a drag's move stands in for the one right before it in that drag.
    pub(super) fn push_step(&mut self, step: PointerStep) {
        if step.is_move()
            && let Some(at) = self.order.iter().rposition(|entry| {
                matches!(entry.edge, Edge::Pointer(held)
                    if held.id == step.id && held.button == step.button)
            })
            && matches!(self.order[at].edge, Edge::Pointer(held) if held.is_move())
        {
            self.order.remove(at);
        }
        self.push(Edge::Pointer(step));
    }

    /// Add `delta` to what turned over `id` this frame.
    pub(super) fn add_scroll(&mut self, id: WidgetId, delta: ScrollDelta, around: PointerAround) {
        let held = self.take(|edge| matches!(edge, Edge::Scroll(held) if held.id == id));
        let sum = match held {
            Some(Edge::Scroll(held)) => ScrollDelta {
                wheel: held.delta.wheel + delta.wheel,
                zoom: held.delta.zoom.combine(delta.zoom),
            },
            _ => delta,
        };
        self.push(Edge::Scroll(ScrollStep {
            id,
            delta: sum,
            around,
        }));
    }

    pub(super) fn push_watched(&mut self, event: PointerEvent) {
        if matches!(event, PointerEvent::Moved(_)) {
            self.take(|edge| matches!(edge, Edge::Watched(PointerEvent::Moved(_))));
        }
        self.push(Edge::Watched(event));
    }

    /// Keep `press`. One that types on the grapheme cluster the frame's last text ends with is one text
    /// with it, for a field that caps its characters to judge the cluster whole: a system may type an
    /// emoji joined of several characters as a press for each.
    pub(super) fn push_press(&mut self, press: KeyPress) {
        if press.types_text()
            && let text = press.text.as_str()
            && !text.is_ascii()
            && let Some(at) = self.last_typed()
        {
            let mut joined = match self.order[at].edge {
                Edge::Text(span) => self.text[span.range()].to_owned(),
                Edge::Key(typed) => typed.text.as_str().to_owned(),
                _ => unreachable!("typed text is a press or a text"),
            };
            let end = joined.len();
            joined.push_str(text);
            let last = joined.grapheme_indices(true).next_back();
            if last.is_some_and(|(start, _)| start < end) {
                self.retract(at);
                self.type_text(&joined);
                return;
            }
        }
        self.push(Edge::Key(press));
        self.presses.push(press);
    }

    /// Where the text begins that the frame's last edge, but for keys let go, typed.
    fn last_typed(&self) -> Option<usize> {
        let mut behind = self.order.iter().enumerate().rev();
        behind
            .find(|(_, entry)| !matches!(entry.edge, Edge::KeyUp(_) | Edge::Piece(_)))
            .filter(|(_, entry)| match entry.edge {
                Edge::Text(_) => true,
                Edge::Key(press) => press.types_text(),
                _ => false,
            })
            .map(|(at, _)| at)
    }

    /// Take back the typed text at `at`, the frame's last, with its pieces.
    fn retract(&mut self, at: usize) {
        if let Edge::Text(span) = self.order[at].edge {
            self.text.truncate(span.range().start);
        }
        let mut from = 0;
        self.order.retain(|entry| {
            from += 1;
            let typed = from > at && matches!(entry.edge, Edge::Key(_) | Edge::Piece(_));
            if typed {
                self.presses.pop();
            }
            from != at + 1 && !typed
        });
    }

    pub(super) fn push_key_up(&mut self, key: Key) {
        self.push(Edge::KeyUp(key));
    }

    pub(super) fn push_compose(&mut self) {
        self.push(Edge::Compose);
    }

    /// Type `text`, less its control characters, in place among the presses: whole, and in the
    /// pieces a press can carry, with no modifiers. An emoji joined of several characters is longer
    /// than a piece, and a field has to judge it as one.
    pub(super) fn type_text(&mut self, text: &str) {
        let start = self.text.len();
        self.text
            .extend(text.chars().filter(|&c| KeyText::takes(c)));
        if self.text.len() == start {
            return;
        }
        let span = Span::try_from(start..self.text.len()).expect("a frame's text fits its u32");
        self.push(Edge::Text(span));
        let mut piece = KeyText::EMPTY;
        for c in text.chars() {
            if !piece.push(c) {
                self.push_piece(piece);
                piece = KeyText::EMPTY;
                piece.push(c);
            }
        }
        if !piece.is_empty() {
            self.push_piece(piece);
        }
    }

    fn push_piece(&mut self, piece: KeyText) {
        let press = KeyPress::typed(piece);
        self.push(Edge::Piece(press));
        self.presses.push(press);
    }

    /// Take the frame's committed text out, for a delivery that borrows the rest; [`Self::put_text`]
    /// gives it back.
    pub(super) fn take_text(&mut self) -> String {
        mem::take(&mut self.text)
    }

    pub(super) fn put_text(&mut self, text: String) {
        self.text = text;
    }

    pub(super) fn presses(&self) -> &[KeyPress] {
        &self.presses
    }

    /// Take the press at `idx` of [`Self::presses`] out, as a move of the focus spent it.
    pub(super) fn spend_press(&mut self, idx: usize) {
        self.presses.remove(idx);
        let at = self
            .order
            .iter()
            .enumerate()
            .filter(|(_, entry)| matches!(entry.edge, Edge::Key(_) | Edge::Piece(_)))
            .nth(idx)
            .map(|(at, _)| at)
            .expect("each press has its place in the order");
        self.order.remove(at);
    }

    pub(super) fn get(&self, idx: usize) -> Option<Edge> {
        self.order.get(idx).map(|entry| entry.edge)
    }

    pub(super) fn is_met(&self, idx: usize) -> bool {
        self.order[idx].met
    }

    /// The edge at `idx` was taken.
    pub(super) fn meet(&mut self, idx: usize) {
        self.order[idx].met = true;
    }

    /// Whether every edge of the frame was taken ahead of its record.
    pub(super) fn all_met(&self) -> bool {
        self.order.iter().all(|entry| entry.met)
    }

    /// Whether the record itself reads an edge the app acts on, as nothing took it ahead.
    pub(super) fn settles(&self) -> bool {
        self.order
            .iter()
            .any(|entry| !entry.met && entry.edge.settles())
    }

    /// What the pointer did, in order.
    pub(super) fn actions(&self) -> impl Iterator<Item = PointerAction> + '_ {
        self.order.iter().filter_map(|entry| match entry.edge {
            Edge::Pointer(step) => step.action(),
            _ => None,
        })
    }

    pub(super) fn clear(&mut self) {
        self.order.clear();
        self.presses.clear();
        self.text.clear();
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use crate::input::frame_edges::{Edge, FrameEdges};

    impl FrameEdges {
        pub(crate) fn order(&self) -> impl Iterator<Item = Edge> + '_ {
            self.order.iter().map(|entry| entry.edge)
        }

        pub(crate) const fn press_capacity(&self) -> usize {
            self.presses.capacity()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::input::frame_edges::{Edge, FrameEdges};
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_press::KeyPress;
    use crate::primitives::input::keyboard::key_text::KeyText;

    /// A press that types on the cluster ahead of it is one text with it, a key let go between them
    /// or not; one that starts a cluster of its own, or stands behind another edge, stays a press.
    /// `|` lets a key go and `.` begins a composition, which stands between two texts.
    #[test]
    fn presses_that_type_one_cluster_are_one_text() {
        let family = "\u{1F469}\u{200D}\u{1F467}";
        let cases: [(&[&str], &[&str], &[&str]); 7] = [
            (&["a", "b"], &["a", "b"], &[]),
            (
                &["\u{1F469}", "\u{1F467}"],
                &["\u{1F469}", "\u{1F467}"],
                &[],
            ),
            (&["e", "\u{301}"], &[], &["e\u{301}"]),
            (&["\u{1F469}", "\u{200D}", "\u{1F467}"], &[], &[family]),
            (&["\u{1F469}", "|", "\u{200D}", "\u{1F467}"], &[], &[family]),
            (
                &["x", "\u{1F469}", "\u{200D}", "y"],
                &["x", "y"],
                &["\u{1F469}\u{200D}"],
            ),
            (&["e", ".", "\u{301}"], &["e", "\u{301}"], &[]),
        ];
        for (typed, keys, texts) in cases {
            let mut edges = FrameEdges::default();
            for &step in typed {
                match step {
                    "|" => edges.push_key_up(Key::Escape),
                    "." => edges.push_compose(),
                    text => edges.push_press(KeyPress::typed(KeyText::new(text))),
                }
            }
            let mut pressed = Vec::new();
            let mut whole = Vec::new();
            for edge in edges.order() {
                match edge {
                    Edge::Key(press) => pressed.push(press.text.as_str().to_owned()),
                    Edge::Text(span) => whole.push(edges.text[span.range()].to_owned()),
                    _ => {}
                }
            }
            assert_eq!(pressed, keys, "{typed:?}");
            assert_eq!(whole, texts, "{typed:?}");
            let presses: String = edges.presses().iter().map(|p| p.text.as_str()).collect();
            let all: String = typed
                .iter()
                .filter(|s| !["|", "."].contains(s))
                .copied()
                .collect();
            assert_eq!(presses, all, "{typed:?}");
            let lets_go = typed.contains(&"|");
            assert_eq!(
                edges.order().any(|edge| matches!(edge, Edge::KeyUp(_))),
                lets_go
            );
        }
    }
}
