//! The pill-and-knob boolean toggle, with the checkbox's contract.

pub(crate) mod switch_theme;

use glam::Vec2;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::edit::Edit;
use crate::widgets::switch::switch_theme::SwitchTheme;
use crate::widgets::toggle_row;
use crate::widgets::toggle_row::{ToggleBox, ToggleFace, ToggleRow};
use crate::widgets::valid;
use palantir_core::widget::{Leaf, Lerp, Recorder, Widget};
use palantir_core::{AnimationRequest, Chrome, Configure, Recording, Response, Spacing, TextInput};

/// Boolean toggle of a bool the app keeps, drawn as a pill track with a sliding knob, which a click
/// or Space flips. Visuals come from `theme.switch` ([`crate::SwitchTheme`]). Layout and
/// parts mirror [`crate::Checkbox`] (`HStack [track, label]`, one `Sense::CLICK` target), and the
/// knob is `id.with("knob")`; the track is a `Canvas`, and one [`Recorder::animate`] row from off
/// to on places the knob and blends its ink.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Switch<'a> {
    row: ToggleRow<'a>,
    on: bool,
    style: Option<&'a SwitchTheme>,
}

impl<'a> Switch<'a> {
    /// A switch, on while `on`.
    #[track_caller]
    pub fn new(on: bool) -> Self {
        Self {
            row: ToggleRow::new(),
            on,
            style: None,
        }
    }

    /// The text drawn right of the track; empty (the default) records no text child.
    pub fn label(mut self, label: impl Into<TextInput<'a>>) -> Self {
        self.row.label = label.into();
        self
    }

    /// Per-instance override of [`WidgetsTheme::switch`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a SwitchTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Record the row. A flip changes and commits at once.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<bool>> {
        // An `Rc` bump, so the slot outlives the `&mut Recorder`.
        let theme = ui.theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.switch);
        let track = SwitchTrack::from_theme(slot);
        let face = ToggleFace {
            theme: &slot.toggle,
            // The width does not depend on the border, so it resolves before the body.
            boxed: Widget::new().size((track.width(), track.height)),
            pill: Some(track.height * 0.5),
        };
        let on = self.on;
        self.row.show_flip(ui, face, on, |ui, toggle| {
            track.record_knob(ui, slot, on, toggle);
        })
    }
}

impl Configure for Switch<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.row.widget.configure()
    }
}

#[derive(Clone, Copy, Debug)]
struct SwitchTrack {
    height: f32,
    /// The gap between the knob and the pill's edge.
    inset: f32,
    /// Width over height.
    aspect: f32,
}

/// Knob placement inside the track, relative to its content box.
#[derive(Debug)]
struct KnobGeometry {
    knob: f32,
    off_x: f32,
    on_x: f32,
    knob_y: f32,
}

impl SwitchTrack {
    /// Records the knob inside the box of `toggle`, at its place for `on`.
    fn record_knob(self, ui: &mut Recorder, theme: &SwitchTheme, on: bool, toggle: ToggleBox<'_>) {
        let ToggleBox {
            id,
            chrome,
            disabled,
        } = toggle;
        // The track's content box starts where the layout's fold of its border puts it.
        let [border, ..] = chrome.content_inset(Spacing::ZERO).to_array();
        let geometry = self.knob(border);
        let knob_id = id.with("knob");
        // One row from off to on, as Flutter's `Switch` runs one position. The ends are read each
        // frame, so a theme that moves the track or changes an ink carries the knob with it.
        let position = ui
            .animate(
                AnimationRequest::new(knob_id, "on", f32::from(on)),
                theme.toggle.defaults.transition,
            )
            .value;
        let knob_x = Lerp::lerp(&geometry.off_x, &geometry.on_x, position);
        // A spring slides the knob past an end, but a color past an end leaves the two inks.
        let off = if disabled {
            &theme.knob_unchecked_disabled
        } else {
            &theme.knob_unchecked
        };
        let knob_color = Lerp::lerp(off, &theme.toggle.indicator, position.clamp(0.0, 1.0));
        let knob_chrome = Chrome::rounded(knob_color, geometry.knob * 0.5);
        ui.with_child_data(Vec2::new(knob_x, geometry.knob_y), |ui| {
            let knob = Widget::new().id(knob_id).size(geometry.knob);
            knob.record(ui, Some(&knob_chrome), Leaf, |_| {});
        });
    }

    const fn from_theme(theme: &SwitchTheme) -> Self {
        Self {
            height: toggle_row::box_side(&theme.toggle),
            inset: domain::length_at_least(theme.knob_inset, 0.0),
            aspect: theme.track_aspect,
        }
    }

    /// Needs no border, unlike [`Self::knob`], so it sizes the track before the body runs.
    const fn width(self) -> f32 {
        self.height * self.aspect
    }

    /// The knob is `height - 2 * inset`, floored at 2 px. The track's `border` insets the Canvas
    /// content box on every side (`Tree::open_node`), so it is subtracted back out to keep the knob
    /// `inset` from the pill's edge.
    fn knob(self, border: f32) -> KnobGeometry {
        let knob = (self.height - 2.0 * self.inset).max(2.0);
        KnobGeometry {
            knob,
            off_x: self.inset - border,
            on_x: self.width() - knob - self.inset - border,
            knob_y: self.inset - border,
        }
    }
}

#[cfg(test)]
mod tests;
