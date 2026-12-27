//! [`Inspector`]: a stage's knobs, each named as the field it sets.

use std::fmt::{self, Display, Formatter};
use std::ops::RangeInclusive;

use palantir::{
    Axis, ColorButton, ColorPicker, ComboBox, Configure, InternedStr, Justify, Numeric, Panel,
    RadioGroup, RadioLook, RgbaF32, SizeSpec, Sizing, Slider, SrgbaU8, Text, VAlign, fmt,
};

use crate::action::{Action, Ui};
use crate::look::kit::Kit;
use crate::look::quiet::Quiet;
use crate::look::tokens::M;
use crate::stage::{self, Demo, Marked, StageState};

/// The most characters a segmented row has room for at the inspector's width, each segment as wide as
/// the longest label; past it the choice is a list.
const SEGMENTED_CHARS_MAX: usize = 27;
const SEGMENT_H: f32 = 22.0;
/// The width of a flag's two segments.
const FLAG_W: f32 = 96.0;

/// What a demo's knobs are asked for: their values for the code, or to be drawn. One list of knobs
/// answers both, so the two cannot differ.
#[derive(Debug)]
pub(crate) struct Inspector<'a, D> {
    pub(super) demo: &'a D,
    pub(super) pass: Pass<'a>,
    /// Moves each knob in place of a person, to find a setting the stage cannot take.
    #[cfg(test)]
    pub(super) shake: Option<&'a mut test_internals::Shake<D>>,
}

#[derive(Debug)]
pub(super) enum Pass<'a> {
    /// Ahead of the record: each knob's value goes into the list.
    Read(&'a mut Vec<Shown>),
    Draw(Pen<'a>),
}

/// What draws the knobs.
#[derive(Debug)]
pub(super) struct Pen<'a> {
    pub(super) ui: &'a mut Ui,
    pub(super) k: &'a Kit,
    pub(super) quiet: &'a Quiet,
    pub(super) marked: Marked,
    /// A knob is drawn already, so the next group stands off it.
    pub(super) drew: bool,
}

impl<'a, D: Demo> Inspector<'a, D> {
    /// A title over the knobs that follow.
    pub(crate) fn group(&mut self, title: &'static str) {
        let Pass::Draw(pen) = &mut self.pass else {
            return;
        };
        let top = if pen.drew { M.space.md } else { 0.0 };
        Text::new(title)
            .id_salt(("group", title))
            .style(&pen.k.t.strong())
            .margin((0.0, top, 0.0, 0.0))
            .show(pen.ui);
    }

    pub(crate) fn number(&mut self, field: Field<D, f32>, knob: Number) {
        #[cfg(test)]
        if let Some(shake) = &mut self.shake {
            let value = shake.number(&knob.range);
            shake.set(field, value);
        }
        let value = (field.get)(self.demo);
        let decimals = knob.decimals();
        if let Some(pen) = self.pen(field.name, ShownValue::Number { value, decimals }) {
            let text = fmt!(pen.ui, "{:.*}{}", decimals, value, knob.unit);
            pen.slider(field, text, value, knob.range, knob.step);
        }
    }

    pub(crate) fn count(&mut self, field: Field<D, i32>, range: RangeInclusive<i32>) {
        #[cfg(test)]
        if let Some(shake) = &mut self.shake {
            let value = shake.count(&range);
            shake.set(field, value);
        }
        let value = (field.get)(self.demo);
        if let Some(pen) = self.pen(field.name, ShownValue::Count(value)) {
            let text = fmt!(pen.ui, "{value}");
            let range = f64::from(*range.start())..=f64::from(*range.end());
            pen.slider(field, text, value, range, 1.0);
        }
    }

    /// One of `options`, side by side where their labels fit and in a list where they do not.
    ///
    /// # Panics
    ///
    /// When the field holds none of `options`.
    pub(crate) fn choice<T: Copy + PartialEq + 'static>(
        &mut self,
        field: Field<D, T>,
        options: &[Choice<T>],
    ) {
        #[cfg(test)]
        if let Some(shake) = &mut self.shake {
            let value = options[shake.below(options.len())].value;
            shake.set(field, value);
        }
        let value = (field.get)(self.demo);
        let code = option_of(options, value).code;
        let Some(pen) = self.pen(field.name, ShownValue::Code(code)) else {
            return;
        };
        let label_chars = options.iter().map(|option| option.label.chars().count());
        let chars = options.len() * label_chars.max().unwrap_or(0);
        let ink = pen.ink(field.name);
        let k = pen.k;
        let quiet = pen.quiet;
        Panel::vstack()
            .id_salt(field.name)
            .size(SizeSpec::FILL_W)
            .gap(M.space.xs)
            .show(pen.ui, |ui| {
                Text::new(field.name)
                    .style(&k.t.body().with_color(ink))
                    .show(ui);
                let picked = if chars <= SEGMENTED_CHARS_MAX {
                    RadioGroup::new(&value)
                        .look(RadioLook::Segment(Some(&quiet.segmented)))
                        .axis(Axis::X)
                        .size(SizeSpec::FILL_W)
                        .show(ui, |ui, radio| {
                            for option in options {
                                radio
                                    .option(option.value)
                                    .label(option.label)
                                    .size((Sizing::FILL, Sizing::fixed(SEGMENT_H)))
                                    .show(ui);
                            }
                        })
                } else {
                    let values = options.iter().map(|option| option.value);
                    ComboBox::labeled(&value, values, |value| option_of(options, *value).label)
                        .size(SizeSpec::FILL_W)
                        .show(ui)
                };
                picked.on_change(ui, move |value| field.change(value));
            });
    }

    pub(crate) fn flag(&mut self, field: Field<D, bool>) {
        #[cfg(test)]
        if let Some(shake) = &mut self.shake {
            let value = shake.below(2) == 1;
            shake.set(field, value);
        }
        let value = (field.get)(self.demo);
        let Some(pen) = self.pen(field.name, ShownValue::Flag(value)) else {
            return;
        };
        let quiet = pen.quiet;
        pen.row(field.name, |ui| {
            RadioGroup::new(&value)
                .look(RadioLook::Segment(Some(&quiet.segmented)))
                .axis(Axis::X)
                .size((Sizing::fixed(FLAG_W), Sizing::HUG))
                .show(ui, |ui, radio| {
                    for (on, label) in [(false, "Off"), (true, "On")] {
                        radio
                            .option(on)
                            .label(label)
                            .size((Sizing::FILL, Sizing::fixed(SEGMENT_H)))
                            .show(ui);
                    }
                })
                .on_change(ui, move |on| field.change(on));
        });
    }

    pub(crate) fn color(&mut self, field: Field<D, RgbaF32>) {
        #[cfg(test)]
        if let Some(shake) = &mut self.shake {
            let value = shake.color();
            shake.set(field, value);
        }
        let value = (field.get)(self.demo);
        if let Some(pen) = self.pen(field.name, ShownValue::Color(value)) {
            pen.row(field.name, |ui| {
                ColorButton::new(ColorPicker::new(value))
                    .show(ui)
                    .on_change(ui, move |color| field.change(color));
            });
        }
    }

    /// Note `value` where the knobs are read, or give the pen that draws them.
    fn pen(&mut self, field: &'static str, value: ShownValue) -> Option<&mut Pen<'a>> {
        match &mut self.pass {
            Pass::Read(values) => {
                let new = values.iter().all(|shown| shown.field != field);
                debug_assert!(new, "two knobs set {field}");
                values.push(Shown { field, value });
                None
            }
            Pass::Draw(pen) => {
                pen.drew = true;
                Some(pen)
            }
        }
    }
}

impl Pen<'_> {
    /// A name at the left, what `control` records at the right.
    fn row(&mut self, field: &'static str, control: impl FnOnce(&mut Ui)) {
        let name = self.k.t.body().with_color(self.ink(field));
        Panel::hstack()
            .id_salt(field)
            .size(SizeSpec::FILL_W)
            .justify(Justify::SpaceBetween)
            .child_align(VAlign::Center)
            .show(self.ui, |ui| {
                Text::new(field).style(&name).show(ui);
                control(ui);
            });
    }

    fn slider<D: Demo, T: Numeric + 'static>(
        &mut self,
        field: Field<D, T>,
        text: InternedStr,
        value: T,
        range: RangeInclusive<f64>,
        step: f64,
    ) {
        let k = self.k;
        let quiet = self.quiet;
        let ink = self.ink(field.name);
        Panel::vstack()
            .id_salt(field.name)
            .size(SizeSpec::FILL_W)
            .show(self.ui, |ui| {
                Panel::hstack()
                    .size(SizeSpec::FILL_W)
                    .justify(Justify::SpaceBetween)
                    .child_align(VAlign::Center)
                    .show(ui, |ui| {
                        Text::new(field.name).style(&k.t.body()).show(ui);
                        Text::new(text).style(&k.t.mono(ink)).show(ui);
                    });
                Slider::new(value, range)
                    .step(step)
                    .style(&quiet.slider)
                    .size(SizeSpec::FILL_W)
                    .show(ui)
                    .on_change(ui, move |value| field.change(value));
            });
    }

    /// The ink of what a person changed last, or of the rest.
    fn ink(&self, field: &'static str) -> RgbaF32 {
        if self.marked.knob() == Some(field) {
            self.k.t.accent
        } else {
            self.k.t.ink
        }
    }
}

/// A field of demo `D`, from [`field!`]: its name, how its value is read, and where it is set.
#[derive(Debug)]
pub(crate) struct Field<D, T> {
    pub(crate) name: &'static str,
    pub(crate) get: fn(&D) -> T,
    pub(crate) slot: fn(&mut D) -> &mut T,
}

impl<D, T> Clone for Field<D, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D, T> Copy for Field<D, T> {}

impl<D: Demo, T: 'static> Field<D, T> {
    /// A person's change of the field, which the code then marks.
    fn change(self, value: T) -> Action {
        stage::change_page(move |state: &mut StageState<D>| {
            *(self.slot)(&mut state.demo) = value;
            state.marked = Marked::Knob(self.name);
        })
    }
}

/// `field!(gap)`: the [`Field`] `gap` of the demo whose knobs these are.
macro_rules! field {
    ($name:ident) => {
        $crate::stage::inspector::Field {
            name: stringify!($name),
            get: |demo| demo.$name,
            slot: |demo| &mut demo.$name,
        }
    };
}
pub(crate) use field;

/// A slider's range, how far one step moves it, and the unit after its value.
#[derive(Clone, Debug)]
pub(crate) struct Number {
    pub(crate) range: RangeInclusive<f64>,
    pub(crate) step: f64,
    pub(crate) unit: &'static str,
}

impl Number {
    /// The decimals the step has, 3 at most, so the value never shows a digit the slider cannot
    /// move: the fewest that make the step whole. The tolerance is f64's error in such a step,
    /// under 1e-15 of it, well inside 1e-9.
    fn decimals(&self) -> usize {
        (0_u8..=3)
            .find(|&d| {
                let scaled = self.step * 10_f64.powi(i32::from(d));
                (scaled - scaled.round()).abs() < 1e-9
            })
            .map_or(3, usize::from)
    }
}

/// A named value of a choice, from [`choice!`], and the code that makes it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Choice<T> {
    pub(crate) label: &'static str,
    pub(crate) value: T,
    pub(crate) code: &'static str,
}

fn option_of<T: Copy + PartialEq>(options: &[Choice<T>], value: T) -> &Choice<T> {
    options
        .iter()
        .find(|option| option.value == value)
        .expect("a choice holds one of its options")
}

/// `choice!("Fill", Sizing::FILL)`: a [`Choice`] whose code is the value's own tokens.
macro_rules! choice {
    ($label:literal, $value:expr) => {
        $crate::stage::inspector::Choice {
            label: $label,
            value: $value,
            code: stringify!($value),
        }
    };
}
pub(crate) use choice;

/// A knob's value as the code shows it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown {
    pub(super) field: &'static str,
    pub(super) value: ShownValue,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ShownValue {
    Number { value: f32, decimals: usize },
    Count(i32),
    Code(&'static str),
    Flag(bool),
    Color(RgbaF32),
}

/// The Rust literal or path that makes the value.
impl Display for ShownValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Number { value, decimals } => write!(f, "{value:.*}", decimals.max(1)),
            Self::Count(count) => count.fmt(f),
            Self::Code(code) => f.write_str(code),
            Self::Flag(on) => on.fmt(f),
            Self::Color(color) => {
                let SrgbaU8 { r, g, b, a } = color.to_srgba8();
                if a == u8::MAX {
                    write!(f, "RgbaF32::hex(0x{r:02x}{g:02x}{b:02x})")
                } else {
                    write!(f, "RgbaF32::hexa(0x{r:02x}{g:02x}{b:02x}{a:02x})")
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) mod test_internals {
    use std::fmt::{self, Debug, Formatter};
    use std::ops::RangeInclusive;

    use palantir::{RgbaF32, SrgbaU8};

    use crate::stage::inspector::Field;

    type Set<D> = Box<dyn FnOnce(&mut D)>;

    /// A run of settings that is always the same: xorshift64 from a fixed seed. Each record picks
    /// one for every knob it draws, and the next frame shows them.
    pub(crate) struct Shake<D> {
        random: u64,
        picked: Vec<Set<D>>,
    }

    impl<D> Debug for Shake<D> {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            f.debug_struct("Shake")
                .field("random", &self.random)
                .finish_non_exhaustive()
        }
    }

    impl<D> Default for Shake<D> {
        fn default() -> Self {
            Self {
                random: 0x2545_f491_4f6c_dd1d,
                picked: Vec::new(),
            }
        }
    }

    impl<D: 'static> Shake<D> {
        /// Set what the last record picked.
        pub(crate) fn apply(&mut self, demo: &mut D) {
            for set in self.picked.drain(..) {
                set(demo);
            }
        }

        pub(super) fn set<T: 'static>(&mut self, field: Field<D, T>, value: T) {
            self.picked
                .push(Box::new(move |demo| *(field.slot)(demo) = value));
        }

        pub(super) fn below(&mut self, count: usize) -> usize {
            self.random ^= self.random << 13;
            self.random ^= self.random >> 7;
            self.random ^= self.random << 17;
            usize::try_from(self.random >> 32).expect("32 bits fit") % count
        }

        /// Either end of the range or its middle, where a stage breaks if it does.
        #[expect(clippy::cast_possible_truncation, reason = "a knob holds an f32")]
        pub(super) fn number(&mut self, range: &RangeInclusive<f64>) -> f32 {
            let (start, end) = (*range.start(), *range.end());
            [start, f64::midpoint(start, end), end][self.below(3)] as f32
        }

        pub(super) fn count(&mut self, range: &RangeInclusive<i32>) -> i32 {
            let (start, end) = (*range.start(), *range.end());
            [start, i32::midpoint(start, end), end][self.below(3)]
        }

        pub(super) fn color(&mut self) -> RgbaF32 {
            let alpha = [0, 128, 255][self.below(3)];
            RgbaF32::from_srgba8(SrgbaU8::new(40, 120, 200, alpha))
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::RgbaF32;

    use crate::stage::inspector::{Number, ShownValue};

    /// A knob shows as many decimals as its step has, and no more: 1 and 50 none, 0.5 one, 0.05
    /// and 0.25 two.
    #[test]
    fn a_number_shows_its_step_s_decimals() {
        let decimals = |step| {
            Number {
                range: 0.0..=1.0,
                step,
                unit: "",
            }
            .decimals()
        };
        assert_eq!([1.0, 50.0, 0.5, 0.05, 0.25].map(decimals), [0, 0, 1, 2, 2]);
    }

    /// Each value reads as the Rust that makes it: a float keeps a decimal its step has not, and a
    /// color names its alpha only where it has one.
    #[test]
    fn a_value_reads_as_code() {
        let number = |value, decimals| ShownValue::Number { value, decimals }.to_string();
        assert_eq!(number(18.0, 0), "18.0");
        assert_eq!(number(0.35, 2), "0.35");
        assert_eq!(number(-4.0, 0), "-4.0");
        assert_eq!(ShownValue::Count(3).to_string(), "3");
        assert_eq!(ShownValue::Flag(false).to_string(), "false");
        assert_eq!(ShownValue::Code("Sizing::FILL").to_string(), "Sizing::FILL");
        let color = RgbaF32::hex(0x0a82f6);
        assert_eq!(
            ShownValue::Color(color).to_string(),
            "RgbaF32::hex(0x0a82f6)"
        );
        assert_eq!(
            ShownValue::Color(color.with_alpha(0.0)).to_string(),
            "RgbaF32::hexa(0x0a82f600)"
        );
    }
}
