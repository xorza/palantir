//! [`PlacedChildren`]: what the fn that places the children of a widget reads and answers.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;

/// Puts the children of a [`Widget::placed`](crate::widget::Widget::placed) where they go, by the
/// props [`Widget::place_by`](crate::widget::Widget::place_by) was given.
pub type Place<P> = fn(&P, &mut PlacedChildren<'_>);

/// What a [`Place`] reads of the layout, and the rects it answers with.
#[derive(Debug)]
pub struct PlacedChildren<'a> {
    /// The size the widget got, less its padding.
    pub size: Size,
    /// The extent of the content of the viewport that
    /// [`Widget::place_by`](crate::widget::Widget::place_by) named, as
    /// [`Window::scroll_content`](crate::Window::scroll_content) reads it a frame later; `None` where
    /// it named none.
    pub content: Option<Size>,
    /// One for each child, in record order: its box, margin included, from the widget's corner inside
    /// the padding. Each is [`Rect::ZERO`] until set.
    pub rects: &'a mut [Rect],
}
