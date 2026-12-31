//! The layout, interaction and paint record a [`Widget`] carries, in the shape the tree reads it.
//!
//! [`Widget`]: crate::widget_core::widget::Widget

pub(crate) mod axis_sizing;
pub(crate) mod inherited;
pub(crate) mod node_cols;
pub(crate) mod node_flags;

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_scope::KeyScope;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::math::domain;
use crate::scene::node::axis_sizing::AxisSizing;
use crate::scene::node::node_cols::NodeCols;
use crate::scene::node::node_flags::NodeFlags;

/// Per-node config: layout, interaction and paint flags. Every [`Widget`] owns one; identity is
/// the widget's, never the node's.
///
/// [`Widget`]: crate::widget_core::widget::Widget
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// Themable fields are `None` until set, so widgets layer theme defaults under user intent;
    /// `cols` resolves `None` to layout defaults.
    pub width: AxisSizing,
    pub height: AxisSizing,
    pub padding: Option<Spacing>,
    pub margin: Option<Spacing>,
    /// Clip mode, `None` until set; folded into the recorded flags by `cols`.
    pub clip: Option<ClipMode>,

    /// The axes the node pans its inside along, as a viewport.
    pub pans: ScrollAxes,
    pub align: Align,

    pub flags: NodeFlags,
    /// The chords the input scope names; its key classes are in [`Self::flags`].
    pub chords: &'static [Shortcut],
    /// The widget takes the focus as its id first shows; taken as the id resolves.
    pub autofocus: bool,

    /// Three-state: `Hidden` keeps the slot but suppresses paint and input; `Collapsed` zeros the
    /// slot and skips the subtree.
    pub visibility: Visibility,
    /// Pan/zoom applied to descendants post-layout, like WPF's `RenderTransform`; origin is the
    /// panel's top-left.
    pub transform: TranslateScale,
    pub tab_idx: i16,
}

impl Node {
    /// Sets the padding: every edge a *length*. Checked in release: a NaN edge poisons extents.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a length.
    #[inline]
    #[track_caller]
    pub(crate) fn set_padding(&mut self, value: Spacing) {
        check_padding(value);
        self.padding = Some(value);
    }

    /// Sets the margin: every edge an *offset*, so a negative margin pulls a sibling in.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is an offset.
    #[inline]
    #[track_caller]
    pub(crate) fn set_margin(&mut self, value: Spacing) {
        check_margin(value);
        self.margin = Some(value);
    }

    /// Fills the padding where the caller stayed silent. A bad default panics at its call site
    /// whether or not the caller set one.
    ///
    /// # Panics
    ///
    /// As [`Self::set_padding`].
    #[inline]
    #[track_caller]
    pub(crate) fn fill_padding(&mut self, value: Spacing) {
        check_padding(value);
        if self.padding.is_none() {
            self.padding = Some(value);
        }
    }

    /// # Panics
    ///
    /// As [`Self::set_margin`].
    #[inline]
    #[track_caller]
    pub(crate) fn fill_margin(&mut self, value: Spacing) {
        check_margin(value);
        if self.margin.is_none() {
            self.margin = Some(value);
        }
    }

    /// Fills each axis of `align` the caller left `Auto`, leaving the other alone.
    #[inline]
    pub(crate) const fn fill_align(&mut self, value: Align) {
        self.align = self.align.or(value);
    }

    /// The synthetic root of `Layer::Main`, which fills the surface on both axes.
    pub(crate) fn viewport() -> Self {
        let mut node = Self::new();
        node.width.size = Some(Sizing::FILL);
        node.height.size = Some(Sizing::FILL);
        node
    }

    /// With nothing set.
    pub(crate) fn new() -> Self {
        Self {
            width: AxisSizing::default(),
            height: AxisSizing::default(),
            padding: None,
            margin: None,
            clip: None,
            pans: ScrollAxes::NONE,
            align: Align::new(HAlign::Auto, VAlign::Auto),
            flags: NodeFlags::default(),
            chords: &[],
            autofocus: false,
            visibility: Visibility::Visible,
            transform: TranslateScale::IDENTITY,
            tab_idx: 0,
        }
    }

    /// Split off the [frame](NodeSplit::frame) of this node, which is left its
    /// [body](NodeSplit::body).
    pub(crate) fn split_frame(&mut self) -> Self {
        let NodeSplit { frame, body } = self.split();
        *self = self.kept_as(body);
        frame
    }

    /// Split off the [body](NodeSplit::body) of this node, which is left its
    /// [frame](NodeSplit::frame).
    pub(crate) fn split_body(&mut self) -> Self {
        let NodeSplit { frame, body } = self.split();
        *self = self.kept_as(frame);
        body
    }

    /// `half` of this node, with the input and the Tab order, which stay with the node split.
    const fn kept_as(&self, half: Self) -> Self {
        Self {
            flags: self.flags,
            chords: self.chords,
            autofocus: self.autofocus,
            tab_idx: self.tab_idx,
            ..half
        }
    }

    /// The destructure is exhaustive, so a new field must be given a side.
    /// The body is sized as the frame is ([`AxisSizing::behind`]), so its layout reads the size the
    /// widget was set to.
    fn split(&self) -> NodeSplit {
        let Self {
            width,
            height,
            padding,
            margin,
            clip,
            pans,
            align,
            // Kept by the node split (`kept_as`).
            flags: _,
            chords: _,
            autofocus: _,
            tab_idx: _,
            visibility,
            transform,
        } = *self;
        NodeSplit {
            frame: Self {
                width,
                height,
                margin,
                align,
                visibility,
                ..Self::new()
            },
            body: Self {
                width: width.behind(),
                height: height.behind(),
                align: Align::STRETCH,
                padding,
                clip,
                pans,
                transform,
                ..Self::new()
            },
        }
    }

    #[inline]
    fn layout_core(&self, layout: NodeLayout) -> LayoutCore {
        let size = SizeSpec::new(
            self.width.size.unwrap_or_default(),
            self.height.size.unwrap_or_default(),
        );
        let pans = self.pans.fit_content(size);
        LayoutCore {
            size,
            padding: self.padding.unwrap_or(Spacing::ZERO),
            margin: self.margin.unwrap_or(Spacing::ZERO),
            meta: PackedLayoutMeta::new(layout, pans, self.align, self.visibility),
        }
    }

    #[inline]
    pub(crate) const fn set_key_scope(&mut self, keys: KeyScope) {
        self.flags.set_key_filter(keys.filter());
        self.chords = keys.named_chords();
    }

    #[inline]
    pub(crate) const fn key_scope(&self) -> KeyScope {
        KeyScope::new(self.flags.key_filter()).with_chords(self.chords)
    }

    /// Fans this `Node` out into the per-`NodeId` columns `Tree` stores, resolving `None` fields to
    /// layout defaults. Takes `&self` so the opener chain moves no 100-byte `Node` per hop.
    #[inline(always)]
    pub(super) fn cols(&self, widget_id: WidgetId, layout: NodeLayout) -> NodeCols {
        let mut attrs = self.flags;
        attrs.set_clip(self.clip.unwrap_or(ClipMode::None));
        NodeCols {
            widget_id,
            layout: self.layout_core(layout),
            attrs,
            bounds: BoundsExtras {
                min_size: Size::new(self.width.min_or_zero(), self.height.min_or_zero()),
                max_size: Size::new(self.width.max_or_inf(), self.height.max_or_inf()),
                tab_idx: self.tab_idx,
            },
            transform: self.transform,
            chords: self.chords,
        }
    }
}

/// A node taken apart ([`Node::split`]).
#[derive(Debug)]
struct NodeSplit {
    /// Places and sizes the two in their parent.
    frame: Node,
    /// Covers the frame, and lays out, clips and transforms the children.
    body: Node,
}

#[inline]
#[track_caller]
fn check_padding(value: Spacing) {
    for edge in value.to_array() {
        domain::length(edge);
    }
}

#[inline]
#[track_caller]
fn check_margin(value: Spacing) {
    for edge in value.to_array() {
        domain::offset(edge);
    }
}

#[cfg(test)]
mod tests;
