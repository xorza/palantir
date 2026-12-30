//! The layout, interaction and paint record a [`Widget`] carries, in the shape the tree reads it.
//!
//! [`Widget`]: crate::widget_core::widget::Widget

mod authored_gaps;
pub(crate) mod inherited;
pub(crate) mod node_cols;
pub(crate) mod node_flags;
pub(crate) mod node_mode;
pub(crate) mod panel_extras;

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::math::domain;
use crate::scene::node::authored_gaps::AuthoredGaps;
use crate::scene::node::node_cols::NodeCols;
use crate::scene::node::node_flags::NodeFlags;
use crate::scene::node::node_mode::NodeMode;
use crate::scene::node::panel_extras::PanelExtras;
use glam::Vec2;

/// Per-node config: layout, interaction and paint flags. Every [`Widget`] owns one; identity is
/// the widget's, never the node's.
///
/// [`Widget`]: crate::widget_core::widget::Widget
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Node {
    pub mode: NodeMode,

    /// Themable fields are `None` until set, so widgets layer theme defaults under user intent;
    /// [`Self::cols`] resolves `None` to layout defaults.
    pub size: Option<SizeSpec>,
    pub min_size: Option<Size>,
    pub max_size: Option<Size>,
    pub padding: Option<Spacing>,
    pub margin: Option<Spacing>,
    /// Clip mode, `None` until set; folded into the recorded flags by [`Self::cols`].
    pub clip: Option<ClipMode>,

    /// Within-line and between-line gap as two f16 lanes: `gap()` for siblings (and Grid columns),
    /// `line_gap()` for lines (and Grid rows). Ignored by Leaf/ZStack/Canvas.
    pub gaps: AuthoredGaps,

    /// `None` until set; [`Self::cols`] resolves it to [`Justify::Start`].
    pub justify: Option<Justify>,
    pub align: Align,
    pub child_align: Align,
    pub pos: Vec2,
    /// Cell and span inside a `Grid` parent; ignored elsewhere.
    pub grid: GridCell,

    pub flags: NodeFlags,

    /// Three-state: `Hidden` keeps the slot but suppresses paint and input; `Collapsed` zeros the
    /// slot and skips the subtree.
    pub visibility: Visibility,
    /// Pan/zoom applied to descendants post-layout, like WPF's `RenderTransform`; origin is the
    /// panel's top-left.
    pub transform: TranslateScale,
    pub tab_idx: i16,
}

impl Node {
    /// Sets the lower size bound. A smaller maximum is raised to it, as in CSS and WPF.
    ///
    /// The four `set_*` writers own every check an authored field owes; the setter, theme
    /// fallback and `&mut Node` holders all go through them.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are *lengths*.
    #[inline]
    #[track_caller]
    pub(crate) const fn set_min_size(&mut self, value: Size) {
        check_min_size(value);
        self.min_size = Some(value);
        if let Some(max) = self.max_size {
            self.max_size = Some(Size::new(max.w.max(value.w), max.h.max(value.h)));
        }
    }

    /// Sets the upper size bound; one below an already-set minimum is raised to it.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are *extents*; positive infinity is unbounded.
    #[inline]
    #[track_caller]
    pub(crate) const fn set_max_size(&mut self, value: Size) {
        check_max_size(value);
        let min = match self.min_size {
            Some(min) => min,
            None => Size::ZERO,
        };
        self.max_size = Some(Size::new(value.w.max(min.w), value.h.max(min.h)));
    }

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

    /// Fills a field only where the caller stayed silent, through the checked writer above. Named
    /// `fill_`, not `default_`, which [`ConfigureDefaults`](crate::widget_core::configure::ConfigureDefaults)
    /// owns. A default also yields to the *other* bound the caller set: a themed minimum above an
    /// authored maximum is clamped down. A bad default panics at its call site whether or not the
    /// caller set the field.
    ///
    /// # Panics
    ///
    /// As [`Self::set_min_size`].
    #[inline]
    #[track_caller]
    pub(crate) const fn fill_min_size(&mut self, value: Size) {
        check_min_size(value);
        if self.min_size.is_none() {
            let value = match self.max_size {
                Some(max) => value.min(max),
                None => value,
            };
            self.set_min_size(value);
        }
    }

    /// Mirror of [`Self::fill_min_size`]: a themed maximum below an authored minimum is raised.
    ///
    /// # Panics
    ///
    /// As [`Self::set_max_size`].
    #[inline]
    #[track_caller]
    pub(crate) const fn fill_max_size(&mut self, value: Size) {
        check_max_size(value);
        if self.max_size.is_none() {
            self.set_max_size(value);
        }
    }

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

    /// # Panics
    ///
    /// Unless `gap` is a *gap*.
    #[inline]
    #[track_caller]
    pub(crate) fn fill_gap(&mut self, gap: f32) {
        domain::length_lane(gap);
        if self.gaps.gap().is_none() {
            self.gaps.set_gap(gap);
        }
    }

    /// # Panics
    ///
    /// Unless `gap` is a *gap*.
    #[inline]
    #[track_caller]
    pub(crate) fn fill_line_gap(&mut self, gap: f32) {
        domain::length_lane(gap);
        if self.gaps.line_gap().is_none() {
            self.gaps.set_line_gap(gap);
        }
    }

    /// Fills each axis of `align` the caller left `Auto`, leaving the other alone.
    #[inline]
    pub(crate) const fn fill_align(&mut self, value: Align) {
        self.align = self.align.or(value);
    }

    /// Fills each axis of `child_align` the caller left `Auto`, leaving the other alone.
    #[inline]
    pub(crate) const fn fill_child_align(&mut self, value: Align) {
        self.child_align = self.child_align.or(value);
    }

    /// Installs this node's layout mode once the payload a builder chain couldn't carry exists;
    /// see [`NodeMode::accepts`].
    ///
    /// # Panics
    ///
    /// Panics if `mode` is not a refinement of the node's current one.
    #[track_caller]
    pub(crate) fn set_mode(&mut self, mode: LayoutMode) {
        assert!(
            self.mode.accepts(mode),
            "{mode:?} installed on a {:?} node",
            self.mode,
        );
        self.mode = NodeMode::Resolved(mode);
    }

    /// The synthetic root of `Layer::Main`: a `ZStack` filling the surface on both axes.
    pub(crate) fn viewport() -> Self {
        Self {
            size: Some(SizeSpec::new(Sizing::FILL, Sizing::FILL)),
            ..Self::new(NodeMode::Resolved(LayoutMode::ZStack))
        }
    }

    pub(crate) fn new(mode: NodeMode) -> Self {
        Self {
            mode,
            size: None,
            min_size: None,
            max_size: None,
            padding: None,
            margin: None,
            clip: None,
            gaps: AuthoredGaps::UNSET_PAIR,
            justify: None,
            align: Align::new(HAlign::Auto, VAlign::Auto),
            child_align: Align::new(HAlign::Auto, VAlign::Auto),
            pos: Vec2::ZERO,
            grid: GridCell::default(),
            flags: NodeFlags::default(),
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
            tab_idx: self.tab_idx,
            ..half
        }
    }

    /// The destructure is exhaustive, so a new field must be given a side.
    fn split(&self) -> NodeSplit {
        let Self {
            mode,
            size,
            min_size,
            max_size,
            padding,
            margin,
            clip,
            gaps,
            justify,
            align,
            child_align,
            pos,
            grid,
            // Kept by the node split (`kept_as`).
            flags: _,
            tab_idx: _,
            visibility,
            transform,
        } = *self;
        NodeSplit {
            frame: Self {
                size,
                min_size,
                max_size,
                margin,
                align,
                pos,
                grid,
                visibility,
                ..Self::new(NodeMode::Resolved(LayoutMode::ZStack))
            },
            body: Self {
                size: Some(SizeSpec::FILL),
                padding,
                clip,
                gaps,
                justify,
                child_align,
                transform,
                ..Self::new(mode.sized(size.unwrap_or_default()))
            },
        }
    }

    #[inline]
    fn layout_core(&self) -> LayoutCore {
        let size = self.size.unwrap_or_default();
        let mode = self.mode.sized(size).resolved();
        LayoutCore {
            size,
            padding: self.padding.unwrap_or(Spacing::ZERO),
            margin: self.margin.unwrap_or(Spacing::ZERO),
            meta: PackedLayoutMeta::new(mode, self.align, self.visibility),
        }
    }

    /// Fans this `Node` out into the per-`NodeId` columns `Tree` stores, resolving `None` fields to
    /// layout defaults. Takes `&self` so the opener chain moves no 100-byte `Node` per hop.
    #[inline(always)]
    pub(super) fn cols(&self, widget_id: WidgetId) -> NodeCols {
        let mut attrs = self.flags;
        attrs.set_clip(self.clip.unwrap_or(ClipMode::None));
        NodeCols {
            widget_id,
            layout: self.layout_core(),
            attrs,
            bounds: BoundsExtras {
                pos: self.pos,
                grid: self.grid,
                min_size: self.min_size.unwrap_or(Size::ZERO),
                max_size: self.max_size.unwrap_or(Size::INF),
                tab_idx: self.tab_idx,
            },
            panel: PanelExtras {
                gaps: self.gaps.resolve(),
                justify: match self.justify {
                    Some(justify) => justify,
                    None => Justify::Start,
                },
                child_align: self.child_align,
                transform: self.transform,
            },
        }
    }
}

/// A node taken apart ([`Node::split`]).
#[derive(Debug)]
struct NodeSplit {
    /// Places and sizes the two in their parent, as a z-stack.
    frame: Node,
    /// Fills the frame, and lays out, clips and transforms the children.
    body: Node,
}

#[inline]
#[track_caller]
const fn check_min_size(value: Size) {
    domain::length(value.w);
    domain::length(value.h);
}

#[inline]
#[track_caller]
const fn check_max_size(value: Size) {
    domain::extent(value.w);
    domain::extent(value.h);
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
