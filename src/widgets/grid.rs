//! The WPF-style grid: explicit row and column tracks, children placed into named cells.

use std::rc::Rc;

use crate::primitives::layout::track::Track;
use crate::primitives::paint::chrome::Chrome;
use crate::ui::recorder::Recording;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::inner_response::InnerResponse;
use crate::widget_core::widget::Widget;

/// WPF-style grid: row + column tracks with `Pixel`/`Auto`/`Star` sizing
/// (`Fixed`/`Hug`/`Fill(weight)`) and optional `[min, max]` clamps, children placed by `(row, col)`
/// with optional spans. The layout driver documents the solver and its non-goals.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Grid<Rows = [Track; 0], Cols = [Track; 0]> {
    widget: Widget,
    rows: Rows,
    cols: Cols,
    chrome: Option<Chrome>,
}

impl Grid {
    /// A grid with no tracks. Give it some through [`Self::rows`] and
    /// [`Self::cols`].
    #[track_caller]
    pub fn new() -> Self {
        Self {
            widget: Widget::grid(),
            rows: [],
            cols: [],
            chrome: None,
        }
    }
}

impl<Rows, Cols> Grid<Rows, Cols> {
    /// The row tracks, as anything that borrows a `[Track]`.
    pub fn rows<NewRows: AsRef<[Track]>>(self, rows: NewRows) -> Grid<NewRows, Cols> {
        Grid {
            widget: self.widget,
            rows,
            cols: self.cols,
            chrome: self.chrome,
        }
    }

    /// The column tracks. See [`Self::rows`].
    pub fn cols<NewCols: AsRef<[Track]>>(self, cols: NewCols) -> Grid<Rows, NewCols> {
        Grid {
            widget: self.widget,
            rows: self.rows,
            cols,
            chrome: self.chrome,
        }
    }

    /// Paints `chrome`. Unset, the theme's `panel_chrome` fills in; [`Chrome::NONE`] suppresses
    /// that.
    ///
    /// # Panics
    ///
    /// Panics unless `chrome` holds the kinds [`Chrome`] lists.
    #[track_caller]
    pub const fn chrome(mut self, chrome: Chrome) -> Self {
        chrome.validate();
        self.chrome = Some(chrome);
        self
    }

    /// Record the grid and its `body`; children name their slot with [`Configure::grid_cell`].
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<R>
    where
        Rows: AsRef<[Track]>,
        Cols: AsRef<[Track]>,
    {
        let mut widget = self.widget;
        widget.grid_tracks(ui.recorder(), self.rows.as_ref(), self.cols.as_ref());

        // A handle, not a borrow: `show` reborrows `ui` mutably.
        let theme = Rc::clone(ui.recorder().theme());
        widget.configure().default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        widget.show(ui, chrome, body)
    }
}

impl<Rows, Cols> Configure for Grid<Rows, Cols> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::math::domain::MAX_LANE;
    use crate::widget_core::configure::Configure;
    use crate::widgets::grid::Grid;

    /// Spacing goes through the node column's shared setters.
    #[test]
    fn gaps_validate_and_store_values() {
        let configured = Grid::new().line_gap(3.0).gap(5.0);
        assert_eq!(configured.widget.authored().line_gap(), Some(3.0));
        assert_eq!(configured.widget.authored().gap(), Some(5.0));

        let edge = Grid::new().line_gap(MAX_LANE).gap(0.0);
        assert_eq!(edge.widget.authored().line_gap(), Some(MAX_LANE));
        assert_eq!(edge.widget.authored().gap(), Some(0.0));
    }
}
