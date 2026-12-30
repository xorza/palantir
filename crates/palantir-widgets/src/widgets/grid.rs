//! The WPF-style grid: explicit row and column tracks, children recorded into named cells.

use crate::layouts::grid_cell::GridCell;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::track::Track;
use std::rc::Rc;

use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{Align, Chrome, Configure, InnerResponse, Recording};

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

/// Puts the children of a [`Grid`] in its cells, in the body of its [`show`](Grid::show).
#[derive(Debug)]
pub struct GridScope(());

impl GridScope {
    /// Records `body` with each widget it records in the grid in `cell`: a bare `(row, col)` or a
    /// [`GridCell`]. Two in one cell stand over each other, and one recorded outside any `cell`
    /// stands in the first.
    ///
    /// A cell past the tracks is coerced at layout, as the track lists change at run time: the row
    /// and column to the last track, each span to the tracks left.
    #[expect(
        clippy::unused_self,
        clippy::needless_pass_by_ref_mut,
        reason = "held for the call, so a body can't put what is no child of this grid by it"
    )]
    #[track_caller]
    pub fn cell<U: Recording, R>(
        &mut self,
        ui: &mut U,
        cell: impl Into<GridCell>,
        body: impl FnOnce(&mut U) -> R,
    ) -> R {
        ui.with_child_data(cell.into(), body)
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
        body: impl FnOnce(&mut U, &mut GridScope) -> R,
    ) -> InnerResponse<R> {
        // A handle, not a borrow: the record reborrows `ui` mutably.
        let theme = Rc::clone(ui.recorder().theme());
        let widget = self.widget.default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        let layout = self.layout.tracks(self.rows, self.cols);
        widget.show(ui, chrome, layout, |ui| body(ui, &mut GridScope(())))
    }
}

impl Configure for Grid<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        &mut self.widget
    }
}
