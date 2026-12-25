//! [`Ime`]: the input method's composition.

use std::ops::Range;

use crate::common::span::Span;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::keyboard::key_text::KeyText;

/// The input method's uncommitted text, its cursor, and the widget focused when it arrived.
#[derive(Debug, Default)]
pub(super) struct Ime {
    pub(super) text: String,
    pub(super) cursor: Option<Span>,
    /// The widget focused when the preedit arrived; a focus that settles elsewhere retires it.
    pub(super) owner: Option<WidgetId>,
}

impl Ime {
    /// Take `preedit` as the composition of `owner`, the widget focused now. Its commit types what
    /// [`KeyText::takes`] alone, so that is what it holds, and the cursor moves with it.
    pub(super) fn compose(&mut self, preedit: ImePreedit<'_>, owner: Option<WidgetId>) {
        self.text.clear();
        self.text
            .extend(preedit.text.chars().filter(|&c| KeyText::takes(c)));
        let kept = |until: usize| {
            preedit.text[..until]
                .chars()
                .filter(|&c| KeyText::takes(c))
                .map(char::len_utf8)
                .sum::<usize>()
        };
        self.cursor = preedit.cursor.map(|cursor| {
            let Range { start, end } = cursor.range();
            Span::try_from(kept(start)..kept(end)).expect("no longer than the cursor it was")
        });
        self.owner = owner;
    }

    pub(super) fn end(&mut self) {
        self.text.clear();
        self.cursor = None;
    }

    pub(super) fn retire(&mut self) {
        self.end();
        self.owner = None;
    }

    pub(super) fn shown_to(&self, focused: Option<WidgetId>) -> Option<ImePreedit<'_>> {
        (!self.text.is_empty() && self.owner.is_some() && self.owner == focused).then(|| {
            ImePreedit {
                text: &self.text,
                cursor: self.cursor,
            }
        })
    }
}
