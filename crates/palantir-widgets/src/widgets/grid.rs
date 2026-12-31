//! The WPF-style grid: explicit row and column tracks, children recorded into named cells.

use std::convert::Infallible;

use crate::layouts::grid_cell::GridCell;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::track::Track;

use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{Align, Chrome, Configure, Recording, Response};

/// WPF-style grid: row + column tracks with `Pixel`/`Auto`/`Star` sizing
/// (`Fixed`/`Hug`/`Fill(weight)`) and optional `[min, max]` clamps, children in the cells their
/// [`GridScope`] puts them in, with optional spans. A `Hug` track gives way toward its content's
/// least before a `Fill` one goes below its own, and a `Fill` track shares by weight what the
/// others leave.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Grid<'a> {
    widget: Widget,
    layout: GridLayout,
    rows: &'a [Track],
    cols: &'a [Track],
    chrome: Option<Chrome>,
}

/// The body of a [`Grid`] being recorded, which puts the children in its cells. It holds the
/// record, so nothing nested in the grid can put a child by it:
///
/// ```
/// # use palantir_core::Ui;
/// # use palantir_widgets::{Grid, Panel, Text, Track};
/// fn pair<A>(ui: &mut Ui<A>) {
///     let cols = [Track::HUG, Track::FILL];
///     Grid::new().cols(&cols).rows(&[Track::HUG]).show(ui, |grid| {
///         grid.cell((0, 0), |ui| Text::new("Name").show(ui));
///         grid.cell((0, 1), |ui| Panel::vstack().show(ui, |ui| Text::new("Ada").show(ui)));
///     });
/// }
/// ```
///
/// A child of a panel in the grid is none of the grid's, so this does not compile:
///
/// ```compile_fail,E0500
/// # use palantir_core::Ui;
/// # use palantir_widgets::{Grid, Panel, Text};
/// # fn pair<A>(ui: &mut Ui<A>) {
/// Grid::new().show(ui, |grid| {
///     Panel::vstack().show(grid.ui(), |_| {
///         grid.cell((0, 0), |ui| Text::new("Name").show(ui));
///     });
/// });
/// # }
/// ```
#[derive(Debug)]
pub struct GridScope<'u, U> {
    ui: &'u mut U,
}

impl<U: Recording> GridScope<'_, U> {
    /// The record, for what stands between the children: a shape of the grid's own, a text to make.
    #[inline]
    pub const fn ui(&mut self) -> &mut U {
        self.ui
    }

    /// Records `body` with each widget it records in the grid in `cell`: a bare `(row, col)` or a
    /// [`GridCell`]. Two in one cell stand over each other, and one recorded outside any `cell`
    /// stands in the first.
    ///
    /// A cell past the tracks is coerced at layout, as the track lists change at run time: the row
    /// and column to the last track, each span to the tracks left.
    #[track_caller]
    pub fn cell<R>(&mut self, cell: impl Into<GridCell>, body: impl FnOnce(&mut U) -> R) -> R {
        self.ui.with_child_data(cell.into(), body)
    }
}

impl<'a> Grid<'a> {
    /// A grid with no tracks. Give it some through [`Self::rows`] and
    /// [`Self::cols`].
    #[track_caller]
    pub fn new() -> Self {
        Self {
            widget: Widget::new(),
            layout: GridLayout::new(),
            rows: &[],
            cols: &[],
            chrome: None,
        }
    }

    /// The row tracks.
    pub const fn rows(mut self, rows: &'a [Track]) -> Self {
        self.rows = rows;
        self
    }

    /// The column tracks.
    pub const fn cols(mut self, cols: &'a [Track]) -> Self {
        self.cols = cols;
        self
    }

    /// Space between the columns.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn gap(mut self, gap: f32) -> Self {
        self.layout = self.layout.gap(gap);
        self
    }

    /// Space between the rows.
    ///
    /// # Panics
    ///
    /// Panics unless `gap` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn line_gap(mut self, gap: f32) -> Self {
        self.layout = self.layout.line_gap(gap);
        self
    }

    /// Where a child stands in its cell on an axis its own
    /// [`align`](palantir_core::Configure::align) leaves `Auto`, which it else stretches over: an [`Align`] for both, or an [`HAlign`](palantir_core::HAlign) or a
    /// [`VAlign`](palantir_core::VAlign) for one.
    pub fn child_align(mut self, align: impl Into<Align>) -> Self {
        self.layout = self.layout.child_align(align);
        self
    }

    /// Paints `chrome`. Unset, the theme's `panel_chrome` fills in; [`Chrome::NONE`] suppresses
    /// that.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub fn chrome(mut self, chrome: Chrome) -> Self {
        valid::chrome(&chrome);
        self.chrome = Some(chrome);
        self
    }

    /// Records the grid and its `body`, which puts each child by the scope it gets.
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut GridScope<'_, U>) -> R,
    ) -> Response<Infallible, R> {
        // A handle, not a borrow: the record reborrows `ui` mutably.
        let theme = ui.recorder().theme_part::<WidgetsTheme>();
        let widget = self.widget.default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        let layout = self.layout.tracks(self.rows, self.cols);
        widget.show(ui, chrome, layout, |ui| body(&mut GridScope { ui }))
    }
}

impl Configure for Grid<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        &mut self.widget
    }
}
