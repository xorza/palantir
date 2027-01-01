//! A strip over a content area.

use crate::layouts::stack::Stack;
use std::hash::Hash;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::panel::Panel;
use crate::widgets::tabs::tab_item::{TabItem, TabItemBuf};
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_operation::TabOperation;
use crate::widgets::tabs::tab_strip::{TabOverflow, TabStrip};
use crate::widgets::tabs::tabs_theme::TabsTheme;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{Configure, Recording, Response, Sizing, WidgetId};

/// A tab strip over a content area, which shows the page at the index the app keeps. It takes
/// its options and a label for each as [`ComboBox`](crate::ComboBox) does, but names a page by its
/// index, not by a reference: closing or moving a tab would leave a reference stale or naming another
/// page. For a docked pane tree use [`DockView`](crate::DockView).
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::TabbedView;
/// # fn color<A>(_: &mut Ui<A>) {}
/// # fn geometry<A>(_: &mut Ui<A>) {}
/// # fn metadata<A>(_: &mut Ui<A>) {}
/// enum Action { Page(usize) }
///
/// fn inspector(ui: &mut Ui<Action>, page: usize) {
///     TabbedView::new(page, &["Color", "Geometry", "Metadata"], |name| name)
///         .show(ui, |ui, page| match page {
///             0 => color(ui),
///             1 => geometry(ui),
///             _ => metadata(ui),
///         })
///         .on_change(ui, Action::Page);
/// }
/// ```
///
/// The index is coerced for display: past the end shows the last page, an empty list none. Pages
/// that close or move are the app's to close and move, by the [`TabOperation`] a row of
/// [`on_event`](palantir_core::Response::on_event) gives. A drag shows the strip's insertion caret,
/// and Escape cancels it. Chips are keyed by index unless [`keyed`](Self::keyed) names a key per
/// page, which a list that closes or reorders pages needs.
///
/// A body records under its page's key, so two pages share no widget state. The state of a page
/// switched away from goes with its widgets, and the page starts afresh.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct TabbedView<'a, S, L, K = fn(usize, &S) -> TabKey> {
    widget: Widget,
    selected: usize,
    options: &'a [S],
    label: L,
    key: K,
    closable: bool,
    draggable: bool,
    overflow: TabOverflow,
    style: Option<&'a TabsTheme>,
    menu_style: Option<&'a MenuTheme>,
}

impl<'a, S, L: Fn(&S) -> &str> TabbedView<'a, S, L> {
    /// A tabbed view over `options`, page `selected` shown; `label` reads each page's text. Fills
    /// both axes by default.
    #[track_caller]
    pub fn new(selected: usize, options: &'a [S], label: L) -> Self {
        Self {
            widget: Widget::new(),
            selected,
            options,
            label,
            key: idx_key::<S>,
            closable: false,
            draggable: false,
            overflow: TabOverflow::default(),
            style: None,
            menu_style: None,
        }
    }

    /// Key each page by `key(page)` rather than by index, so hover, animation and the
    /// body's state follow the page when pages close or reorder; keys unique.
    pub fn keyed<H: Hash>(
        self,
        key: impl Fn(&S) -> H,
    ) -> TabbedView<'a, S, L, impl Fn(usize, &S) -> TabKey> {
        TabbedView {
            widget: self.widget,
            selected: self.selected,
            options: self.options,
            label: self.label,
            key: move |_: usize, page: &S| TabKey::from_hash(key(page)),
            closable: self.closable,
            draggable: self.draggable,
            overflow: self.overflow,
            style: self.style,
            menu_style: self.menu_style,
        }
    }
}

impl<'a, S, L: Fn(&S) -> &str, K: Fn(usize, &S) -> TabKey> TabbedView<'a, S, L, K> {
    /// Whether each chip carries a close button, which gives a [`TabOperation::Close`]. Default
    /// `false`: the app removes the page.
    pub const fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Whether a chip may be dragged onto another slot, which gives a [`TabOperation::Move`].
    /// Default `false`: the app moves the page.
    pub const fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    /// What the strip does with chips that do not fit; default
    /// [`TabOverflow::Scroll`].
    pub const fn overflow(mut self, overflow: TabOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// Per-instance override of [`WidgetsTheme::tabs`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a TabsTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Per-instance override of [`WidgetsTheme::menu`] for the overflow menu.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = valid::style(s);
        self
    }

    /// Record the strip and the page under it; `body` runs once with the visible page's index
    /// into `options`, or not at all with no pages, and what it returns comes back as
    /// [`Response::inner`].
    #[track_caller]
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U, usize) -> R,
    ) -> Response<TabOperation, Option<R>> {
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let t = self.style.unwrap_or(&theme.tabs);
        let Self {
            mut widget,
            selected,
            options,
            label,
            key,
            closable,
            draggable,
            overflow,
            style: _,
            menu_style,
        } = self;
        let shown = domain::idx(selected, options.len());
        widget.configure().default_size(Sizing::FILL);
        let response = widget.response(ui.recorder()).making();
        let strip_id = TabbedView::strip_id(response.id);
        let inner = widget.record(ui, None, Stack::col(), |ui| {
            let strip = ui.with_state::<TabItemBuf, _>(strip_id, |ui, buf| {
                buf.items.clear();
                buf.items.reserve(options.len());
                for (idx, option) in options.iter().enumerate() {
                    let text = ui.recorder().intern(label(option));
                    buf.items.push(TabItem {
                        key: key(idx, option),
                        label: text,
                        closable,
                        draggable,
                    });
                }
                TabStrip::new(&buf.items)
                    .id(strip_id)
                    .selected_idx(shown)
                    .overflow(overflow)
                    .style(t)
                    .menu_style(menu_style)
                    .show(ui, |ui, chip| chip.show_label(ui.recorder()))
            });
            response.pass_events(ui.recorder(), &strip);
            Panel::vstack()
                .id(response.id.with("content"))
                .size(Sizing::FILL)
                .show(ui, |ui| {
                    let page = shown?;
                    let key = key(page, &options[page]);
                    let body = Panel::vstack()
                        .id(response.id.with(("body", key)))
                        .size(Sizing::FILL)
                        .show(ui, |ui| body(ui, page));
                    Some(body.inner)
                })
                .inner
        });
        response.with_inner(inner)
    }
}

impl TabbedView<'_, (), ()> {
    /// The id of the strip of the view `view`, which [`TabStrip::chip_id`] and
    /// [`TabStrip::dragging`] take.
    pub fn strip_id(view: WidgetId) -> WidgetId {
        view.with("strip")
    }
}

impl<S, L, K> Configure for TabbedView<'_, S, L, K> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

fn idx_key<S>(idx: usize, _: &S) -> TabKey {
    TabKey::from_hash(idx)
}
