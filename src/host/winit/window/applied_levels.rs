//! [`AppliedLevels`]: the window settings the platform holds.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::theme::color_scheme::ColorScheme;
use crate::window::cursor_icon::CursorIcon;
use crate::window::ime_area::ImeArea;

/// The cursor, the IME area and the decorations' scheme the native window holds, so each reaches
/// the platform only on a change.
#[derive(Debug)]
pub(super) struct AppliedLevels {
    cursor: CursorIcon,
    /// The scheme the title bar and frame were last given; the window opens in it.
    color_scheme: ColorScheme,
    /// `None` while IME is off.
    ime: Option<AppliedIme>,
}

/// The IME area the platform holds: an [`ImeArea`] in physical px, so a scale change moves the
/// candidate list.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AppliedIme {
    owner: WidgetId,
    physical: Rect,
}

/// What the platform's input method must do to show an IME area, in physical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ImeChange {
    /// Turn it on, beside this area.
    Enable(Rect),
    /// Move it to this area, its composition with it.
    Move(Rect),
    /// End its composition, another widget's, and turn it on again beside this area, as Wayland
    /// asks each time the focused text input changes, "including within the current surface"
    /// (<https://wayland.app/protocols/text-input-unstable-v3>).
    Restart(Rect),
    /// Turn it off.
    Disable,
}

impl AppliedLevels {
    pub(super) fn new(color_scheme: ColorScheme) -> Self {
        Self {
            cursor: CursorIcon::default(),
            color_scheme,
            ime: None,
        }
    }

    /// Adopt `color_scheme`; whether the platform must be told.
    pub(super) fn set_color_scheme(&mut self, color_scheme: ColorScheme) -> bool {
        let changed = self.color_scheme != color_scheme;
        self.color_scheme = color_scheme;
        changed
    }

    /// Adopt `cursor`; whether the platform must be told.
    pub(super) fn set_cursor(&mut self, cursor: CursorIcon) -> bool {
        let changed = self.cursor != cursor;
        self.cursor = cursor;
        changed
    }

    /// The IME area held, in physical px; `None` while IME is off.
    pub(super) fn ime_area(&self) -> Option<Rect> {
        self.ime.map(|ime| ime.physical)
    }

    /// Adopt the IME `area` of a layout at `scale`; what the platform must do, if anything.
    pub(super) fn set_ime_area(&mut self, area: Option<ImeArea>, scale: f32) -> Option<ImeChange> {
        let ime = area.map(|ImeArea { owner, rect }| AppliedIme {
            owner,
            physical: Rect {
                min: rect.min * scale,
                size: rect.size.scaled_by(scale),
            },
        });
        if self.ime == ime {
            return None;
        }
        let change = match (ime, self.ime) {
            (Some(ime), None) => ImeChange::Enable(ime.physical),
            (Some(ime), Some(held)) if ime.owner == held.owner => ImeChange::Move(ime.physical),
            (Some(ime), Some(_)) => ImeChange::Restart(ime.physical),
            (None, _) => ImeChange::Disable,
        };
        self.ime = ime;
        Some(change)
    }
}
