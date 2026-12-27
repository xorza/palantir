//! The input method's live composition, as a field shows it.

use crate::primitives::input::ime_preedit::ImePreedit;
use crate::text::text_pos::{TextAffinity, TextPos};
use crate::widgets::text_edit::unicode;
use std::ops::Range;

/// What the input method is composing, copied out of `Ui` so the pass can show it while
/// holding `&mut Recorder`, and the buffer shown with it.
#[derive(Clone, Default, Debug)]
pub(super) struct Composition {
    /// The uncommitted text, as a commit would type it; stale when not composing.
    preedit: String,
    /// The buffer with the preedit spliced in at the caret: the run a composing field shapes.
    display: String,
    /// The buffer byte the preedit is spliced in at.
    at: usize,
    active: bool,
}

/// What [`Composition::roll`] found this pass.
#[derive(Clone, Copy, Debug)]
pub(super) struct CompositionPass {
    /// A composition starts this pass. It types nothing until it commits, but deletes the
    /// selection first, as browsers do.
    pub(super) started: bool,
    /// The input method's cursor in the preedit as shown, as a byte offset; `None` when not
    /// composing.
    pub(super) cursor: Option<usize>,
}

/// The run a field shows, the caret in it, and the range it washes.
#[derive(Clone, Debug)]
pub(super) struct Shown<'a> {
    pub(super) text: &'a str,
    pub(super) caret: TextPos,
    pub(super) wash: Option<Range<usize>>,
}

impl Composition {
    /// Roll onto this pass's `preedit`, `None` when the field is not composing.
    pub(super) fn roll(
        &mut self,
        preedit: Option<ImePreedit<'_>>,
        multiline: bool,
    ) -> CompositionPass {
        let cursor = preedit.map(|preedit| {
            let end = preedit
                .cursor
                .map_or(preedit.text.len(), |cursor| cursor.range().end);
            self.preedit.clear();
            if multiline {
                self.preedit.push_str(preedit.text);
                end
            } else {
                unicode::push_single_line(&mut self.preedit, preedit.text);
                // The text up to the cursor shows as the start of the whole does.
                unicode::sanitize_single_line(&preedit.text[..end]).len()
            }
        });
        let composing = cursor.is_some();
        let started = composing && !self.active;
        self.active = composing;
        CompositionPass { started, cursor }
    }

    /// Whether the last pass composed.
    pub(super) const fn is_active(&self) -> bool {
        self.active
    }

    /// `text` with the preedit spliced in at `caret`: the caret lands at the input
    /// method's `cursor`, and the composition is the washed range.
    pub(super) fn splice(&mut self, text: &str, caret: usize, cursor: usize) -> Shown<'_> {
        self.at = caret;
        self.display.clear();
        self.display.push_str(&text[..caret]);
        self.display.push_str(&self.preedit);
        self.display.push_str(&text[caret..]);
        Shown {
            text: &self.display,
            caret: TextPos::downstream(caret + cursor),
            wash: Some(caret..caret + self.preedit.len()),
        }
    }

    /// The run the last pass painted for `text`, where a composition showed in it; `None` too where
    /// the host replaced the buffer since, whose bytes that run does not map to.
    pub(super) fn painted_over(&self, text: &str) -> Option<&str> {
        if !self.active {
            return None;
        }
        let (before, rest) = self.display.split_at(self.at);
        let after = &rest[self.preedit.len()..];
        (text.strip_prefix(before) == Some(after)).then_some(&self.display)
    }

    /// The buffer position `shown`, a hit on the run [`Self::painted_over`] gave, names; inside the
    /// preedit, where it is spliced in.
    pub(super) fn buffer_pos(&self, shown: TextPos) -> TextPos {
        let TextPos { byte, affinity } = shown;
        let end = self.at + self.preedit.len();
        let upstream = affinity == TextAffinity::Upstream;
        if byte < self.at || (byte == self.at && upstream) {
            shown
        } else if byte > end || (byte == end && !upstream) {
            TextPos {
                byte: byte - self.preedit.len(),
                affinity,
            }
        } else {
            TextPos::downstream(self.at)
        }
    }
}
