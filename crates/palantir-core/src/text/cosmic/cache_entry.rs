//! One entry in the shaped-buffer cache, and its two-tier retention state.

use crate::common::expiry_wheel::TicketSeq;
use crate::text::RENDERED_RUN_KEEP_FRAMES;
use crate::text::cosmic::glyph_ink::LineOverhang;
use crate::text::cosmic::shaped_buffer_cache::ShapedRun;
use crate::text::cosmic::text_cut::TextCut;
use crate::text::extent::TextExtent;
use crate::text::hard_lines::leading_break;
use crate::text::key::TextShapeKey;
use crate::text::root::TextRoot;
use cosmic_text::{Buffer, BufferLine};

/// A shaped buffer in the cache, looked up by its [`TextShapeKey`], and how long it stays.
#[derive(Debug)]
pub(super) struct CacheEntry {
    pub(super) shaped: ShapedBuffer,
    /// First frame on which this entry is dead: one probation window out on insertion, a
    /// protected window out on each lookup, so the deadline is the tier. Matches
    /// [`ExpiryWheel::schedule`](crate::common::expiry_wheel::ExpiryWheel::schedule).
    pub(super) dies_at: u64,
    /// Serial of this entry's live expiry ticket. A ticket firing under another serial was
    /// superseded by
    /// [`ShapedBufferCache::supersede`](crate::text::cosmic::shaped_buffer_cache::ShapedBufferCache::supersede)
    /// and dies in the sweep, so demote/promote cycles don't accumulate tickets.
    pub(super) ticket_seq: TicketSeq,
    /// Whether an encoder painted it since it was filed: a row holds only such a buffer
    /// ([`ShapedBufferCache::hold`](crate::text::cosmic::shaped_buffer_cache::ShapedBufferCache::hold)),
    /// as one that was measured alone, a cut label's whole text, serves no pixel on screen. Set by
    /// [`ShapedBufferCache::paint`](crate::text::cosmic::shaped_buffer_cache::ShapedBufferCache::paint)
    /// alone, and never cleared.
    pub(super) painted: bool,
}

impl CacheEntry {
    /// Give this entry, `key`'s, the protected window from `frame`: being asked for is the evidence
    /// of reuse. Files no ticket, as the one outstanding comes due before the new deadline.
    pub(super) const fn touch(&mut self, key: TextShapeKey, frame: u64) {
        self.dies_at = frame + RENDERED_RUN_KEEP_FRAMES + key.keep_spread() + 1;
    }
}

#[derive(Debug)]
pub(super) struct ShapedBuffer {
    pub(super) buffer: Buffer,
    pub(super) extent: CachedExtent,
    /// x of the block's left edge in buffer space, subtracted by readers. Cosmic offsets
    /// non-left-aligned lines and any RTL run in a bounded buffer; measuring from 0 would count
    /// that gap in the width and the encoder would apply the offset twice. Zero for unbounded
    /// buffers.
    pub(super) left: f32,
    pub(super) line_overhang: LineOverhang,
    /// `None` for a buffer that shows its whole source.
    pub(super) cut: Option<TextCut>,
    /// The source a truncated buffer was cut from, as the buffer holds only the kept part around
    /// a `…`; empty where `cut` is `None`. Recycled with the buffer.
    pub(super) source: String,
}

impl ShapedBuffer {
    pub(super) const fn run(&self) -> ShapedRun<'_> {
        ShapedRun {
            buffer: &self.buffer,
            left: self.left,
            line_overhang: self.line_overhang,
            cut: self.cut,
        }
    }

    /// Whether this buffer was shaped from `text`; the bytes decide, as two texts can share a
    /// hash. An untruncated buffer holds its source as its hard lines, each without its break: two
    /// texts that differ in the kind of a break alone shape alike.
    pub(super) fn holds(&self, text: &str) -> bool {
        if self.cut.is_some() {
            return self.source == text;
        }
        lines_hold(&self.buffer.lines, text)
    }
}

/// Whether `lines` are the hard lines of `text`.
pub(super) fn lines_hold(lines: &[BufferLine], text: &str) -> bool {
    let Some((last, ended)) = lines.split_last() else {
        return text.is_empty();
    };
    let mut rest = text;
    for line in ended {
        let Some(after) = rest.strip_prefix(line.text()) else {
            return false;
        };
        let ending = leading_break(after);
        if ending.is_empty() {
            return false;
        }
        rest = &after[ending.len()..];
    }
    rest == last.text()
}

/// What one cached buffer measured to: an **unbounded** buffer is a [`TextRoot`], a **bounded**
/// one only an extent and its ink. The kind follows from the key; [`Self::root`] asserts it.
#[derive(Clone, Copy, Debug)]
pub(super) enum CachedExtent {
    Root(TextRoot),
    Bounded(TextExtent),
}

impl CachedExtent {
    pub(super) const fn extent(self) -> TextExtent {
        match self {
            Self::Root(root) => root.extent,
            Self::Bounded(extent) => extent,
        }
    }

    pub(super) fn root(self) -> TextRoot {
        match self {
            Self::Root(root) => root,
            Self::Bounded(_) => panic!("{BOUNDED_AS_ROOT}"),
        }
    }

    pub(super) fn root_mut(&mut self) -> &mut TextRoot {
        match self {
            Self::Root(root) => root,
            Self::Bounded(_) => panic!("{BOUNDED_AS_ROOT}"),
        }
    }
}

const BOUNDED_AS_ROOT: &str = "a bounded shape has no wrapping floor and no line count of the run: \
     the key that reached this entry should have been the unbounded one";
