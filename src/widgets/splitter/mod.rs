//! Two panes divided by a draggable rule: the widget, its per-pane bodies, and what a drag and the
//! keys of its divider make of the split's size.

pub(crate) mod split_half;
pub(crate) mod split_size;

use crate::common::content_hash::ContentHash;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag::DragPhase;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::sizing::SizeSpec;
use crate::primitives::layout::track::Track;
use crate::primitives::math::domain;
use crate::primitives::paint::chrome::Chrome;
use crate::theme::splitter::SplitterTheme;
use crate::ui::behavior::{Behavior, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::{AxisEnd, AxisKeys, Travel};
use crate::widgets::splitter::split_half::SplitHalf;
use crate::widgets::splitter::split_size::SplitSize;
use crate::window::cursor_icon::CursorIcon;

/// Two panes split by a draggable divider: [`Splitter::row`] side by side,
/// [`Splitter::col`] stacked, [`Splitter::along`] either. The caller owns the split as a
/// [`SplitSize`]: a ratio, the first pane's share of the free space, or one pane's pixels. A
/// drag keeps its shape:
///
/// ```
/// # use palantir::{SplitHalf, SplitSize, Splitter, Ui};
/// enum Action { Split(SplitSize) }
///
/// fn panes(ui: &mut Ui<Action>, split: SplitSize) {
///     Splitter::row(split)
///         .show(ui, |ui, half| match half {
///             SplitHalf::First => {}
///             SplitHalf::Second => {}
///         })
///         .on_change(ui, Action::Split);
/// }
/// ```
///
/// Each step of a drag is a change, its end a commit, and an arrow, Home, End and a double click,
/// which recenters the divider, a ratio to `0.5` and a fixed pane to half the split, are each both
/// ([`Edit`]). The size handed over is one the panes can take: neither goes under the floors the
/// caller sets nor under what its content, as last laid out, leaves it. Visuals come from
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
    size: SplitSize,
    axis: Axis,
    min_pane: f32,
    min_ratio: f32,
    of: Option<ContentHash>,
    style: Option<&'a SplitterTheme>,
}

/// A live drag of the divider.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SeamDrag {
    /// The split it drags ([`Splitter::split_key`]).
    of: Option<ContentHash>,
    /// The first pane's extent as it latched, px: it follows the drag's travel from there, so a
    /// press off the seam's center keeps its grab offset, as a scroll thumb's drag does.
    first: f32,
    /// The size it latched at, which its end commits a change from.
    start: SplitSize,
    /// The size it reached, which the splitter shows until it ends.
    now: SplitSize,
}

impl<'a> Splitter<'a> {
    /// Side-by-side panes with a vertical divider bar, split as `size`.
    #[track_caller]
    pub fn row(size: SplitSize) -> Self {
        Self::along(Axis::X, size)
    }

    /// Stacked panes with a horizontal divider bar, split as `size`.
    #[track_caller]
    pub fn col(size: SplitSize) -> Self {
        Self::along(Axis::Y, size)
    }

    /// Panes laid along `axis`, with the divider bar across it, split as `size`. [`Axis::X`] is
    /// [`Self::row`].
    #[track_caller]
    pub fn along(axis: Axis, size: SplitSize) -> Self {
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
    /// past that clamp would show a size it does not keep. Default `0.0`.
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

    /// Name the split, for an owner whose ids can pass from one split to another: a drag that began
    /// under another name is dropped. Refused: a divider id from the name, a public change for the
    /// same result.
    pub(crate) const fn split_key(mut self, key: ContentHash) -> Self {
        self.of = Some(key);
        self
    }

    /// Per-instance override of [`Theme::splitter`](crate::Theme::splitter).
    pub fn style(mut self, s: impl Into<Option<&'a SplitterTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Record both panes and the divider between them; `body` runs once per [`SplitHalf`].
    pub fn show<U: Recording>(
        mut self,
        ui: &mut U,
        mut body: impl FnMut(&mut U, SplitHalf),
    ) -> Response<Edit<SplitSize>> {
        self.widget
            .configure()
            .default_size(SizeSpec::FILL)
            .default_clip(ClipMode::Rect);
        let response = self.widget.response(ui.recorder());
        let id = response.id;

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
        // disabled mid-drag shows the app's size at once.
        let mut divider = ui.recorder().response_for(divider_id);
        divider.merge_disabled(response.disabled);
        let axis = self.axis;
        let panes = Panes {
            first: id.with("first"),
            second: id.with("second"),
            axis,
        };

        let drag = ui
            .recorder()
            .state::<Option<SeamDrag>>(id)
            .copied()
            .flatten()
            .filter(|drag| !response.disabled && drag.of == self.of);
        let size = drag.map_or_else(|| self.size.sanitized(), |drag| drag.now);
        let moves = SeamMoves {
            divider: divider_id,
            panes,
            of: self.of,
            floors: SeamFloors {
                pane: self.min_pane,
                ratio: self.min_ratio,
            },
            size,
            first: None,
        };
        ui.recorder().behave(divider_id, id, moves);

        let bar_fill = if drag.is_some() {
            Some(active_color)
        } else if divider.hovered() {
            Some(hovered_color)
        } else {
            None
        };
        // Mid-drag the pointer leaves the thin bar, whose drag keeps the cursor.
        if bar_fill.is_some() {
            ui.recorder().request_cursor(CursorIcon::resize_along(axis));
        }
        let bar_chrome = bar_fill.map_or_default(Chrome::new);
        let rule_chrome = Chrome::new(rule_color);

        let [first_track, second_track] = size.tracks(self.min_pane);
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
            // A Tab stop taking the `CARET` keys as WAI-ARIA's window splitter does.
            Widget::leaf()
                .id(divider_id)
                .sense(Sense::DRAG)
                .focusable(true)
                .input_scope(KeyFilter::CARET)
                .size(SizeSpec::FILL)
                .margin(axis.compose_spacing(inset, 0.0))
                .grid_cell(GridCell::along(axis, 1))
                .record(ui, Some(&bar_chrome), |_| {});
        });

        response.making()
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

    /// The seam where the panes were arranged: past a content floor, that is not where the app's
    /// size puts it. `None` before their first layout, and while they have no extent to share.
    fn seam(self, window: &Window, floors: SeamFloors) -> Option<Seam> {
        let extent = |pane| Some(self.axis.main(window.layout_rect(pane)?.size));
        let floor = |pane| Some(self.axis.main(window.content_floor(pane)?));
        let first = extent(self.first)?;
        let span = first + extent(self.second)?;
        (!domain::is_invisible(span)).then_some(Seam {
            first,
            span,
            floors,
            content: [floor(self.first)?, floor(self.second)?],
        })
    }
}

const KEY_STEP: f32 = 10.0;

/// What the caller keeps both panes at, the larger of the two: a length, and a share of the span.
#[derive(Clone, Copy, Debug)]
struct SeamFloors {
    pane: f32,
    ratio: f32,
}

/// The split as the divider moves it: the first pane's extent in the `span` both panes share, and
/// what the panes do not go under.
#[derive(Clone, Copy, Debug)]
struct Seam {
    first: f32,
    span: f32,
    floors: SeamFloors,
    /// What each pane's content leaves it.
    content: [f32; 2],
}

impl Seam {
    /// `shape`'s shape with the first pane at `first`, held to the floors, which meet at the center
    /// where the span cannot hold both, and past them to the content of a pane the layout grows
    /// around it, which a fixed one is not: so the divider stands where the size says, as GTK's
    /// `GtkPaned` holds its position between the `min-position` and `max-position` of its last
    /// allocation (<https://docs.gtk.org/gtk4/property.Paned.min-position.html>).
    fn size_at(self, shape: SplitSize, first: f32) -> SplitSize {
        let Self {
            first: _,
            span,
            floors,
            content: [content_first, content_second],
        } = self;
        let (least, most) = match shape {
            SplitSize::Ratio(_) => (content_first, span - content_second),
            SplitSize::Fixed {
                half: SplitHalf::First,
                ..
            } => (0.0, span - content_second),
            SplitSize::Fixed {
                half: SplitHalf::Second,
                ..
            } => (content_first, span),
        };
        let floor = floors.pane.max(floors.ratio * span).min(span * 0.5);
        let first = first.clamp(floor, span - floor).min(most).max(least);
        shape.with_first(first, span)
    }
}

/// What the divider does with a drag, the keys and a double click.
#[derive(Debug)]
struct SeamMoves {
    divider: WidgetId,
    panes: Panes,
    of: Option<ContentHash>,
    floors: SeamFloors,
    /// The size now: as recorded, then as each move leaves it.
    size: SplitSize,
    /// The first pane's extent at `size`, once a move ahead of the next layout set it.
    first: Option<f32>,
}

impl SeamMoves {
    /// Take the first pane to `first`. Whether that is another size.
    fn move_to(&mut self, seam: Seam, first: f32) -> bool {
        self.take(seam, seam.size_at(self.size, first))
    }

    fn take(&mut self, seam: Seam, size: SplitSize) -> bool {
        let moved = size.differs(self.size);
        if moved {
            self.first = Some(size.first_of(seam.span));
            self.size = size;
        }
        moved
    }
}

impl Behavior for SeamMoves {
    type State = Option<SeamDrag>;
    type Event = Edit<SplitSize>;

    fn update(
        &mut self,
        held: &mut Self::State,
        input: WidgetInput<'_>,
        window: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Self::Event>,
    ) {
        let lets_go = input.ends() && window.is_disabled(self.divider);
        if lets_go || held.is_some_and(|drag| drag.of != self.of) {
            *held = None;
        }
        let seam = self.panes.seam(window, self.floors);
        if let WidgetInput::Drag(PointerButton::Left, drag) = input {
            // The travel is from the press, so it latches where the drag starts alone: later, the
            // seam has moved by a part of it.
            if drag.phase == DragPhase::Started
                && let Some(seam) = seam
            {
                *held = Some(SeamDrag {
                    of: self.of,
                    first: self.first.unwrap_or(seam.first),
                    start: self.size,
                    now: self.size,
                });
            }
            let Some(latched) = held else {
                return;
            };
            // Panes with no extent hold the size through the frame.
            let travel = self.panes.axis.main_v(drag.travel);
            if let Some(seam) = seam
                && self.move_to(seam, latched.first + travel)
            {
                latched.now = self.size;
                edits.push(Edit::Changed(self.size));
            }
            if drag.ended() {
                if self.size.differs(latched.start) {
                    edits.push(Edit::Committed(self.size));
                }
                *held = None;
            }
            return;
        }
        let Some(seam) = seam else {
            return;
        };
        let moved = match input {
            WidgetInput::Click(PointerButton::Left, click) if click.count == 2 => {
                let center = match self.size {
                    SplitSize::Ratio(_) => SplitSize::HALF,
                    SplitSize::Fixed { half, .. } => SplitSize::Fixed {
                        half,
                        px: seam.span * 0.5,
                    },
                };
                self.take(seam, center)
            }
            // A drag owns the size: its next step would take the key's back.
            WidgetInput::Key(&press) if held.is_none() => {
                let keys = match self.panes.axis {
                    Axis::X => AxisKeys::SPLITTER_X,
                    Axis::Y => AxisKeys::SPLITTER_Y,
                };
                let travel = Travel::of(press, keys);
                let first = match travel.end {
                    Some(AxisEnd::Start) => 0.0,
                    Some(AxisEnd::End) => seam.span,
                    None if travel.is_still() => return,
                    None => self.first.unwrap_or(seam.first) + travel.steps as f32 * KEY_STEP,
                };
                self.move_to(seam, first)
            }
            _ => return,
        };
        if moved {
            Edit::step(self.size, edits);
        }
    }
}

#[cfg(test)]
mod tests;
