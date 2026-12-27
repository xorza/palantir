//! The setters every widget builder has: [`Configure`] and [`ConfigureDefaults`], written over the
//! [`Widget`] a builder holds.

use std::hash::Hash;
use std::panic::Location;

use glam::Vec2;

use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::math::domain::vec2;
use crate::scene::id_recipe::{IdRecipe, ScopedRecipe};
use crate::widget_core::widget::{Ident, Widget};

/// Mixin: a builder holding a [`Widget`] gets the setters by implementing [`Self::configure`].
///
/// A builder's setters chain by value. A widget held by reference has the same ones, for code that
/// sets a part of a builder in place: `builder.configure().gap(0.0);`.
#[expect(
    clippy::return_self_not_must_use,
    reason = "a setter called on a borrowed widget is called for its write"
)]
pub trait Configure: Sized {
    /// The widget this builder holds. The one method an implementor writes.
    fn configure(&mut self) -> &mut Widget;

    /// Override this widget's id with a hash of `key`, scoped to the parent.
    ///
    /// The default id is the widget's own call site (`*::new()` is `#[track_caller]`), so use
    /// this where the site repeats, keyed on the instance's own id rather than an unstable
    /// index or label. A `#[track_caller]` helper chains [`Self::auto_id`] instead.
    ///
    /// Same-parent sibling collisions are disambiguated but flagged with a magenta outline.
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
    /// # use palantir::{Configure, Panel, SizeSpec, Text, Ui};
    /// /// One section per caller, each with its own id.
    /// #[track_caller]
    /// fn section<A>(ui: &mut Ui<A>, title: &str, body: impl FnOnce(&mut Ui<A>)) {
    ///     Panel::vstack()
    ///         .auto_id()                 // ← the caller's location, not this one
    ///         .size(SizeSpec::FILL_W)
    ///         .show(ui, |ui| {
    ///             Text::new(title).show(ui);
    ///             body(ui);
    ///         });
    /// }
    /// ```
    #[track_caller]
    #[inline]
    fn auto_id(mut self) -> Self {
        self.configure().ident =
            Ident::Recipe(IdRecipe::Scoped(ScopedRecipe::Auto(Location::caller())));
        self
    }

    /// Both axes at once: a [`Sizing`](crate::Sizing), a bare number (fixed), a `(w, h)` pair, a
    /// [`Size`], or a named [`SizeSpec`]: `FILL`, `HUG`, `FILL_W`, `FILL_H`.
    ///
    /// # Panics
    ///
    /// Panics unless each bare number is a [length](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn size(mut self, s: impl Into<SizeSpec>) -> Self {
        self.configure().node.size = Some(s.into());
        self
    }

    /// The smallest size layout gives this node, each axis a *length*; a smaller
    /// maximum is raised to it.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [lengths](crate::widget::domain::is_length).
    #[inline]
    #[track_caller]
    fn min_size(mut self, s: impl Into<Size>) -> Self {
        self.configure().node.set_min_size(s.into());
        self
    }

    /// The largest size layout gives this node, each axis an *extent* (`+inf` is
    /// unbounded).
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [extents](crate::widget::domain::is_extent).
    #[inline]
    #[track_caller]
    fn max_size(mut self, s: impl Into<Size>) -> Self {
        self.configure().node.set_max_size(s.into());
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

    /// Absolute position inside a `Canvas` parent, each axis an *offset*. Ignored
    /// elsewhere.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [offsets](crate::widget::domain::is_offset).
    #[inline]
    #[track_caller]
    fn at(mut self, p: impl Into<Vec2>) -> Self {
        self.configure().node.pos = vec2::offset(p.into());
        self
    }

    /// Placement inside a `Grid` parent: a bare `(row, col)` or a [`GridCell`]. Default
    /// `(0, 0)`.
    ///
    /// A cell past the parent's tracks is coerced at layout, as the track lists change at run
    /// time: the row and column to the last track, each span to the tracks left.
    #[inline]
    #[track_caller]
    fn grid_cell(mut self, cell: impl Into<GridCell>) -> Self {
        self.configure().node.grid = cell.into();
        self
    }

    /// Take over `from`'s placement in its parent, not its contents or behavior, for a widget
    /// handing its slot to another mid-gesture ([`DragValue`](crate::DragValue) to
    /// [`TextEdit`](crate::TextEdit)) or recorded as two nodes ([`Scroll`](crate::Scroll)).
    /// Size, padding and transform stay the adopter's; a `None` margin keeps its themed default.
    #[inline]
    #[track_caller]
    fn adopt_placement(mut self, from: &Widget) -> Self {
        self.configure().node.adopt_placement(from.node);
        self
    }

    /// Space between siblings within a line, a *gap*, read by stacks, wrap stacks and
    /// Grid columns.
    ///
    /// # Panics
    ///
    /// Panics unless `g` is a [length lane](crate::widget::domain::is_length_lane).
    #[inline]
    #[track_caller]
    fn gap(mut self, g: f32) -> Self {
        self.configure().node.gaps.set_gap(g);
        self
    }

    /// Space between lines: wrap rows and Grid rows. Inert elsewhere. `g`: a *gap*.
    ///
    /// # Panics
    ///
    /// Panics unless `g` is a [length lane](crate::widget::domain::is_length_lane).
    #[inline]
    #[track_caller]
    fn line_gap(mut self, g: f32) -> Self {
        self.configure().node.gaps.set_line_gap(g);
        self
    }

    /// Main-axis distribution of leftover space for `HStack`/`VStack`. [`crate::Sizing::fill`]
    /// children take leftover first, so this distributes only what a max size leaves.
    #[inline]
    fn justify(mut self, j: Justify) -> Self {
        self.configure().node.justify = Some(j);
        self
    }

    /// Alignment inside the parent's inner rect: an [`Align`] for both axes, or an
    /// [`HAlign`](crate::HAlign) or [`VAlign`](crate::VAlign) for one, the other `Auto`.
    #[inline]
    fn align(mut self, a: impl Into<Align>) -> Self {
        self.configure().node.align = a.into();
        self
    }

    /// Default alignment for children whose own axis is `Auto` (CSS `align-items`): an
    /// [`Align`] for both axes, or an [`HAlign`](crate::HAlign) or [`VAlign`](crate::VAlign) for
    /// one, the other `Auto`.
    #[inline]
    fn child_align(mut self, a: impl Into<Align>) -> Self {
        self.configure().node.child_align = a.into();
        self
    }

    /// Replace what this node senses. [`Self::add_sense`] folds instead.
    #[inline]
    fn sense(mut self, s: Sense) -> Self {
        self.configure().node.flags.set_sense(s);
        self
    }

    /// Fold `s` into what this node already senses, for widgets with a non-negotiable
    /// gesture ([`crate::Scroll`] zoom needs [`Sense::PINCH`]). [`Self::sense`] would
    /// drop the caller's choice and chain order would decide.
    #[inline]
    fn add_sense(mut self, s: Sense) -> Self {
        let sense = self.configure().node.flags.sense() | s;
        self.configure().node.flags.set_sense(sense);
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
        self.configure().node.flags.set_autofocus(autofocus);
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

    /// Make this node an input scope taking `takes` while active. A key press walks the active
    /// path deepest-first to the first scope whose filter contains its
    /// [`KeyClass`](crate::KeyClass), so a focused text field owns `Ctrl+Z` while `Ctrl+S`
    /// passes on ([`KeyFilter::TEXT_FIELD`] omits `ACCELERATOR`). A scope cuts no layer off; an
    /// overlay does, through [`OverlayScope::claim`](crate::widget::OverlayScope::claim). Not
    /// focus. [`KeyFilter::NONE`] clears it.
    #[inline]
    fn input_scope(mut self, takes: KeyFilter) -> Self {
        self.configure().node.flags.set_key_filter(takes);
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
/// [`ColorButton`](crate::ColorButton) dresses the picker it is handed. For widget authors,
/// exported through [`widget`](crate::widget); an app's `default_*` would read as the plain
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

    /// The size to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless each bare number is a [length](crate::widget::domain::is_length), even where
    /// the caller set a size.
    #[inline]
    #[track_caller]
    fn default_size(mut self, s: impl Into<SizeSpec>) -> Self {
        // Converted first, so a bad fallback panics at the call site even where the caller set a
        // size.
        let s = s.into();
        self.configure().node.size.get_or_insert(s);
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

    /// Child alignment to fall back on, per axis.
    #[inline]
    fn default_child_align(mut self, a: impl Into<Align>) -> Self {
        self.configure().node.fill_child_align(a.into());
        self
    }

    /// Main-axis distribution to fall back on when the caller set none.
    #[inline]
    fn default_justify(mut self, j: Justify) -> Self {
        if self.configure().node.justify.is_none() {
            self.configure().node.justify = Some(j);
        }
        self
    }

    /// Sibling spacing to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless `g` is a [length lane](crate::widget::domain::is_length_lane), even where the caller set one.
    #[inline]
    #[track_caller]
    fn default_gap(mut self, g: f32) -> Self {
        self.configure().node.fill_gap(g);
        self
    }

    /// Spacing between lines to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless `g` is a [length lane](crate::widget::domain::is_length_lane), even where the caller set one.
    #[inline]
    #[track_caller]
    fn default_line_gap(mut self, g: f32) -> Self {
        self.configure().node.fill_line_gap(g);
        self
    }

    /// Lower size bound to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [lengths](crate::widget::domain::is_length), even where the
    /// caller set a bound.
    #[inline]
    #[track_caller]
    fn default_min_size(mut self, s: impl Into<Size>) -> Self {
        self.configure().node.fill_min_size(s.into());
        self
    }

    /// Upper size bound to fall back on when the caller set none.
    ///
    /// # Panics
    ///
    /// Panics unless both axes are [extents](crate::widget::domain::is_extent), even where the
    /// caller set a bound.
    #[inline]
    #[track_caller]
    fn default_max_size(mut self, s: impl Into<Size>) -> Self {
        self.configure().node.fill_max_size(s.into());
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
