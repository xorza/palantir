//! [`Demo`]: a thing at work, its controls, and the code that draws it. Then the controls the demos
//! share.

use std::fmt::Display;
use std::ops::RangeInclusive;

use palantir::{
    Align, Axis, BarMode, Button, Chrome, ClipMode, ComboBox, Configure, Corners, FontFamily,
    FontWeight, HAlign, Justify, Numeric, Panel, RadioGroup, RadioLook, RgbaF32, Scroll, SizeSpec,
    Sizing, Slider, Text, TextInput, TextStyleOverrides, TextWrap, VAlign, fmt,
};

use crate::app::{Action, Showcase, Ui};
use crate::style::{self, INK_ON_COLOR};

/// A page's own file, which its demos show their functions out of.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source {
    pub(crate) file: &'static str,
    pub(crate) text: &'static str,
}

/// One demo of a page: a constant, so its code is found while the app compiles, and a function that is
/// not in the file does not.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Demo {
    pub(crate) title: &'static str,
    about: &'static str,
    file: &'static str,
    code: &'static str,
    line_count: usize,
    /// Where the lines end that show before a person asks for all.
    fold: usize,
    stage: Stage,
    ground: Option<RgbaF32>,
}

/// What a demo stands on.
#[derive(Clone, Copy, Debug)]
enum Stage {
    /// The card itself, for widgets.
    Card,
    /// A drawing of this size, in the middle of a neutral ground.
    Drawing { width: f32, height: f32 },
    /// Small drawings side by side, each a [`figure`], which break into lines on a neutral ground.
    Figures,
    /// A drawing as wide as the page, this high.
    Whole { height: f32 },
}

const CORNER: f32 = 16.0;
const PADDING: f32 = 24.0;
pub(crate) const CONTROLS_WIDTH: f32 = 280.0;
/// The lines of a long function that show at first.
const LINES_SHOWN: usize = 12;
/// A function is long from this many lines on, so a fold never hides only a closing brace or two.
const LONG: usize = 17;

impl Demo {
    /// The demo whose code in `source` starts with `head`, such as `fn form`.
    pub(crate) const fn new(title: &'static str, source: Source, head: &'static str) -> Self {
        let code = find_item(source.text, head);
        let lines = Lines::of(code);
        Self {
            title,
            about: "",
            file: source.file,
            code,
            line_count: lines.count,
            fold: lines.fold,
            stage: Stage::Card,
            ground: None,
        }
    }

    /// A sentence under the title, for what the demo does not show by itself.
    pub(crate) const fn about(mut self, about: &'static str) -> Self {
        self.about = about;
        self
    }

    /// Give the function a neutral ground, and a box of this size in the middle of it.
    pub(crate) const fn drawing(mut self, width: f32, height: f32) -> Self {
        self.stage = Stage::Drawing { width, height };
        self
    }

    /// Give the function a neutral ground, for [`figure`]s side by side.
    pub(crate) const fn figures(mut self) -> Self {
        self.stage = Stage::Figures;
        self
    }

    /// Give the function a box as wide as the page, `height` high.
    pub(crate) const fn whole(mut self, height: f32) -> Self {
        self.stage = Stage::Whole { height };
        self
    }

    /// Give a drawing this ground, and not the neutral one.
    pub(crate) const fn over(mut self, ground: RgbaF32) -> Self {
        self.ground = Some(ground);
        self
    }

    pub(crate) fn show(self, ui: &mut Ui, app: &Showcase, body: impl FnOnce(&mut Ui)) {
        self.frame(ui, app, |ui| self.stage(ui, false, body));
    }

    /// The code alone, for what the demo before it shows at work.
    pub(crate) fn show_code(self, ui: &mut Ui, app: &Showcase) {
        self.titled(ui, |ui| self.code(ui, app, CORNER));
    }

    /// [`Self::show`], with `controls` in a column at its right.
    pub(crate) fn show_with(
        self,
        ui: &mut Ui,
        app: &Showcase,
        body: impl FnOnce(&mut Ui),
        controls: impl FnOnce(&mut Ui),
    ) {
        self.frame(ui, app, |ui| {
            Panel::hstack().size(SizeSpec::FILL_W).show(ui, |ui| {
                self.stage(ui, true, body);
                Panel::vstack()
                    .id_salt("controls")
                    .size((CONTROLS_WIDTH, Sizing::HUG))
                    .padding(PADDING)
                    .gap(18.0)
                    .show(ui, controls);
            });
        });
    }

    fn frame(self, ui: &mut Ui, app: &Showcase, stage: impl FnOnce(&mut Ui)) {
        self.titled(ui, |ui| {
            stage(ui);
            self.code(ui, app, 0.0);
        });
    }

    fn titled(self, ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
        Panel::vstack()
            .id_salt(self.title)
            .size(SizeSpec::FILL_W)
            .gap(12.0)
            .show(ui, |ui| {
                heading(ui, self.title);
                if !self.about.is_empty() {
                    note(ui, self.about);
                }
                style::card(ui, "card", SizeSpec::FILL_W, CORNER, body);
            });
    }

    fn stage(self, ui: &mut Ui, has_controls: bool, body: impl FnOnce(&mut Ui)) {
        let right = if has_controls { 0.0 } else { CORNER };
        let color = match self.ground {
            Some(ground) => ground,
            None => style::colors(ui).stage,
        };
        let ground = Chrome::rounded(color, Corners::new(CORNER, right, 0.0, 0.0));
        match self.stage {
            Stage::Card => {
                Panel::vstack()
                    .id_salt("stage")
                    .size(SizeSpec::FILL_W)
                    .padding(PADDING)
                    .gap(14.0)
                    .show(ui, body);
            }
            Stage::Drawing { width, height } => {
                Panel::zstack()
                    .id_salt("stage")
                    .size(SizeSpec::FILL)
                    .min_size((0.0, height + 2.0 * PADDING))
                    .child_align(Align::CENTER)
                    .chrome(ground)
                    .show(ui, |ui| {
                        Panel::zstack().size((width, height)).show(ui, body);
                    });
            }
            Stage::Figures => {
                Panel::wrap_hstack()
                    .id_salt("stage")
                    .size(SizeSpec::FILL_W)
                    .padding(PADDING)
                    .gap(32.0)
                    .line_gap(PADDING)
                    .justify(Justify::Center)
                    .chrome(ground)
                    .show(ui, body);
            }
            Stage::Whole { height } => {
                Panel::zstack()
                    .id_salt("stage")
                    .size(SizeSpec::FILL)
                    .min_size((0.0, height))
                    .chrome(ground)
                    .clip(ClipMode::Rounded)
                    .show(ui, body);
            }
        }
    }

    /// The function's text, and the way to have it.
    fn code(self, ui: &mut Ui, app: &Showcase, top_corners: f32) {
        let colors = style::colors(ui);
        let is_long = self.line_count >= LONG;
        let is_whole = !is_long || app.unfolded == Some(self.title);
        let code = self.code;
        Panel::vstack()
            .id_salt("code")
            .size(SizeSpec::FILL_W)
            .padding((20.0, 12.0, 14.0, 4.0))
            .gap(8.0)
            .chrome(Chrome::rounded(
                colors.well,
                Corners::new(top_corners, top_corners, CORNER, CORNER),
            ))
            .show(ui, |ui| {
                Panel::hstack()
                    .size(SizeSpec::FILL_W)
                    .gap(8.0)
                    .child_align(VAlign::Center)
                    .show(ui, |ui| {
                        Text::new(self.file)
                            .font_size(13.0)
                            .color(colors.dim)
                            .size(SizeSpec::FILL_W)
                            .show(ui);
                        let flat = style::flat_button(
                            ui,
                            14.0,
                            TextStyleOverrides::NONE.with_font_size(13.0),
                        );
                        if is_long {
                            let label = if is_whole {
                                ui.intern("Show less")
                            } else {
                                fmt!(ui, "Show all {} lines", self.line_count)
                            };
                            Button::new()
                                .id_salt("fold")
                                .label(label)
                                .style(&flat)
                                .show(ui)
                                .on_click(ui, move |_| Action::Unfold(self.title));
                        }
                        Button::new()
                            .id_salt("copy")
                            .label("Copy")
                            .style(&flat)
                            .show(ui)
                            .on_click(ui, move |_| Action::Copy(code));
                    });
                let shown = if is_whole { code } else { &code[..self.fold] };
                Scroll::horizontal()
                    .id_salt("lines")
                    .size((Sizing::FILL, Sizing::HUG))
                    .bar_mode(BarMode::Overlay)
                    .show(ui, |ui| {
                        Text::new(shown)
                            // Room under the last line for the bar of a line too long.
                            .margin((0.0, 0.0, 0.0, 12.0))
                            .family(FontFamily::MONO)
                            .font_size(13.0)
                            .line_height_factor(1.5)
                            .color(colors.ink)
                            .show(ui);
                    });
            });
    }
}

/// The text of the item of `source` that starts with `head`, to the brace that closes it.
const fn find_item(source: &'static str, head: &str) -> &'static str {
    let bytes = source.as_bytes();
    let mut start = 0;
    while !starts_item(bytes, start, head.as_bytes()) {
        start += 1;
        assert!(start < bytes.len(), "no such item in the source");
    }
    let mut end = start;
    // rustfmt puts the closing brace of an item alone at the start of a line.
    while !(bytes[end] == b'\n' && bytes[end + 1] == b'}') {
        end += 1;
    }
    source.split_at(end + 2).0.split_at(start).1
}

const fn starts_item(source: &[u8], at: usize, head: &[u8]) -> bool {
    let is_line_start = at == 0 || source[at - 1] == b'\n';
    is_line_start
        && starts_with(source, at, head)
        && !source[at + head.len()].is_ascii_alphanumeric()
        && source[at + head.len()] != b'_'
}

const fn starts_with(source: &[u8], at: usize, text: &[u8]) -> bool {
    if at + text.len() >= source.len() {
        return false;
    }
    let mut i = 0;
    while i < text.len() {
        if source[at + i] != text[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// How long a function's text is, and where its first lines end.
#[derive(Clone, Copy, Debug)]
struct Lines {
    count: usize,
    fold: usize,
}

impl Lines {
    const fn of(code: &str) -> Self {
        let bytes = code.as_bytes();
        let mut lines = Self {
            count: 1,
            fold: bytes.len(),
        };
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\n' {
                if lines.count == LINES_SHOWN {
                    lines.fold = i;
                }
                lines.count += 1;
            }
            i += 1;
        }
        lines
    }
}

/// The title of a demo, or of a part of one.
pub(crate) fn heading(ui: &mut Ui, title: &'static str) {
    Text::new(title)
        .id_salt(title)
        .font_size(18.0)
        .weight(FontWeight::SEMI_BOLD)
        .show(ui);
}

/// A sentence, in the ink of what is read second.
pub(crate) fn note(ui: &mut Ui, text: &'static str) {
    Text::new(text)
        .id_salt(text)
        .color(style::colors(ui).dim)
        .size(SizeSpec::FILL_W)
        .max_size((860.0, f32::INFINITY))
        .text_wrap(TextWrap::WrapWithOverflow)
        .show(ui);
}

/// A name and what it is now, at the two ends of a line.
pub(crate) fn readout<'a>(ui: &mut Ui, name: &'static str, value: impl Into<TextInput<'a>>) {
    Panel::hstack()
        .id_salt((name, "readout"))
        .size(SizeSpec::FILL_W)
        .gap(12.0)
        .show(ui, |ui| {
            Text::new(name)
                .color(style::colors(ui).dim)
                .size(SizeSpec::FILL_W)
                .show(ui);
            Text::new(value).show(ui);
        });
}

/// A slider under its name and its value. It moves in whole steps over a wide range, and in
/// hundredths over a narrow one.
pub(crate) fn knob<T: Numeric + Display>(
    ui: &mut Ui,
    name: &'static str,
    value: T,
    range: RangeInclusive<f64>,
    unit: &'static str,
    edit: impl Fn(T) -> Action + 'static,
) {
    let is_wide = range.end() - range.start() >= 10.0;
    Panel::vstack()
        .id_salt((name, "knob"))
        .size(SizeSpec::FILL_W)
        .gap(6.0)
        .show(ui, |ui| {
            let shown = if is_wide {
                fmt!(ui, "{value:.0}{unit}")
            } else {
                fmt!(ui, "{value:.2}{unit}")
            };
            readout(ui, name, shown);
            Slider::new(value, range)
                .step(if is_wide { 1.0 } else { 0.01 })
                .size((Sizing::FILL, Sizing::HUG))
                .show(ui)
                .on_change(ui, edit);
        });
}

/// One of a few things to pick, under its name: side by side while there are three or fewer, else in a
/// list that drops down.
pub(crate) fn choice<T: Copy + PartialEq + 'static, const N: usize>(
    ui: &mut Ui,
    name: &'static str,
    picked: T,
    options: &'static [(T, &'static str); N],
    edit: impl Fn(T) -> Action + 'static,
) {
    Panel::vstack()
        .id_salt((name, "choice"))
        .size(SizeSpec::FILL_W)
        .gap(8.0)
        .show(ui, |ui| {
            Text::new(name).color(style::colors(ui).dim).show(ui);
            if N <= 3 {
                segments(ui, picked, options, edit);
                return;
            }
            let picked = options.iter().find(|option| option.0 == picked);
            let picked = picked.expect("the options hold the pick");
            ComboBox::new(picked, *options, |option| option.1)
                .size((Sizing::FILL, Sizing::HUG))
                .show(ui)
                .on_change(ui, move |option| edit(option.0));
        });
}

/// One of a few things to pick, side by side.
#[track_caller]
pub(crate) fn segments<T: Copy + PartialEq + 'static>(
    ui: &mut Ui,
    picked: T,
    options: &'static [(T, &'static str)],
    edit: impl Fn(T) -> Action + 'static,
) {
    RadioGroup::new(&picked)
        .auto_id()
        .look(RadioLook::Segment(None))
        .axis(Axis::X)
        .size(SizeSpec::FILL_W)
        .show(ui, |ui, group| {
            for &(value, label) in options {
                group
                    .option(value)
                    .label(label)
                    .size((Sizing::FILL, 28.0))
                    .show(ui);
            }
        })
        .on_change(ui, edit);
}

/// A line of things, centered on it.
#[track_caller]
pub(crate) fn row(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::wrap_hstack()
        .auto_id()
        .size(SizeSpec::FILL_W)
        .gap(12.0)
        .line_gap(10.0)
        .child_align(VAlign::Center)
        .show(ui, body);
}

/// A drawing over its caption, for a demo of several.
pub(crate) fn figure(
    ui: &mut Ui,
    caption: &'static str,
    size: (f32, f32),
    body: impl FnOnce(&mut Ui),
) {
    Panel::vstack()
        .id_salt(caption)
        .gap(10.0)
        .child_align(HAlign::Center)
        .show(ui, |ui| {
            Panel::zstack().size(size).show(ui, body);
            Text::new(caption)
                .font_size(13.0)
                .color(style::colors(ui).dim)
                .show(ui);
        });
}

/// The ground of a container, so that a demo of layout shows where it ends.
pub(crate) fn tray(ui: &Ui) -> Chrome {
    Chrome::rounded(style::colors(ui).tray, 10.0)
}

/// A colored box with a word in it, for the demos of layout.
pub(crate) fn tile(ui: &mut Ui, label: &'static str, color: RgbaF32, size: impl Into<SizeSpec>) {
    Panel::zstack()
        .id_salt(label)
        .size(size)
        .padding((10.0, 6.0))
        .child_align(Align::CENTER)
        .chrome(Chrome::rounded(color, 8.0))
        .show(ui, |ui| {
            Text::new(label).color(INK_ON_COLOR).show(ui);
        });
}

#[cfg(test)]
mod tests {
    use crate::demo::{Demo, LINES_SHOWN, Source};

    const SOURCE: Source = Source {
        file: "a.rs",
        text: "fn long_name() {}\n\nfn name_long() {}\n\nfn name(x: u8) -> u8 {\n    if x > 1 {\n        return 2;\n    }\n    x\n}\n\nfn other() {\n    name(1);\n}\n",
    };

    /// `name` is found past `long_name` and `name_long`, and ends at its own brace, 6 lines
    /// on, not at the one of the `if` in it.
    #[test]
    fn a_demo_holds_its_function_whole() {
        const DEMO: Demo = Demo::new("A", SOURCE, "fn name");
        assert_eq!(
            DEMO.code,
            "fn name(x: u8) -> u8 {\n    if x > 1 {\n        return 2;\n    }\n    x\n}"
        );
        assert_eq!(DEMO.line_count, 6);
        assert_eq!(DEMO.fold, DEMO.code.len(), "short, so nothing is folded");
    }

    /// A function of 14 lines would fold after its twelfth.
    #[test]
    fn a_long_function_folds_at_a_line() {
        const LINES: Source = Source {
            file: "a.rs",
            text: "fn f() {\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n}\n",
        };
        const DEMO: Demo = Demo::new("A", LINES, "fn f");
        assert_eq!(DEMO.line_count, 14);
        let shown = &DEMO.code[..DEMO.fold];
        assert_eq!(shown.lines().count(), LINES_SHOWN);
        assert!(shown.ends_with("\n11"), "{shown}");
    }
}
