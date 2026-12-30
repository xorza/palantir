//! The WPF-style grid: explicit row and column tracks, children placed into named cells.

use std::rc::Rc;

use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Widget};
use palantir_core::{Chrome, Configure, InnerResponse, Recording, Track};

/// WPF-style grid: row + column tracks with `Pixel`/`Auto`/`Star` sizing
/// (`Fixed`/`Hug`/`Fill(weight)`) and optional `[min, max]` clamps, children placed by `(row, col)`
/// with optional spans. A `Hug` track gives way toward its content's least before a `Fill` one goes
/// below its own, and a `Fill` track shares by weight what the others leave.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Grid<'a> {
    widget: Widget,
    rows: &'a [Track],
    cols: &'a [Track],
    chrome: Option<Chrome>,
}

impl<'a> Grid<'a> {
    /// A grid with no tracks. Give it some through [`Self::rows`] and
    /// [`Self::cols`].
    #[track_caller]
    pub fn new() -> Self {
        Self {
            widget: Widget::grid(),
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

    /// Record the grid and its `body`; children name their slot with [`Configure::grid_cell`].
    pub fn show<U: Recording, R>(
        self,
        ui: &mut U,
        body: impl FnOnce(&mut U) -> R,
    ) -> InnerResponse<R> {
        let mut widget = self.widget;
        widget.grid_tracks(ui.recorder(), self.rows, self.cols);

        // A handle, not a borrow: `show` reborrows `ui` mutably.
        let theme = Rc::clone(ui.recorder().theme());
        widget.configure().default_clip(theme.panel_clip);
        let chrome = self.chrome.as_ref().or(theme.panel_chrome.as_ref());
        widget.show(ui, chrome, body)
    }
}

impl Configure for Grid<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests {
    use crate::widgets::grid::Grid;
    use palantir_core::Configure;
    use palantir_core::internals::MAX_LANE;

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
