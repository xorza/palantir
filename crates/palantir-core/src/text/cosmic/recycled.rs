//! [`Recycled`]: a shaped buffer to be filled anew, no entry holding it.

use crate::text::cosmic::cache_entry::ShapedBuffer;
use cosmic_text::Buffer;
use std::rc::Rc;

/// The one holder of a [`ShapedBuffer`], so its contents can be written.
#[derive(Debug)]
pub(super) struct Recycled(Rc<ShapedBuffer>);

impl Recycled {
    pub(super) fn new(buffer: Buffer) -> Self {
        Self(Rc::new(ShapedBuffer {
            buffer,
            source: String::new(),
        }))
    }

    /// `shaped` back from an entry that left, or `None` while another entry shares it.
    pub(super) fn of(mut shaped: Rc<ShapedBuffer>) -> Option<Self> {
        Rc::get_mut(&mut shaped)?.source.clear();
        Some(Self(shaped))
    }

    pub(super) fn buffer(&self) -> &Buffer {
        &self.0.buffer
    }

    pub(super) fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.shaped_mut().buffer
    }

    /// The buffer as shaped, to be shared from here on.
    pub(super) fn whole(self) -> Rc<ShapedBuffer> {
        self.0
    }

    /// [`Self::whole`] for a buffer that shows a cut of `source`.
    pub(super) fn cut_from(mut self, source: &str) -> Rc<ShapedBuffer> {
        self.shaped_mut().source.push_str(source);
        self.0
    }

    fn shaped_mut(&mut self) -> &mut ShapedBuffer {
        Rc::get_mut(&mut self.0).expect("a recycled buffer has one holder")
    }
}
