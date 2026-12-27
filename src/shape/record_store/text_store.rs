//! The record pass's text arena.

use std::fmt;
use std::fmt::Write as _;

use crate::common::hash;
use crate::common::span::Span;
use crate::primitives::text::interned_str::InternedStr;
use crate::primitives::text::interned_text::InternedText;
use crate::primitives::text::recorded_text::RecordedText;
use crate::primitives::text::text_epoch::TextEpoch;
use crate::primitives::text::text_input::TextInput;

/// One window's record-pass text: an arena cleared every pass and stamped with a fresh
/// [`TextEpoch`], so a stale handle cannot be resolved. Writers go through `&mut`
/// [`RecordStore`], so no interior cell; text is interned per frame per window (see
/// [`InternedStr`]), so no rotation or pool.
///
/// [`RecordStore`]: crate::shape::record_store::RecordStore
#[derive(Debug)]
pub(crate) struct TextStore {
    bytes: String,
    epoch: TextEpoch,
}

impl Default for TextStore {
    fn default() -> Self {
        Self {
            bytes: String::new(),
            epoch: TextEpoch::reserve(),
        }
    }
}

impl TextStore {
    pub(crate) fn interned(&self) -> InternedText<'_> {
        InternedText::new(&self.bytes)
    }

    pub(crate) fn recorded_str(&self, text: RecordedText) -> &str {
        &self.bytes[text.span.range()]
    }

    /// Normalizes text into an [`InternedStr`] of this pass; backs [`crate::widget::Recorder::intern`]. An
    /// already-interned handle is not copied but screened, since a stale one resolves to whatever
    /// text now sits at those offsets.
    #[must_use]
    #[track_caller]
    pub(crate) fn intern<'a>(&mut self, text: impl Into<TextInput<'a>>) -> InternedStr {
        self.intern_input(&text.into())
    }

    #[track_caller]
    pub(crate) fn intern_input(&mut self, text: &TextInput<'_>) -> InternedStr {
        match text {
            TextInput::Borrowed(text) => self.intern_str(text),
            TextInput::Owned(text) => self.intern_str(text),
            TextInput::Interned(text) => {
                self.assert_cur(*text);
                *text
            }
        }
    }

    /// Drops the old bytes and retires their handles via a fresh epoch.
    pub(super) fn clear(&mut self) {
        self.bytes.clear();
        self.epoch = TextEpoch::reserve();
    }

    fn intern_str(&mut self, text: &str) -> InternedStr {
        let start = self.bytes.len();
        self.bytes.push_str(text);
        InternedStr::new(Span::new(start as u32, text.len() as u32), self.epoch)
    }

    /// Formats `args` into the arena; backs [`crate::widget::Recorder::fmt`].
    #[must_use]
    pub(crate) fn intern_fmt(&mut self, args: fmt::Arguments<'_>) -> InternedStr {
        let start = self.bytes.len();
        self.bytes.write_fmt(args).unwrap();
        let end = self.bytes.len();
        InternedStr::new(Span::new(start as u32, (end - start) as u32), self.epoch)
    }

    /// A foreign epoch is a caller error (its bytes are gone), so this panics even in release; a
    /// `u64` compare is cheap.
    #[track_caller]
    fn assert_cur(&self, text: InternedStr) {
        assert!(
            text.epoch == self.epoch,
            "InternedStr outlived the record pass that minted it — intern text \
             once per frame, in the window recording it",
        );
    }

    /// Backs [`crate::widget::Recorder::text`].
    #[track_caller]
    pub(crate) fn text(&self, text: InternedStr) -> &str {
        self.assert_cur(text);
        &self.bytes[text.span.range()]
    }

    #[track_caller]
    pub(crate) fn record(&self, text: InternedStr) -> RecordedText {
        self.assert_cur(text);
        RecordedText::new(text.span, hash::str(&self.bytes[text.span.range()]))
    }
}
