//! The setters every widget builder has: [`Configure`] and [`ConfigureDefaults`], written over the
//! [`Widget`] a builder holds.

use std::hash::Hash;
use std::panic::Location;

use glam::BVec2;

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_scope::KeyScope;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
use crate::widget_core::widget::{Ident, Widget};

/// Mixin: a builder holding a [`Widget`] gets the setters by implementing [`Self::configure`].
///
/// A builder's setters chain by value. A widget held by reference has the same ones, for code that
/// sets a part of a builder in place: `builder.configure().padding(0.0);`.
#[expect(
    clippy::return_self_not_must_use,
    reason = "a setter called on a borrowed widget is called for its write"
)]
pub trait Configure: Sized {
    /// The widget this builder holds. The one method an implementor writes.
    fn configure(&mut self) -> &mut Widget;

    /// Override this widget's id with a hash of `key`, scoped to the parent.
    ///
    /// The default id is the call site of the widget's constructor, scoped the same way, so most
    /// widgets need no key. One does where a site records several siblings that come, go or change
    /// places, as the rows of a list. By their site alone they are told apart by order, so a row
    /// removed hands its state, focus and animation to the next one. Key on what the row shows, as
    /// its own id, not on its index. A `#[track_caller]` helper chains [`Self::auto_id`] instead.
    ///
    /// Two siblings of one key are a mistake: they are told apart too, and outlined in magenta.
    #[inline]
    fn id_salt(mut self, key: impl Hash) -> Self {
        self.configure().ident = Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Hash(
            WidgetId::from_hash(key),
        )));
        self
    }

    /// Override this widget's id with a precomputed [`WidgetId`], used verbatim and
    /// not mixed with the parent. Otherwise prefer [`Self::id_salt`].
    ///
    /// Two widgets of one id are disambiguated and flagged as two of one salt are.
    ///
    /// # Panics
    ///
    /// As the second of them records, when both resolved ([`Widget::resolve`]) before the first
    /// recorded: an id that is resolved and not yet recorded goes to whoever names it, as a wrapper
    /// takes the id its widget resolved.
    #[inline]
    fn id(mut self, id: WidgetId) -> Self {
        self.configure().ident = Ident::Recipe(IdRecipe::Verbatim(id));
        self
    }

    /// Re-derive this widget's auto id at the current call site; useful inside a
    /// `#[track_caller]` helper, where that site is the helper's caller:
    ///
    /// ```
    /// # use palantir_core::{Configure, Sizing};
    /// /// A section as wide as its parent, with an id of its own for each caller.
    /// #[track_caller]
    /// fn section<W: Configure>(panel: W) -> W {
    ///     panel
    ///         .auto_id() // the caller's location, not this one
    ///         .width(Sizing::FILL)
    /// }
    /// ```
    #[track_caller]
    #[inline]
    fn auto_id(mut self) -> Self {
        self.configure().ident =
            Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Auto(Location::caller())));
        self
    }

    /// Both axes at once: a [`Sizing`] or a bare number (fixed) for the two, a `(w, h)` pair, or a
    /// [`Size`]. [`Self::width`] and [`Self::height`] set one and leave the other as it is. An axis
    /// left unset [hugs](crate::Sizing::HUG), unless the widget's constructor names another default.
    ///
    /// # Panics
    ///
    /// Panics unless each bare number is a [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn size(self, s: impl Into<SizeSpec>) -> Self {
        let s = s.into();
        self.width(s.w()).height(s.h())
    }

    /// The width: a [`Sizing`], or a bare number for a fixed one.
    ///
    /// # Panics
    ///
    /// Panics unless a bare number is a [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn width(mut self, w: impl Into<Sizing>) -> Self {
        self.configure().node.width.size = Some(w.into());
        self
    }

    /// The height, as [`Self::width`].
    ///
    /// # Panics
    ///
    /// Panics unless a bare number is a [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn height(mut self, h: impl Into<Sizing>) -> Self {
        self.configure().node.height.size = Some(h.into());
        self
    }

    /// The smallest size layout gives this node, both axes at once; a smaller maximum is raised to
    /// it on its axis.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [lengths](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn min_size(self, s: impl Into<Size>) -> Self {
        let Size { w, h } = s.into();
        self.min_width(w).min_height(h)
    }

    /// The smallest width layout gives this node; a smaller maximum is raised to it.
    ///
    /// # Panics
    ///
    /// Panics unless `w` is a [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn min_width(mut self, w: f32) -> Self {
        self.configure().node.width.set_min(w);
        self
    }

    /// The smallest height layout gives this node; a smaller maximum is raised to it.
    ///
    /// # Panics
    ///
    /// Panics unless `h` is a [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn min_height(mut self, h: f32) -> Self {
        self.configure().node.height.set_min(h);
        self
    }

    /// The largest size layout gives this node, both axes at once (`+inf` is unbounded).
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [extents](crate::widget::domain::is_extent).
    #[inline]
    #[track_caller]
    fn max_size(self, s: impl Into<Size>) -> Self {
        let Size { w, h } = s.into();
        self.max_width(w).max_height(h)
    }

    /// The largest width layout gives this node (`+inf` is unbounded), raised to a larger minimum.
    ///
    /// # Panics
    ///
    /// Panics unless `w` is an [extent](crate::widget::domain::is_extent).
    #[inline]
    #[track_caller]
    fn max_width(mut self, w: f32) -> Self {
        self.configure().node.width.set_max(w);
        self
    }

    /// The largest height layout gives this node (`+inf` is unbounded), raised to a larger minimum.
    ///
    /// # Panics
    ///
    /// Panics unless `h` is an [extent](crate::widget::domain::is_extent).
    #[inline]
    #[track_caller]
    fn max_height(mut self, h: f32) -> Self {
        self.configure().node.height.set_max(h);
        self
    }

    /// Space between this node's edge and its children, each edge a *length lane*.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [length lane](crate::widget::domain::is_length_lane).
    #[inline]
    #[track_caller]
    fn padding(mut self, p: impl Into<Spacing>) -> Self {
        self.configure().node.set_padding(p.into());
        self
    }

    /// Space between this node's edge and its siblings, each edge a *lane* (a
    /// negative margin pulls a sibling in).
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [lane](crate::widget::domain::is_lane).
    #[inline]
    #[track_caller]
    fn margin(mut self, m: impl Into<Spacing>) -> Self {
        self.configure().node.set_margin(m.into());
        self
    }

    /// Apply a pan/zoom transform to this node's body (children and shapes recorded
    /// on it); layout runs untransformed. Scale anchors at the node's own origin; see
    /// [`TranslateScale::anchored_at`].
    ///
    /// Widget chrome paints in the parent's space, so it frames the viewport; to pan it with
    /// the body, nest a container with the chrome on the child.
    #[inline]
    #[track_caller]
    fn transform(mut self, t: TranslateScale) -> Self {
        self.configure().node.transform = t;
        self
    }

    /// Pan the inside along the axes that are set, as a viewport over it: it measures unbounded on
    /// them, and [`Window::scroll_content`](crate::Window::scroll_content) reads its extent back
    /// next frame. A widget that hugs such an axis fits its content, up to its maximum and the room
    /// it is given; it reports no minimum there, so it shrinks and scrolls.
    ///
    /// It moves nothing itself: pan with a [`transform`](Self::transform) of the negated offset and
    /// clip with [`ClipMode::Rect`], as `Scroll` does. One that senses the wheel along an axis too
    /// is where [`Window::scroll_key_target`](crate::Window::scroll_key_target) sends the keys.
    #[inline]
    fn pans(mut self, axes: BVec2) -> Self {
        let node = &mut self.configure().node;
        node.pans = ScrollAxes::new(axes);
        node.flags.set_pans(axes);
        self
    }

    /// Alignment inside the parent's inner rect: an [`Align`] for both axes, or an
    /// [`HAlign`](crate::HAlign) or [`VAlign`](crate::VAlign) for one, the other `Auto`.
    #[inline]
    fn align(mut self, a: impl Into<Align>) -> Self {
        self.configure().node.align = a.into();
        self
    }

    /// Replace what this node senses of itself. A [row](crate::Response::on_click), a `Tooltip` and
    /// a menu add what they wait for, so this is for a widget that keeps the pointer from what is
    /// beneath it, reads its input by a handler or its hover off the response, or takes a part of the
    /// wheel.
    #[inline]
    fn sense(mut self, s: Sense) -> Self {
        self.configure().node.flags.set_sense(s);
        self
    }

    /// Suppress this node's interactions and cascade to descendants. It keeps its [`Sense`] and
    /// still takes hover, press and wheel from what it covers, but answers none.
    #[inline]
    fn disabled(mut self, disabled: bool) -> Self {
        self.configure().node.flags.set_disabled(disabled);
        self
    }

    /// Make this node eligible for keyboard focus, on a press and as a Tab stop. Default `false`.
    /// Disabled or invisible nodes are excluded regardless.
    #[inline]
    fn focusable(mut self, focusable: bool) -> Self {
        self.configure().node.flags.set_focusable(focusable);
        self
    }

    /// Have the widget take the focus in the frame it first shows, as a field a click brings up
    /// does. Its [`focusable`](Self::focusable) still says whether it can. Of two in one frame the
    /// last recorded takes it. Default `false`. As HTML's
    /// [`autofocus`](https://developer.mozilla.org/docs/Web/HTML/Reference/Global_attributes/autofocus),
    /// where the first takes it.
    ///
    /// # Panics
    ///
    /// Once the id is resolved, which has taken the focus or not by then.
    #[inline]
    #[track_caller]
    fn autofocus(mut self, autofocus: bool) -> Self {
        assert!(
            matches!(self.configure().ident, Ident::Recipe(_)),
            "`autofocus` is set before the widget's id is resolved",
        );
        self.configure().node.autofocus = autofocus;
        self
    }

    /// Whether Tab stops here when [`focusable`](Self::focusable). Default `true`; `false` keeps
    /// press focus but leaves the Tab order, as WPF's `IsTabStop`. Tab goes on from where it stands
    /// while it holds the focus.
    #[inline]
    fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.configure().node.flags.set_tab_stop(tab_stop);
        self
    }

    /// Make this node a group whose stops the arrow keys along `axis` move focus
    /// between (menus, radio groups, toolbars), wrapping, and Home and End move to the
    /// first and the last of. Keys a scope inside the group claims are its own, so a
    /// text field in a toolbar keeps its caret keys.
    #[inline]
    fn arrow_focus(mut self, axis: Axis) -> Self {
        self.configure().node.flags.set_arrow_focus(Some(axis));
        self
    }

    /// This node's key in the Tab order. Default `0`; ascending, equal indices in record order, as
    /// WPF's `TabIndex`.
    #[inline]
    fn tab_idx(mut self, idx: i16) -> Self {
        self.configure().node.tab_idx = idx;
        self
    }

    /// Make this node an input scope taking `takes` while active: the classes of a
    /// [`KeyFilter`](crate::KeyFilter), or a [`KeyScope`] of classes and chords. A key press walks
    /// the active path deepest-first to the first scope that takes it, so a focused text field owns
    /// the `Ctrl+Z` it names while `Ctrl+S` passes on. A scope cuts no layer off; an overlay does,
    /// through [`OverlayScope::claim`](crate::widget::OverlayScope::claim). Not focus.
    /// [`KeyFilter::NONE`](crate::KeyFilter::NONE) clears it.
    #[inline]
    fn input_scope(mut self, takes: impl Into<KeyScope>) -> Self {
        self.configure().node.set_key_scope(takes.into());
        self
    }

    /// Three-state visibility. See [`Visibility`].
    #[inline]
    fn visibility(mut self, v: Visibility) -> Self {
        self.configure().node.visibility = v;
        self
    }

    /// How this node's rect cuts its body. See [`ClipMode`].
    #[inline]
    fn clip(mut self, mode: ClipMode) -> Self {
        self.configure().node.clip = Some(mode);
        self
    }
}

/// The theme half of [`Configure`]: fill a field only where the caller stayed silent, for a
/// wrapper that themes a builder it holds after its caller's setters ran, as
/// `ColorButton` dresses the picker it is handed. For widget authors,
/// exported through `widget`; an app's `default_*` would read as the plain
/// setter. Blanket-implemented for every `Configure`.
#[expect(
    clippy::return_self_not_must_use,
    reason = "a setter called on a borrowed widget is called for its write"
)]
pub trait ConfigureDefaults: Configure {
    /// Identity to fall back on when the caller set none; an auto id doesn't count.
    #[inline]
    fn default_id(mut self, id: WidgetId) -> Self {
        if self.configure().has_auto_id() {
            self.id(id)
        } else {
            self
        }
    }

    /// The size to fall back on, on each axis the caller left unset.
    ///
    /// # Panics
    ///
    /// Panics unless each bare number is a [length](crate::widget::domain::is_length), even where
    /// the caller set a size.
    #[inline]
    #[track_caller]
    fn default_size(self, s: impl Into<SizeSpec>) -> Self {
        let s = s.into();
        self.default_width(s.w()).default_height(s.h())
    }

    /// The width to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless a bare number is a [length](crate::widget::domain::is_length), even where the
    /// caller set a width.
    #[inline]
    #[track_caller]
    fn default_width(mut self, w: impl Into<Sizing>) -> Self {
        self.configure().node.width.fill_size(w.into());
        self
    }

    /// The height to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless a bare number is a [length](crate::widget::domain::is_length), even where the
    /// caller set a height.
    #[inline]
    #[track_caller]
    fn default_height(mut self, h: impl Into<Sizing>) -> Self {
        self.configure().node.height.fill_size(h.into());
        self
    }

    /// Padding to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [length lane](crate::widget::domain::is_length_lane), even
    /// where the caller set a padding.
    #[inline]
    #[track_caller]
    fn default_padding(mut self, p: impl Into<Spacing>) -> Self {
        self.configure().node.fill_padding(p.into());
        self
    }

    /// Margin to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless every edge is a [lane](crate::widget::domain::is_lane), even where the
    /// caller set a margin.
    #[inline]
    #[track_caller]
    fn default_margin(mut self, m: impl Into<Spacing>) -> Self {
        self.configure().node.fill_margin(m.into());
        self
    }

    /// Alignment to fall back on, per axis.
    #[inline]
    fn default_align(mut self, a: impl Into<Align>) -> Self {
        self.configure().node.fill_align(a.into());
        self
    }

    /// Lower size bound to fall back on, on each axis the caller left unset. It yields to the
    /// upper bound the caller set there.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [lengths](crate::widget::domain::is_length), even where the
    /// caller set a bound.
    #[inline]
    #[track_caller]
    fn default_min_size(self, s: impl Into<Size>) -> Self {
        let Size { w, h } = s.into();
        self.default_min_width(w).default_min_height(h)
    }

    /// Lower bound of the width to fall back on, as [`Self::default_min_size`].
    ///
    /// # Panics
    ///
    /// Panics unless `w` is a [length](crate::widget::domain::is_length), even where the caller
    /// set a bound.
    #[inline]
    #[track_caller]
    fn default_min_width(mut self, w: f32) -> Self {
        self.configure().node.width.fill_min(w);
        self
    }

    /// Lower bound of the height to fall back on, as [`Self::default_min_size`].
    ///
    /// # Panics
    ///
    /// Panics unless `h` is a [length](crate::widget::domain::is_length), even where the caller
    /// set a bound.
    #[inline]
    #[track_caller]
    fn default_min_height(mut self, h: f32) -> Self {
        self.configure().node.height.fill_min(h);
        self
    }

    /// Upper size bound to fall back on, on each axis the caller left unset. It yields to the
    /// lower bound the caller set there.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [extents](crate::widget::domain::is_extent), even where the
    /// caller set a bound.
    #[inline]
    #[track_caller]
    fn default_max_size(self, s: impl Into<Size>) -> Self {
        let Size { w, h } = s.into();
        self.default_max_width(w).default_max_height(h)
    }

    /// Upper bound of the width to fall back on, as [`Self::default_max_size`].
    ///
    /// # Panics
    ///
    /// Panics unless `w` is an [extent](crate::widget::domain::is_extent), even where the caller
    /// set a bound.
    #[inline]
    #[track_caller]
    fn default_max_width(mut self, w: f32) -> Self {
        self.configure().node.width.fill_max(w);
        self
    }

    /// Upper bound of the height to fall back on, as [`Self::default_max_size`].
    ///
    /// # Panics
    ///
    /// Panics unless `h` is an [extent](crate::widget::domain::is_extent), even where the caller
    /// set a bound.
    #[inline]
    #[track_caller]
    fn default_max_height(mut self, h: f32) -> Self {
        self.configure().node.height.fill_max(h);
        self
    }

    /// Clip mode to fall back on when the caller set none.
    #[inline]
    fn default_clip(mut self, mode: ClipMode) -> Self {
        self.configure().node.clip.get_or_insert(mode);
        self
    }
}

impl<T: Configure> ConfigureDefaults for T {}

impl Configure for &mut Widget {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self
    }
}
