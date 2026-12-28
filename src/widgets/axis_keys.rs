//! Keyboard travel along one axis, shared by every widget whose value the arrow keys move.

use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};

/// The keys that move a value along one axis: step pairs (Shift makes a step ten), an optional
/// page pair and an optional pair that jumps to either end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AxisKeys {
    pub(crate) steps: &'static [KeyPair],
    pub(crate) page: Option<KeyPair>,
    pub(crate) ends: Option<KeyPair>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyPair {
    pub(crate) back: Key,
    pub(crate) forward: Key,
}

/// What a key asks of an axis, counted rather than scaled: each widget moves by
/// its own unit, and an integer target adds whole steps without a round trip through `f64`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Travel {
    /// Signed steps, a Shift step counting ten.
    pub(crate) steps: i32,
    /// Signed pages.
    pub(crate) pages: i32,
    /// An end key landed; it replaces any step or page.
    pub(crate) end: Option<AxisEnd>,
}

/// Which end an end key jumps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisEnd {
    Start,
    End,
}

/// Shift steps this many plain steps, and a spin button's page is this many.
pub(crate) const COARSE: i32 = 10;

/// A step along a unit axis (a color coordinate): half a percent.
pub(crate) const UNIT_STEP: f32 = 0.005;
/// A page along a unit axis: a tenth.
pub(crate) const UNIT_PAGE: f32 = 0.1;

impl AxisKeys {
    /// A slider's keys, as the WAI-ARIA APG's slider takes them: Right and Up step toward the
    /// end, Left and Down toward the start, Page Up and Down move a page, Home and End jump to
    /// the ends (<https://www.w3.org/WAI/ARIA/apg/patterns/slider/>).
    pub(crate) const SLIDER: Self = Self {
        steps: &[
            KeyPair {
                back: Key::ArrowLeft,
                forward: Key::ArrowRight,
            },
            KeyPair {
                back: Key::ArrowDown,
                forward: Key::ArrowUp,
            },
        ],
        page: Some(KeyPair {
            back: Key::PageDown,
            forward: Key::PageUp,
        }),
        ends: Some(KeyPair {
            back: Key::Home,
            forward: Key::End,
        }),
    };

    /// A spin button's keys, as the WAI-ARIA APG's spin button takes them: Up and Down step,
    /// Page Up and Down move a page, Home and End jump to a bound end; Left and Right stay with
    /// the text (<https://www.w3.org/WAI/ARIA/apg/patterns/spinbutton/>).
    pub(crate) const SPIN_BUTTON: Self = Self {
        steps: &[KeyPair {
            back: Key::ArrowDown,
            forward: Key::ArrowUp,
        }],
        page: Some(KeyPair {
            back: Key::PageDown,
            forward: Key::PageUp,
        }),
        ends: Some(KeyPair {
            back: Key::Home,
            forward: Key::End,
        }),
    };

    /// A vertical scroll's keys, as a browser scrolls a page: Up and Down a line, Page Up and Down
    /// a page, Home and End to either end.
    pub(crate) const SCROLL_Y: Self = Self {
        steps: &[KeyPair {
            back: Key::ArrowUp,
            forward: Key::ArrowDown,
        }],
        page: Some(KeyPair {
            back: Key::PageUp,
            forward: Key::PageDown,
        }),
        ends: Some(KeyPair {
            back: Key::Home,
            forward: Key::End,
        }),
    };

    /// A horizontal scroll's keys beside a vertical one: Left and Right a line.
    pub(crate) const SCROLL_X: Self = Self {
        steps: &[KeyPair {
            back: Key::ArrowLeft,
            forward: Key::ArrowRight,
        }],
        page: None,
        ends: None,
    };

    /// A horizontal scroll's keys alone: Left and Right a line, Home and End to either end.
    pub(crate) const SCROLL_X_ALONE: Self = Self {
        steps: Self::SCROLL_X.steps,
        page: None,
        ends: Some(KeyPair {
            back: Key::Home,
            forward: Key::End,
        }),
    };

    /// The keys of a divider between two panes side by side, as the WAI-ARIA APG's window splitter
    /// takes them: Left and Right move it, Home and End go to either end
    /// (<https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/>).
    pub(crate) const SPLITTER_X: Self = Self {
        steps: &[KeyPair {
            back: Key::ArrowLeft,
            forward: Key::ArrowRight,
        }],
        page: None,
        ends: Some(KeyPair {
            back: Key::Home,
            forward: Key::End,
        }),
    };

    /// [`Self::SPLITTER_X`] for stacked panes: Up and Down move the divider.
    pub(crate) const SPLITTER_Y: Self = Self {
        steps: &[KeyPair {
            back: Key::ArrowUp,
            forward: Key::ArrowDown,
        }],
        page: None,
        ends: Some(KeyPair {
            back: Key::Home,
            forward: Key::End,
        }),
    };

    /// What a widget walking an axis takes from an enclosing scope: the arrows, Home and End
    /// (`CARET`), and Page Up and Down (`PAGE`).
    pub(crate) const SCOPE: KeyFilter = KeyFilter::CARET.union(KeyFilter::PAGE);
}

impl Travel {
    /// What `press` asks of the axis `keys` move: nothing for a key that is none of them.
    pub(crate) fn of(press: KeyPress, keys: AxisKeys) -> Self {
        let plain = Shortcut::key(press.key).matches(press);
        let coarse = Shortcut::new(ShortcutMods::SHIFT, press.key).matches(press);
        let mut travel = Self::default();
        if !plain && !coarse {
            return travel;
        }
        for (key, sign) in keys.steps.iter().flat_map(|pair| pair.signed()) {
            if press.key == key {
                travel.steps = sign * if coarse { COARSE } else { 1 };
            }
        }
        if !plain {
            return travel;
        }
        for (key, sign) in keys.page.iter().flat_map(|pair| pair.signed()) {
            if press.key == key {
                travel.pages = sign;
            }
        }
        travel.end = keys.ends.and_then(|ends| match press.key {
            key if key == ends.back => Some(AxisEnd::Start),
            key if key == ends.forward => Some(AxisEnd::End),
            _ => None,
        });
        travel
    }

    pub(crate) const fn is_still(self) -> bool {
        self.steps == 0 && self.pages == 0 && self.end.is_none()
    }

    /// Where this travel sends a unit axis now at `at`, `step` and `page` long and ending at 0
    /// and 1. Unclamped: a step past an end is the caller's to clamp or wrap.
    pub(crate) fn on_unit_axis(self, at: f32, step: f32, page: f32) -> f32 {
        match self.end {
            Some(AxisEnd::Start) => 0.0,
            Some(AxisEnd::End) => 1.0,
            None => at + self.steps as f32 * step + self.pages as f32 * page,
        }
    }
}

impl KeyPair {
    const fn signed(self) -> [(Key, i32); 2] {
        [(self.back, -1), (self.forward, 1)]
    }
}
