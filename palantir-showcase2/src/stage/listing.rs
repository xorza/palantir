//! [`Listing`]: a function's own source, with the knobs' values in it.

use std::fmt::Write;
use std::iter;
use std::ops::Range;
use std::rc::Rc;

use palantir::{
    BarMode, Button, Chrome, ClipMode, Configure, Corners, Panel, Scroll, SizeSpec, Sizing, Text,
    VAlign, fmt,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::Source;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage;
use crate::stage::inspector::Shown;
use crate::stage::lexer;

/// The most lines a listing holds: what a person reads without losing the stage.
const LINES_MAX: usize = 40;
const LINE_H: f32 = 19.0;
/// How much of the accent lies under the value changed last.
const MARK_TINT: f32 = 0.16;

/// A function's body, cut from its file and split into runs once, when its page first opens.
#[derive(Debug)]
pub(crate) struct Listing {
    lines: Vec<Line>,
    runs: Vec<Run>,
}

#[derive(Clone, Debug)]
struct Line {
    /// The columns its text starts at.
    indent: usize,
    runs: Range<usize>,
}

/// A stretch of a line in one role.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Run {
    text: &'static str,
    role: Role,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Role {
    Plain,
    /// A keyword or a comment.
    Quiet,
    /// `self.name`, which shows the value of the knob that sets it, or itself where none does.
    Field(&'static str),
}

impl Listing {
    /// The body of `function` in `source`, its common indent removed, after that of `ahead` where
    /// `source` has such a one.
    ///
    /// # Panics
    ///
    /// When `source` has no `function`, or the bodies are over [`LINES_MAX`] lines.
    pub(crate) fn of(source: Source, ahead: Option<&str>, function: &str) -> Self {
        let mut listing = Self {
            lines: Vec::new(),
            runs: Vec::new(),
        };
        if let Some(body) = ahead.and_then(|ahead| lexer::body(source.text, ahead)) {
            listing.push(source, body);
        }
        let body = lexer::body(source.text, function)
            .unwrap_or_else(|| panic!("{} has no fn {function}", source.path));
        listing.push(source, body);
        assert!(
            listing.lines.len() <= LINES_MAX,
            "fn {function} in {} is {} lines, past {LINES_MAX}",
            source.path,
            listing.lines.len()
        );
        listing
    }

    fn push(&mut self, source: Source, body: Range<usize>) {
        let Self { lines, runs } = self;
        // From the first line's indent, which the others are measured against, to the last text. A
        // checkout on Windows ends its lines in CRLF.
        let body = source.text[body]
            .trim_end()
            .trim_start_matches(['\r', '\n']);
        let common = body
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(indent_of)
            .min()
            .unwrap_or(0);
        let spans = lexer::roles(body);
        let mut line_start = 0;
        for line in body.split('\n') {
            let indent = indent_of(line);
            let text = line_start + indent..line_start + line.trim_end().len();
            let first = runs.len();
            for (span, role) in &spans {
                let span = span.start.max(text.start)..span.end.min(text.end);
                if span.start < span.end {
                    runs.push(Run {
                        text: &body[span],
                        role: *role,
                    });
                }
            }
            lines.push(Line {
                indent: indent.saturating_sub(common),
                runs: first..runs.len(),
            });
            line_start += line.len() + 1;
        }
    }

    /// Record it with `values` in it, the one that sets `marked` lit. `code` gives what "Copy" puts
    /// on the clipboard.
    pub(crate) fn show(
        &self,
        ui: &mut Ui,
        k: Kit,
        values: &[Shown],
        marked: Option<&str>,
        code: fn(&mut AppState) -> String,
    ) {
        // The button stands beside the scroll, so no code runs under it.
        Panel::hstack()
            .id_salt("code")
            .size(SizeSpec::FILL)
            .chrome(k.t.card())
            .clip(ClipMode::Rounded)
            .show(ui, |ui| {
                Scroll::both()
                    .id_salt("code lines")
                    .size(SizeSpec::FILL)
                    .bar_mode(BarMode::Overlay)
                    .padding(M.space.lg)
                    .show(ui, |ui| {
                        // A scroll along both axes stacks what it holds.
                        Panel::vstack().show(ui, |ui| {
                            for (idx, line) in self.lines.iter().enumerate() {
                                self.line(ui, k, idx, line, values, marked);
                            }
                        });
                    });
                copy_button(ui, code);
            });
    }

    fn line(
        &self,
        ui: &mut Ui,
        k: Kit,
        idx: usize,
        line: &Line,
        values: &[Shown],
        marked: Option<&str>,
    ) {
        Panel::hstack()
            .id_salt(idx)
            .size((Sizing::HUG, Sizing::fixed(LINE_H)))
            .child_align(VAlign::Center)
            .show(ui, |ui| {
                if line.indent > 0 {
                    let indent = fmt!(ui, "{:1$}", "", line.indent);
                    Text::new(indent)
                        .id_salt("indent")
                        .style(&k.t.mono(k.t.ink))
                        .show(ui);
                }
                for (idx, run) in self.runs[line.runs.clone()].iter().enumerate() {
                    let plain = |ui: &mut Ui, ink| {
                        Text::new(run.text)
                            .id_salt(idx)
                            .style(&k.t.mono(ink))
                            .show(ui);
                    };
                    match run.role {
                        Role::Plain => {
                            plain(ui, k.t.ink);
                        }
                        Role::Quiet => {
                            plain(ui, k.t.ink_dim);
                        }
                        Role::Field(field) => {
                            let Some(shown) = values.iter().find(|shown| shown.field == field)
                            else {
                                plain(ui, k.t.ink);
                                continue;
                            };
                            let (ink, under) = if marked == Some(field) {
                                (k.t.accent, k.t.accent.with_alpha(MARK_TINT))
                            } else {
                                (k.t.ink, k.t.picked)
                            };
                            let value = fmt!(ui, "{}", shown.value);
                            Panel::hstack()
                                .id_salt(idx)
                                .chrome(Chrome::rounded(under, Corners::all(M.radius.mark)))
                                .show(ui, |ui| {
                                    Text::new(value).style(&k.t.mono(ink)).show(ui);
                                });
                        }
                    }
                }
            });
    }

    /// The code as it shows, for the clipboard.
    pub(crate) fn text(&self, values: &[Shown]) -> String {
        let mut text = String::new();
        for line in &self.lines {
            if !text.is_empty() {
                text.push('\n');
            }
            text.extend(iter::repeat_n(' ', line.indent));
            for run in &self.runs[line.runs.clone()] {
                let shown = match run.role {
                    Role::Field(field) => values.iter().find(|shown| shown.field == field),
                    Role::Plain | Role::Quiet => None,
                };
                match shown {
                    Some(shown) => write!(text, "{}", shown.value).expect("a String takes all"),
                    None => text.push_str(run.text),
                }
            }
        }
        text
    }
}

fn copy_button(ui: &mut Ui, code: fn(&mut AppState) -> String) {
    let theme = Rc::clone(ui.theme());
    Button::new()
        .id_salt("copy")
        .label("Copy")
        .style(&theme.menu_bar.title)
        .align(VAlign::Top)
        .margin(M.space.sm)
        .show(ui)
        .on_click(ui, move |_| {
            stage::ask(move |app, commands| commands.copy_text(code(app)))
        });
}

/// The spaces `line` starts with.
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

#[cfg(test)]
mod test_internals {
    use crate::stage::listing::{Listing, Role};

    impl Listing {
        /// The fields its code reads, in order.
        pub(crate) fn fields(&self) -> impl Iterator<Item = &'static str> {
            self.runs.iter().filter_map(|run| match run.role {
                Role::Field(field) => Some(field),
                Role::Plain | Role::Quiet => None,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use palantir::RgbaF32;

    use crate::entry::Source;
    use crate::stage::inspector::{Shown, ShownValue};
    use crate::stage::listing::{Listing, Role};

    fn listing(text: &'static str) -> Listing {
        Listing::of(Source { path: "made", text }, None, "stage")
    }

    const SHADOW: &str = "\
impl Demo for Made {
    fn stage(&mut self) {
        let shadow = Shadow::drop(self.color, self.offset);
        if self.on {
            // self.blur is a comment
            card(\"self.blur }\", '}', self.blur(), self.layers);
        }
    }

    fn after(&self) {}
}
";

    /// The body alone comes out, at its own indent: the brace in the string and in the `char` close
    /// nothing. A field shows its knob's value, a float with a decimal and a count with none; one
    /// no knob sets, a method and a name in a comment or a string stay as they are. A file whose
    /// lines end in CRLF gives the same.
    #[test]
    fn a_body_is_cut_and_holds_the_values() {
        let shown = |field, value| Shown { field, value };
        let offset = |value| ShownValue::Number { value, decimals: 0 };
        let mut values = [
            shown("color", ShownValue::Color(RgbaF32::hex(0x3b82f6))),
            shown("offset", offset(18.0)),
            shown("on", ShownValue::Flag(true)),
        ];
        let listing = listing(SHADOW);
        let text = |offset: &str| {
            format!(
                "let shadow = Shadow::drop(RgbaF32::hex(0x3b82f6), {offset});\n\
                 if true {{\n    // self.blur is a comment\n    \
                 card(\"self.blur }}\", '}}', self.blur(), self.layers);\n}}"
            )
        };
        assert_eq!(listing.text(&values), text("18.0"));
        values[1].value = offset(4.0);
        assert_eq!(listing.text(&values), text("4.0"), "one knob, its own run");
        values[1].value = ShownValue::Count(4);
        assert_eq!(listing.text(&values), text("4"));
        let crlf = Box::leak(SHADOW.replace('\n', "\r\n").into_boxed_str());
        assert_eq!(self::listing(crlf).text(&values), text("4"), "CRLF");
        let fields: Vec<_> = listing.fields().collect();
        assert_eq!(fields, ["color", "offset", "on", "layers"]);
    }

    /// The runs of `let a: &'a str = 'b';`: the keyword is quiet, and the lifetime's quote opens
    /// no `char`, which would swallow the rest.
    #[test]
    fn a_lifetime_opens_no_char() {
        let listing = listing("fn stage() { let a: &'a str = 'b'; let c = '\\''; }");
        let runs: Vec<_> = listing
            .runs
            .iter()
            .map(|run| (run.text, run.role))
            .collect();
        assert_eq!(
            runs,
            [
                ("let", Role::Quiet),
                (" a: &'a str = 'b'; ", Role::Plain),
                ("let", Role::Quiet),
                (" c = '\\'';", Role::Plain),
            ]
        );
    }

    /// A function named in a comment, nested ones and all, or in a string, raw or not, is not the
    /// one that is cut.
    #[test]
    fn a_name_outside_the_code_is_passed_over() {
        let listing = listing(
            "/* fn stage() { b(); } /* } */ */ r#\"fn stage() { \" }\"# \"fn stage() { c(); }\"\n\
             fn stage() { a(); }",
        );
        assert_eq!(listing.text(&[]), "a();");
    }

    #[test]
    #[should_panic(expected = "made has no fn stage")]
    fn a_missing_function_is_refused() {
        listing("fn staged() {} // fn stage() {}");
    }

    fn of_lines(count: usize) -> &'static str {
        Box::leak(format!("fn stage() {{\n{}}}", "    a();\n".repeat(count)).into_boxed_str())
    }

    #[test]
    fn forty_lines_fit() {
        assert_eq!(listing(of_lines(40)).lines.len(), 40);
    }

    #[test]
    #[should_panic(expected = "is 41 lines, past 40")]
    fn forty_one_lines_are_refused() {
        listing(of_lines(41));
    }
}
