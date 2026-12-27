//! A strip over a content area.

use std::hash::Hash;
use std::rc::Rc;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::math::domain;
use crate::theme::menu::MenuTheme;
use crate::theme::tabs::TabsTheme;
use crate::ui::behavior::Hears;
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::panel::Panel;
use crate::widgets::tabs::tab_item::{TabItem, TabItemBuf};
use crate::widgets::tabs::tab_key::TabKey;
use crate::widgets::tabs::tab_operation::TabOperation;
use crate::widgets::tabs::tab_strip::{TabOverflow, TabStrip};

/// A tab strip over a content area, which shows the page at the index the app keeps. It takes an
/// option slice and a [`labeled`](Self::labeled) escape as [`ComboBox`](crate::ComboBox) does, but
/// names a page by its index, not by a reference: closing or moving a tab would leave a reference
/// stale or naming another page. For a docked pane tree use [`DockView`](crate::DockView).
///
/// ```
/// # use palantir::{TabbedView, Ui};
/// # fn color<A>(_: &mut Ui<A>) {}
/// # fn geometry<A>(_: &mut Ui<A>) {}
/// # fn metadata<A>(_: &mut Ui<A>) {}
/// enum Action { Page(usize) }
///
/// fn inspector(ui: &mut Ui<Action>, page: usize) {
///     TabbedView::new(page, &["Color", "Geometry", "Metadata"])
///         .show(ui, |ui, page| match page {
///             0 => color(ui),
///             1 => geometry(ui),
///             _ => metadata(ui),
///         })
///         .response
///         .on_activate(ui, Action::Page);
/// }
/// ```
///
/// The index is coerced for display: past the end shows the last page, an empty list none. Pages
/// that close or move are the app's to close and move, by the [`TabOperation`] a row of
/// [`on_operation`](crate::Response::on_operation) gives. A drag shows the strip's insertion caret,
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

impl<'a, S: AsRef<str>> TabbedView<'a, S, fn(&S) -> &str> {
    /// A tabbed view over pages that are themselves named by text.
    #[track_caller]
    pub fn new(selected: usize, options: &'a [S]) -> Self {
        Self::labeled(selected, options, S::as_ref)
    }
}

impl<'a, S, L: Fn(&S) -> &str> TabbedView<'a, S, L> {
    /// A tabbed view over rows that *carry* a label; `label` reads each row's text.
    #[track_caller]
    pub fn labeled(selected: usize, options: &'a [S], label: L) -> Self {
        Self {
            widget: Widget::vstack(),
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
            key: move |_: usize, page: &S| TabKey::of(key(page)),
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

    /// Per-instance override of [`Theme::tabs`](crate::Theme::tabs).
    pub fn style(mut self, s: impl Into<Option<&'a TabsTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Per-instance override of [`Theme::menu`](crate::Theme::menu) for the overflow menu.
    pub fn menu_style(mut self, s: impl Into<Option<&'a MenuTheme>>) -> Self {
        self.menu_style = s.into();
        self
    }

    /// Record the strip and the page under it; `body` runs once with the visible page's index
    /// into `options`, or not at all with no pages, and what it returns comes back as
    /// [`InnerResponse::inner`].
    #[track_caller]
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U, usize) -> R,
    ) -> InnerResponse<Option<R>, TabOperation> {
        let theme = Rc::clone(ui.recorder().theme());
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
        widget.configure().default_size(SizeSpec::FILL);
        let response = widget.response(ui.recorder());
        let strip_id = TabbedView::strip_id(response.id);
        let inner = widget.record(ui, None, |ui| {
            ui.with_state::<TabItemBuf, _>(strip_id, |ui, buf| {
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
                    .show(ui, |ui, chip| chip.show_label(ui.recorder()));
            });
            ui.recorder().hear(strip_id, response.id, PassesOn);
            Panel::vstack()
                .id(response.id.with("content"))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    let page = shown?;
                    let key = key(page, &options[page]);
                    let body = Panel::vstack()
                        .id(response.id.with(("body", key)))
                        .size(SizeSpec::FILL)
                        .show(ui, |ui| body(ui, page));
                    Some(body.inner)
                })
                .inner
        });
        InnerResponse {
            response: response.making(),
            inner,
        }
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
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// Has what the view's strip makes be the view's own.
#[derive(Debug)]
struct PassesOn;

impl Hears for PassesOn {
    type Heard = TabOperation;
    type State = ();
    type Event = TabOperation;

    fn hear(
        &mut self,
        (): &mut (),
        &operation: &TabOperation,
        _: &Window,
        _: &mut UiCommands,
        operations: &mut Vec<TabOperation>,
    ) {
        operations.push(operation);
    }
}

fn idx_key<S>(idx: usize, _: &S) -> TabKey {
    TabKey::of(idx)
}
