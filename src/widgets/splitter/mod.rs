//! Two panes divided by a draggable rule: the widget, its per-pane bodies, and the
//! split size it keeps between frames.

pub(crate) mod split_half;
pub(crate) mod split_size;

use crate::common::content_hash::ContentHash;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::track::Track;
use crate::primitives::math::domain;
use crate::primitives::paint::chrome::Chrome;
use crate::theme::splitter::SplitterTheme;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::{AxisEnd, AxisKeys};
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::window::cursor_icon::CursorIcon;

/// Two panes split by a draggable divider: [`Splitter::row`] side by side,
/// [`Splitter::col`] stacked, [`Splitter::along`] either. The caller owns the split as a
/// [`SplitSize`]: a ratio, the first pane's share of the free space, or one pane's pixels. A
/// drag keeps its shape. While dragging, the pointer target feeds layout at once and the
/// content-constrained size is written back on the next record. Double-clicking the divider
/// recenters it, a ratio to `0.5` and a fixed pane to half the split. Visuals come from
/// [`crate::SplitterTheme`] (slot `splitter`).
///
/// One Grid owns the pane tracks and the visible `rule_thickness` seam; the wide grab target is a
/// late-recorded overlay in the rule's cell, so layout places it at the content-constrained
/// boundary without a second pass. [`Splitter::show`] records both panes through one `FnMut` body,
/// called with [`SplitHalf::First`] then [`SplitHalf::Second`], so a recursive pane tree can
/// capture its response mutably once.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Splitter<'a> {
    widget: Widget,
    size: &'a mut SplitSize,
    axis: Axis,
    min_pane: f32,
    min_ratio: f32,
    of: Option<ContentHash>,
    style: Option<&'a SplitterTheme>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct SplitterState {
    /// The split this records ([`Splitter::split_key`]).
    of: Option<ContentHash>,
    drag: Option<SeamDrag>,
    sync: Option<PendingSync>,
}

/// A live drag, as it latched.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SeamDrag {
    /// The first pane's extent, px: it follows the drag's travel from there, so a press off the
    /// seam's center keeps its grab offset, as a scroll thumb's drag does.
    first: f32,
    /// What the release commits a change from.
    start: SplitSize,
}

/// The size was moved, and the next record writes back what the panes were arranged at.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PendingSync {
    /// A key or a reset moved it from this size, so the write commits where it differs. `None`
    /// under a drag, which commits on its release.
    commit_from: Option<SplitSize>,
}

impl<'a> Splitter<'a> {
    /// Side-by-side panes with a vertical divider bar, split as `size`.
    #[track_caller]
    pub fn row(size: &'a mut SplitSize) -> Self {
        Self::along(Axis::X, size)
    }

    /// Stacked panes with a horizontal divider bar, split as `size`.
    #[track_caller]
    pub fn col(size: &'a mut SplitSize) -> Self {
        Self::along(Axis::Y, size)
    }

    /// Panes laid along `axis`, with the divider bar across it, split as `size`. [`Axis::X`] is
    /// [`Self::row`].
    #[track_caller]
    pub fn along(axis: Axis, size: &'a mut SplitSize) -> Self {
        Self {
            widget: Widget::grid(),
            size,
            axis,
            min_pane: 0.0,
            min_ratio: 0.0,
            of: None,
            style: None,
        }
    }

    /// Floor either pane's split-axis extent at `px`, a *length*, while dragging, and under a
    /// fixed [`SplitSize`] at every size: the other pane keeps it, and the fixed pane gives way
    /// toward it. Default `0.0`.
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub const fn min_pane(mut self, px: f32) -> Self {
        self.min_pane = domain::length(px);
        self
    }

    /// Floor either pane's share of the free space at `ratio` while dragging, beside
    /// [`Self::min_pane`]'s length, for an owner that clamps the ratio it stores: a drag
    /// past that clamp would snap back on release. Default `0.0`.
    ///
    /// # Panics
    ///
    /// Panics unless `ratio` is in `0.0..=0.5`, as two floors above a half cannot both hold.
    #[track_caller]
    pub const fn min_ratio(mut self, ratio: f32) -> Self {
        assert!(ratio >= 0.0, "a ratio floor must be at least 0.0");
        assert!(ratio <= 0.5, "a ratio floor must be at most 0.5");
        self.min_ratio = ratio;
        self
    }

    /// Name the split, for an owner whose ids can pass from one split to another: a drag and a
    /// size to write back that began under another name are dropped. Refused: a divider id from the
    /// name, a public change for the same result.
    pub(crate) const fn split_key(mut self, key: ContentHash) -> Self {
        self.of = Some(key);
        self
    }

    /// Per-instance override of [`Theme::splitter`](crate::Theme::splitter).
    pub fn style(mut self, s: impl Into<Option<&'a SplitterTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Record both panes and the divider between them; `body` runs once per
    /// [`SplitHalf`]. The divider drags the bound size; as for
    /// [`Slider`](crate::Slider), `changed` is set on every frame the size moves
    /// and `committed` on the frame a drag releases, or a key's step or a double-click reset
    /// lands, where the size left the one the gesture began at.
    ///
    /// **The binding trails the drawn divider by one frame while it moves**: layout follows the
    /// pointer at once, but the size written back is the one the panes were arranged at, so a
    /// content floor is never overridden.
    pub fn show<U: Recording>(
        mut self,
        ui: &mut U,
        mut body: impl FnMut(&mut U, SplitHalf),
    ) -> ValueResponse {
        self.widget
            .configure()
            .default_size(SizeSpec::FILL)
            .default_clip(ClipMode::Rect);
        let response = self.widget.response(ui.recorder());
        let id = response.id;
        let input = *self.size;

        let theme = self
            .style
            .unwrap_or_else(|| &ui.recorder().theme().splitter);
        let grab_thickness = domain::length_at_least(theme.grab_thickness, 1.0);
        let rule_thickness = domain::length_at_least(theme.rule_thickness, 0.0);
        let rule_color = theme.rule;
        let hovered_color = theme.rule_hovered;
        let active_color = theme.rule_active;

        let divider_id = id.with("divider");
        // The cascade carries `disabled` to the divider a frame late; folded here, a splitter
        // disabled mid-drag stops painting and steering at once.
        let mut divider = ui.recorder().response_for(divider_id);
        divider.merge_disabled(response.disabled);
        // A Tab stop taking the `CARET` keys as WAI-ARIA's window splitter does;
        // built here so it reads its keys before the grid records.
        let mut divider_widget = Widget::leaf()
            .id(divider_id)
            .sense(Sense::DRAG)
            .focusable(true)
            .input_scope(KeyFilter::CARET);
        let axis = self.axis;
        let panes = Panes {
            first: id.with("first"),
            second: id.with("second"),
            axis,
        };

        let row = ui.recorder().state::<SplitterState>(id).copied();
        let empty = SplitterState {
            of: self.of,
            ..SplitterState::default()
        };
        let state = row.filter(|row| row.of == self.of).unwrap_or(empty);
        // The panes as last frame arranged them, which the drag, the keys and the size written
        // back all read.
        let seam = panes.seam(ui.recorder(), self.min_pane, self.min_ratio);
        let synced_size = state
            .sync
            .and(seam)
            .map(|seam| input.with_first(seam.first, seam.span));
        let synced = synced_size.is_some();
        let size = synced_size.unwrap_or_else(|| input.sanitized());
        let mut layout_size = size;
        let mut drag = None;
        // A sync that did not land waits for one that does.
        let mut sync = state.sync.filter(|_| !synced);
        let step_sync = PendingSync {
            commit_from: sync.and_then(|sync| sync.commit_from).or(Some(size)),
        };
        if !response.disabled {
            if let Some(travel) = divider.left.drag.delta() {
                // Latched where the drag starts alone, as the travel is from the press: later, the
                // seam has moved by a part of it. Kept through a frame whose panes have no extent.
                drag = if divider.left.drag.started() {
                    seam.map(|seam| SeamDrag {
                        first: seam.first,
                        start: size,
                    })
                } else {
                    state.drag
                };
                if let (Some(latched), Some(seam)) = (drag, seam) {
                    layout_size = seam.size_at(size, latched.first + axis.main_v(travel));
                    sync = Some(sync.unwrap_or(PendingSync { commit_from: None }));
                }
            }
            if divider.double_clicked() {
                layout_size = match (size, seam) {
                    (SplitSize::Fixed { half, .. }, Some(seam)) => SplitSize::Fixed {
                        half,
                        px: seam.span * 0.5,
                    },
                    (SplitSize::Fixed { .. }, None) => size,
                    (SplitSize::Ratio(_), _) => SplitSize::HALF,
                };
                sync = Some(step_sync);
            }
            // WAI-ARIA window splitter keys: arrows move the seam a step (ten with Shift), Home/End
            // go to either end, through the drag's mapping (same floors), committed as a reset is.
            if ui.recorder().holds_keys(divider_id)
                && let Some(seam) = seam
            {
                let keys = match axis {
                    Axis::X => AxisKeys::SPLITTER_X,
                    Axis::Y => AxisKeys::SPLITTER_Y,
                };
                let travel = keys.read(&mut divider_widget, ui.recorder());
                let target = match travel.end {
                    Some(AxisEnd::Start) => Some(0.0),
                    Some(AxisEnd::End) => Some(seam.span),
                    None => {
                        (travel.steps != 0).then_some(seam.first + travel.steps as f32 * KEY_STEP)
                    }
                };
                if let Some(first) = target {
                    layout_size = seam.size_at(size, first);
                    sync = Some(step_sync);
                }
            }
        }
        *self.size = size;
        let changed = size.differs(input);
        let left = |from: Option<SplitSize>| from.is_some_and(|from| size.differs(from));
        let released = divider.left.drag.ended() && left(state.drag.map(|latched| latched.start));
        let landed = synced && left(state.sync.and_then(|sync| sync.commit_from));
        let committed = !response.disabled && (released || landed);

        // Written only on a change (an absent row reads as empty), so a splitter that never
        // resizes mints no row.
        let next = SplitterState {
            of: self.of,
            drag,
            sync,
        };
        if next != row.unwrap_or(empty) {
            ui.with_state::<SplitterState, _>(id, |_, s| *s = next);
        }

        let bar_fill = if divider.left.drag.is_live() {
            Some(active_color)
        } else if divider.hovered() {
            Some(hovered_color)
        } else {
            None
        };
        // Resize cursor while the divider is hot, keyed off the drag first:
        // mid-drag the pointer leaves the thin bar and `hovered` is capture-gated.
        if bar_fill.is_some() {
            ui.recorder().request_cursor(CursorIcon::resize_along(axis));
        }
        let bar_chrome = bar_fill.map_or_default(Chrome::new);
        let rule_chrome = Chrome::new(rule_color);

        let [first_track, second_track] = layout_size.tracks(self.min_pane);
        let main_tracks = [first_track, Track::fixed(rule_thickness), second_track];
        let cross_tracks = [Track::FILL];
        let [rows, cols] = axis.rows_cols(&main_tracks[..], &cross_tracks[..]);
        self.widget.grid_tracks(ui.recorder(), rows, cols);
        // The middle track *is* the seam, so the grid owes no spacing; a caller's
        // `gap` would push the panes off the rule.
        self.widget.configure().gap(0.0).line_gap(0.0);
        self.widget.record(ui, None, |ui| {
            panes.record(ui, SplitHalf::First, |ui| body(ui, SplitHalf::First));

            Widget::leaf()
                .id(id.with("rule"))
                .size(SizeSpec::FILL)
                .grid_cell(GridCell::along(axis, 1))
                .record(ui, Some(&rule_chrome), |_| {});

            panes.record(ui, SplitHalf::Second, |ui| body(ui, SplitHalf::Second));

            let inset = (rule_thickness - grab_thickness) * 0.5;
            divider_widget
                .size(SizeSpec::FILL)
                .margin(axis.compose_spacing(inset, 0.0))
                .grid_cell(GridCell::along(axis, 1))
                .record(ui, Some(&bar_chrome), |_| {});
        });

        ValueResponse {
            response,
            changed,
            committed,
        }
    }
}

impl Configure for Splitter<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[derive(Clone, Copy, Debug)]
struct Panes {
    first: WidgetId,
    second: WidgetId,
    axis: Axis,
}

impl Panes {
    /// Record the `half` pane in its grid cell, either side of the rule's.
    fn record<U: Recording>(self, ui: &mut U, half: SplitHalf, body: impl FnOnce(&mut U)) {
        let (id, main_cell) = match half {
            SplitHalf::First => (self.first, 0),
            SplitHalf::Second => (self.second, 2),
        };
        Widget::zstack()
            .id(id)
            .size(SizeSpec::FILL)
            .clip_rect()
            .grid_cell(GridCell::along(self.axis, main_cell))
            .record(ui, None, body);
    }

    /// The seam where the panes were arranged: past a content floor, that is not where the bound
    /// size puts it. `None` before their first layout, and while they have no extent to share.
    fn seam(self, ui: &Recorder, min_pane: f32, min_ratio: f32) -> Option<Seam> {
        let extent = |pane| {
            let rect = ui.response_for(pane).layout_rect?;
            Some(self.axis.main(rect.size))
        };
        let first = extent(self.first)?;
        let span = first + extent(self.second)?;
        (!domain::is_invisible(span)).then_some(Seam {
            first,
            span,
            min_pane,
            min_ratio,
        })
    }
}

const KEY_STEP: f32 = 10.0;

/// The split as the divider moves it: the first pane's extent in the `span` both panes share, and
/// the floors both keep, as a length and as a share.
#[derive(Clone, Copy, Debug)]
struct Seam {
    first: f32,
    span: f32,
    min_pane: f32,
    min_ratio: f32,
}

impl Seam {
    /// `shape`'s shape with the first pane at `first`, held to the larger of the two floors, which
    /// meet at the center where the span cannot hold both.
    fn size_at(self, shape: SplitSize, first: f32) -> SplitSize {
        let Self {
            first: _,
            span,
            min_pane,
            min_ratio,
        } = self;
        let floor = min_pane.max(min_ratio * span).min(span * 0.5);
        shape.with_first(first.clamp(floor, span - floor), span)
    }
}

#[cfg(test)]
mod tests;
