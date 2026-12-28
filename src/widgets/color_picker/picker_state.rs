//! What the picker keeps between frames, and what each of its parts does to the color it shows.

use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::ui::edit::Edit;
use crate::widgets::color_picker::history::History;

#[derive(Debug, Default)]
pub(super) struct PickerState {
    /// What the panel shows. A live gesture may be ahead of the app, which may take a color only on
    /// its commit.
    pub(super) shown: Shade,
    /// What the last gesture left: what a commit is a change from, and what a channel brought back to
    /// its number restores.
    pub(super) settled: Shade,
    /// A gesture moved the color and has not committed it.
    live: bool,
    /// Whether `shown` was read from the app's color yet.
    seeded: bool,
    /// What moves the part the last input reached.
    by: Hand,
    pub(super) history: History,
}

/// A color and the axes that made it, which it does not give back: black has no hue, and a color
/// outside the model has other ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Shade {
    pub(super) color: RgbaF32,
    pub(super) coords: ColorCoords,
}

impl Shade {
    /// `color` read in the model of `near`, with its hue where the color has none.
    fn read(color: RgbaF32, near: ColorCoords) -> Self {
        Self {
            color,
            coords: ColorCoords::from_color(color, near.model(), near.hue()),
        }
    }

    fn show_in(&mut self, model: ColorModel) {
        if self.coords.model() != model {
            self.coords = ColorCoords::from_color(self.color, model, self.coords.hue());
        }
    }
}

/// How a part is moved, which decides whether the history keeps what it commits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Hand {
    /// A pointer gesture, a typed value or a swatch.
    #[default]
    Picks,
    /// A key's step, which would fill the row with near-identical shades.
    Nudges,
}

/// What a part of the panel gives.
#[derive(Clone, Copy, Debug)]
pub(super) enum PickerInput {
    /// How the part the next input comes from is moved.
    Hand(Hand),
    /// The saturation and value field.
    Field(Edit<ColorCoords>),
    Hue(Edit<ColorCoords>),
    Alpha(Edit<RgbaF32>),
    Channel(Channel, Edit<i64>),
    /// The color typed in the hex field, which spells no opacity.
    Hex(RgbaF32),
    /// A clicked swatch, picked with its opacity where the panel edits one.
    Swatch {
        color: RgbaF32,
        alpha_on: bool,
    },
    Model(Edit<ColorModel>),
}

/// One channel value of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Channel {
    Red,
    Green,
    Blue,
    Opacity,
    Hue,
    Saturation,
    Value,
}

impl Channel {
    /// The top of the numbers it shows, which start at 0.
    pub(super) const fn top(self) -> f32 {
        match self {
            Self::Red | Self::Green | Self::Blue => 255.0,
            Self::Hue => 360.0,
            Self::Opacity | Self::Saturation | Self::Value => 100.0,
        }
    }

    /// The number it shows for `shade`.
    pub(super) fn number(self, shade: &Shade) -> i64 {
        let bytes = shade.color.to_srgba8();
        let share = match self {
            Self::Red => return i64::from(bytes.r),
            Self::Green => return i64::from(bytes.g),
            Self::Blue => return i64::from(bytes.b),
            Self::Opacity => shade.color.a,
            Self::Hue => shade.coords.hue(),
            Self::Saturation => shade.coords.saturation(),
            Self::Value => shade.coords.value(),
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a rounded share of a top, at most 360"
        )]
        {
            (share * self.top()).round() as i64
        }
    }
}

impl PickerState {
    /// Take the app's color `given` for a record, in the model `pinned` where the app names one. The
    /// picker's own color coming back moves no axes, which lets black keep its hue. An app that has not
    /// taken the color of a live gesture gives the settled one again, and the panel stays ahead of it
    /// until the gesture ends, which a `disabled` panel's has.
    pub(super) fn begin(&mut self, given: RgbaF32, pinned: Option<ColorModel>, disabled: bool) {
        let own = given == self.shown.color || given == self.settled.color;
        self.live &= !disabled && own;
        self.shown = self.reading(given);
        if !self.live {
            self.settled = self.shown;
        }
        self.seeded = true;
        if let Some(model) = pinned {
            self.show_in(model);
        }
    }

    /// What the panel shows for the app's color `given`.
    pub(super) fn reading(&self, given: RgbaF32) -> Shade {
        if self.seeded && given == self.shown.color {
            self.shown
        } else if self.seeded && given == self.settled.color {
            if self.live { self.shown } else { self.settled }
        } else {
            Shade::read(given, self.shown.coords)
        }
    }

    /// Take what a part gave, and tell in `edits` what became of the color.
    pub(super) fn update(&mut self, input: PickerInput, edits: &mut Vec<Edit<RgbaF32>>) {
        match input {
            PickerInput::Hand(hand) => self.by = hand,
            PickerInput::Field(Edit::Changed(at)) => {
                let coords = self.shown.coords;
                let next = coords
                    .with_saturation(at.saturation())
                    .with_value(at.value());
                self.move_axes(next, edits);
            }
            PickerInput::Hue(Edit::Changed(at)) => {
                self.move_axes(self.shown.coords.with_hue(at.hue()), edits);
            }
            PickerInput::Alpha(Edit::Changed(at)) => self.fade(at.a, edits),
            PickerInput::Channel(channel, Edit::Changed(number)) => {
                self.set_channel(channel, number, edits);
            }
            PickerInput::Field(Edit::Committed(_))
            | PickerInput::Hue(Edit::Committed(_))
            | PickerInput::Alpha(Edit::Committed(_))
            | PickerInput::Channel(_, Edit::Committed(_)) => self.commit(self.by, edits),
            PickerInput::Hex(typed) => {
                let shown = self.shown.color;
                let (new, old) = (typed.to_srgba8(), shown.to_srgba8());
                // A text that spells the color shown is no edit, as `#0000ff` under `#0000FF`.
                if (new.r, new.g, new.b) != (old.r, old.g, old.b) {
                    self.name(typed.with_alpha(shown.a), edits);
                    self.commit(Hand::Picks, edits);
                }
            }
            PickerInput::Swatch { color, alpha_on } => {
                let color = if alpha_on {
                    color
                } else {
                    color.with_alpha(self.shown.color.a)
                };
                self.name(color, edits);
                self.commit(Hand::Picks, edits);
            }
            PickerInput::Model(Edit::Committed(model)) => self.show_in(model),
            PickerInput::Model(Edit::Changed(_)) => {}
        }
    }

    fn show_in(&mut self, model: ColorModel) {
        self.shown.show_in(model);
        self.settled.show_in(model);
    }

    /// Show `next`, one step of a gesture. The settled axes give the settled color, which may lie
    /// outside the model, and axes that make the color they made leave it alone, as a hue does over
    /// black or gray, which the conversion gives back an ulp off.
    fn move_axes(&mut self, next: ColorCoords, edits: &mut Vec<Edit<RgbaF32>>) {
        let alpha = self.shown.color.a;
        let color = if next == self.settled.coords {
            self.settled.color.with_alpha(alpha)
        } else if next.to_color() == self.shown.coords.to_color() {
            self.shown.color
        } else {
            next.to_color().with_alpha(alpha)
        };
        self.show(
            Shade {
                color,
                coords: next,
            },
            edits,
        );
    }

    /// Show `color`, which a part named outright.
    fn name(&mut self, color: RgbaF32, edits: &mut Vec<Edit<RgbaF32>>) {
        if color == self.shown.color {
            return;
        }
        let next = if color == self.settled.color.with_alpha(color.a) {
            Shade {
                color,
                coords: self.settled.coords,
            }
        } else {
            Shade::read(color, self.shown.coords)
        };
        self.show(next, edits);
    }

    fn fade(&mut self, alpha: f32, edits: &mut Vec<Edit<RgbaF32>>) {
        let color = self.shown.color.with_alpha(alpha);
        self.show(
            Shade {
                color,
                ..self.shown
            },
            edits,
        );
    }

    /// Put `number` in `channel` and leave the others exactly as they are. A number that reads as the
    /// settled one is the settled value, with the digits the chip hides.
    fn set_channel(&mut self, channel: Channel, number: i64, edits: &mut Vec<Edit<RgbaF32>>) {
        let settled = channel.number(&self.settled) == number;
        let from = self.settled;
        let share = |held: f32| {
            if settled {
                held
            } else {
                number as f32 / channel.top()
            }
        };
        let light = |held: f32| {
            if settled {
                held
            } else {
                let byte = u8::try_from(number.clamp(0, 255)).expect("clamped to a byte");
                RgbaF32::from_srgba8(SrgbaU8::rgb(byte, byte, byte)).r
            }
        };
        let Shade { color, coords } = self.shown;
        let RgbaF32 { r, g, b, a } = color;
        match channel {
            Channel::Red => self.name(RgbaF32::new(light(from.color.r), g, b, a), edits),
            Channel::Green => self.name(RgbaF32::new(r, light(from.color.g), b, a), edits),
            Channel::Blue => self.name(RgbaF32::new(r, g, light(from.color.b), a), edits),
            Channel::Opacity => self.fade(share(from.color.a), edits),
            Channel::Hue => self.move_axes(coords.with_hue(share(from.coords.hue())), edits),
            Channel::Saturation => {
                let saturation = share(from.coords.saturation());
                self.move_axes(coords.with_saturation(saturation), edits);
            }
            Channel::Value => {
                self.move_axes(coords.with_value(share(from.coords.value())), edits);
            }
        }
    }

    fn show(&mut self, next: Shade, edits: &mut Vec<Edit<RgbaF32>>) {
        let moved = next.color != self.shown.color;
        self.shown = next;
        self.live = true;
        if moved {
            edits.push(Edit::Changed(next.color));
        }
    }

    /// End the gesture `by` moved: a commit where the color left the settled one. Axes that moved
    /// under one color settle too, so black keeps the hue it was given.
    fn commit(&mut self, by: Hand, edits: &mut Vec<Edit<RgbaF32>>) {
        if self.shown.color != self.settled.color {
            edits.push(Edit::Committed(self.shown.color));
            if by == Hand::Picks {
                self.history.push(self.shown.color);
            }
        }
        self.settled = self.shown;
        self.live = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A live drag takes blue to another hue and back, the opacity with it: the axes the settled
    /// blue has give that very blue at the new opacity, though the axes' own color is not it. An app
    /// that keeps the settled color until the commit is shown the drag's, until the panel is disabled.
    #[test]
    fn axes_brought_back_give_the_settled_color() {
        let blue = RgbaF32::hex(0x0000ff);
        let mut state = PickerState::default();
        let mut edits = Vec::new();
        state.begin(blue, None, false);
        let settled = state.shown;
        assert_ne!(settled.coords.to_color(), blue, "outside the model");

        let turned = settled.coords.with_hue(0.25);
        state.move_axes(turned, &mut edits);
        let dragged = turned.to_color();
        assert_eq!(edits, [Edit::Changed(dragged)]);
        state.begin(blue, None, false);
        assert_eq!(state.shown.color, dragged);

        edits.clear();
        state.fade(0.5, &mut edits);
        state.move_axes(settled.coords, &mut edits);
        let faded = blue.with_alpha(0.5);
        assert_eq!(
            edits,
            [Edit::Changed(dragged.with_alpha(0.5)), Edit::Changed(faded)]
        );
        state.begin(blue, None, false);
        assert_eq!(state.shown.color, faded);

        state.begin(blue, None, true);
        assert_eq!(state.shown, settled);
    }

    /// A commit the app does not take shows the app's color again, one it takes stays, and a color
    /// of the app's own is what the next commit is a change from.
    #[test]
    fn the_panel_shows_what_the_app_made_of_a_commit() {
        let [start, picked, own] = [0x4cd3ff, 0xff8800, 0x101010].map(RgbaF32::hex);
        for (given, commits) in [(start, true), (picked, false), (own, true)] {
            let mut state = PickerState::default();
            let mut edits = Vec::new();
            state.begin(start, None, false);
            state.name(picked, &mut edits);
            state.commit(Hand::Picks, &mut edits);
            assert_eq!(edits, [Edit::Changed(picked), Edit::Committed(picked)]);

            state.begin(given, None, false);
            assert_eq!(state.shown.color, given);
            assert_eq!(state.settled, state.shown);
            edits.clear();
            state.name(picked, &mut edits);
            state.commit(Hand::Picks, &mut edits);
            assert_eq!(!edits.is_empty(), commits, "{given:?}");
        }
    }
}
