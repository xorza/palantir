//! [`Script`]: a shot script parsed line by line, its header and its steps.

use std::error;
use std::fmt::{self, Display, Formatter};
use std::num::NonZeroU32;
use std::str::FromStr;
use std::time::Duration;

use palantir::glam::{UVec2, Vec2};
use palantir::{
    ColorScheme, Locator, PlayStep, PointerButton, Rect, Shortcut, ShortcutMods, SystemScale,
    WheelDelta, ZoomFactor,
};

use crate::shot_name::ShotName;

/// The longest a script waits at one step.
const WAIT_MAX: Duration = Duration::from_secs(60);

/// What a script sets before its first step; each has the default [`Header::default`] names.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Header {
    /// The window, in physical pixels.
    pub(crate) size: UVec2,
    /// Physical pixels per logical pixel.
    pub(crate) scale: SystemScale,
    /// The page the app opens on, by its label; the first page for none.
    pub(crate) page: Option<String>,
    /// The longest side a picture is written at.
    pub(crate) max_side: NonZeroU32,
    /// The scheme the window reports as the system's; `None` reports nothing, so a page that
    /// follows the system shows the fallback.
    pub(crate) scheme: Option<ColorScheme>,
}

impl Default for Header {
    /// 1600 × 1000 at scale 1, the first page, pictures up to 2576 px a side, no system scheme.
    fn default() -> Self {
        Self {
            size: UVec2::new(1600, 1000),
            scale: SystemScale::ONE,
            page: None,
            max_side: NonZeroU32::new(2576).unwrap(),
            scheme: None,
        }
    }
}

/// One step of a script, with the line it is on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Step {
    /// From 1.
    pub(crate) line: usize,
    pub(crate) kind: StepKind,
}

impl Step {
    /// Whether its picture takes the file `name` does.
    fn writes(&self, name: &ShotName) -> bool {
        matches!(&self.kind, StepKind::Shot { name: held, .. } if held.is_same_file(name))
    }
}

/// What a step does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum StepKind {
    /// Play an action, as a person at the window would.
    Act(PlayStep),
    /// Write a picture of the window or a region of it.
    Shot {
        name: ShotName,
        region: Option<Region>,
        /// The magnification of the region, nearest; 1 fits the picture to the largest side.
        zoom: NonZeroU32,
    },
    /// Print the sRGB bytes under one logical pixel.
    Probe(Vec2),
    /// List the visible widgets whose text holds the filter.
    Widgets(Option<String>),
}

/// The part of the window a shot takes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Region {
    At(Locator),
    Rect(Rect),
}

/// How a press is made: the button, and the modifiers held through it.
#[derive(Clone, Copy, Debug)]
struct Press {
    button: PointerButton,
    mods: ShortcutMods,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Script {
    pub(crate) header: Header,
    pub(crate) steps: Vec<Step>,
}

/// Why a line does not parse, with its line from 1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ParseError {
    pub(crate) line: usize,
    pub(crate) kind: ParseErrorKind,
}

/// The cases a line can fail by.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ParseErrorKind {
    /// A first word that names no instruction.
    Unknown(String),
    /// A header line after the first step.
    LateHeader(String),
    /// A word missing at the end of the line: what it expected.
    Missing(&'static str),
    /// A word that does not read as what the place expects.
    Bad {
        expected: &'static str,
        found: String,
    },
    /// A word left over after the line was read.
    Extra(String),
    /// A quote that does not end.
    OpenQuote,
    /// A shot whose picture would replace the one of an earlier line.
    DuplicateShot { name: ShotName, first: usize },
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.kind {
            ParseErrorKind::Unknown(word) => {
                write!(f, "unknown instruction `{word}`; expected ")?;
                let (last, rest) = Instruction::ALL.split_last().expect("instructions exist");
                for (idx, instruction) in rest.iter().enumerate() {
                    let separator = if idx == 0 { "" } else { ", " };
                    write!(f, "{separator}{}", instruction.word())?;
                }
                write!(f, " or {}", last.word())
            }
            ParseErrorKind::LateHeader(word) => {
                write!(f, "`{word}` sets the header, before the first step")
            }
            ParseErrorKind::Missing(expected) => write!(f, "expected {expected} at the end"),
            ParseErrorKind::Bad { expected, found } => {
                write!(f, "expected {expected}, found `{found}`")
            }
            ParseErrorKind::Extra(word) => write!(f, "unexpected `{word}` at the end"),
            ParseErrorKind::OpenQuote => f.write_str("a quote does not end"),
            ParseErrorKind::DuplicateShot { name, first } => {
                write!(f, "the shot `{name}` would replace the one of line {first}")
            }
        }
    }
}

impl error::Error for ParseError {}

impl Script {
    /// Read `text`, one instruction a line; a blank line and one that starts with `//` are
    /// skipped.
    pub(crate) fn parse(text: &str) -> Result<Self, ParseError> {
        let mut header = Header::default();
        let mut steps: Vec<Step> = Vec::new();
        for (idx, raw) in text.lines().enumerate() {
            let line = idx + 1;
            let fail = |kind| ParseError { line, kind };
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            let mut words = Words::of(trimmed).map_err(fail)?;
            let head = words.next_word("an instruction").map_err(fail)?;
            let instruction = head.parse::<Instruction>().map_err(fail)?;
            if instruction.is_header() && !steps.is_empty() {
                return Err(fail(ParseErrorKind::LateHeader(head)));
            }
            let kind = read(instruction, &mut words, &mut header).map_err(fail)?;
            words.end().map_err(fail)?;
            if let Some(kind) = kind {
                if let StepKind::Shot { name, .. } = &kind
                    && let Some(first) = steps.iter().find(|step| step.writes(name))
                {
                    return Err(fail(ParseErrorKind::DuplicateShot {
                        name: name.clone(),
                        first: first.line,
                    }));
                }
                steps.push(Step { line, kind });
            }
        }
        Ok(Self { header, steps })
    }
}

/// Each instruction a line starts with: the header's, then the steps'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Instruction {
    Size,
    Scale,
    Page,
    MaxSide,
    Scheme,
    Click,
    DoubleClick,
    Hover,
    Drag,
    ScrollPixels,
    ScrollLines,
    Pinch,
    Key,
    Type,
    Wait,
    Shot,
    Probe,
    Widgets,
}

impl Instruction {
    pub(super) const ALL: [Self; 18] = [
        Self::Size,
        Self::Scale,
        Self::Page,
        Self::MaxSide,
        Self::Scheme,
        Self::Click,
        Self::DoubleClick,
        Self::Hover,
        Self::Drag,
        Self::ScrollPixels,
        Self::ScrollLines,
        Self::Pinch,
        Self::Key,
        Self::Type,
        Self::Wait,
        Self::Shot,
        Self::Probe,
        Self::Widgets,
    ];

    /// The word a script spells it with.
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Scale => "scale",
            Self::Page => "page",
            Self::MaxSide => "max-side",
            Self::Scheme => "scheme",
            Self::Click => "click",
            Self::DoubleClick => "double-click",
            Self::Hover => "hover",
            Self::Drag => "drag",
            Self::ScrollPixels => "scroll-pixels",
            Self::ScrollLines => "scroll-lines",
            Self::Pinch => "pinch",
            Self::Key => "key",
            Self::Type => "type",
            Self::Wait => "wait",
            Self::Shot => "shot",
            Self::Probe => "probe",
            Self::Widgets => "widgets",
        }
    }

    /// Whether it sets the header, which comes before the first step.
    pub(super) const fn is_header(self) -> bool {
        matches!(
            self,
            Self::Size | Self::Scale | Self::Page | Self::MaxSide | Self::Scheme
        )
    }
}

impl FromStr for Instruction {
    type Err = ParseErrorKind;

    fn from_str(word: &str) -> Result<Self, ParseErrorKind> {
        Self::ALL
            .into_iter()
            .find(|instruction| instruction.word() == word)
            .ok_or_else(|| ParseErrorKind::Unknown(word.to_owned()))
    }
}

/// `instruction` read from `words`: a header's value set in `header`, `None`; a step's kind.
fn read(
    instruction: Instruction,
    words: &mut Words,
    header: &mut Header,
) -> Result<Option<StepKind>, ParseErrorKind> {
    let act = |action| Ok(Some(StepKind::Act(action)));
    match instruction {
        Instruction::Size => {
            header.size = words.size()?;
            Ok(None)
        }
        Instruction::Scale => {
            header.scale = words.system_scale()?;
            Ok(None)
        }
        Instruction::Page => {
            header.page = Some(words.text("a quoted page label")?);
            Ok(None)
        }
        Instruction::MaxSide => {
            header.max_side = words.count("a largest side in pixels")?;
            Ok(None)
        }
        Instruction::Scheme => {
            header.scheme = Some(words.color_scheme()?);
            Ok(None)
        }
        Instruction::Click => {
            let at = words.locator()?;
            let Press { button, mods } = words.press()?;
            act(PlayStep::Click { at, button, mods })
        }
        Instruction::DoubleClick => act(PlayStep::DoubleClick(words.locator()?)),
        Instruction::Hover => act(PlayStep::Hover(words.locator()?)),
        Instruction::Drag => {
            let from = words.locator()?;
            words.keyword("to")?;
            let to = words.locator()?;
            let Press { button, mods } = words.press()?;
            act(PlayStep::Drag {
                from,
                to,
                button,
                mods,
                steps: PlayStep::DRAG_STEPS,
            })
        }
        Instruction::ScrollPixels => {
            let at = words.locator()?;
            let delta = WheelDelta::pixels(words.pair("a scroll dx,dy in pixels")?);
            act(PlayStep::Scroll { at, delta })
        }
        Instruction::ScrollLines => {
            let at = words.locator()?;
            let delta = WheelDelta::notches(words.pair("a scroll dx,dy in notches")?);
            act(PlayStep::Scroll { at, delta })
        }
        Instruction::Pinch => {
            let at = words.locator()?;
            let factor = words.zoom("a pinch factor above 0")?;
            act(PlayStep::Pinch { at, factor })
        }
        Instruction::Key => {
            let word = words.next_word("a key, as ctrl+z")?;
            let shortcut = word.parse::<Shortcut>().map_err(|_| ParseErrorKind::Bad {
                expected: "a key, as ctrl+z or enter",
                found: word,
            })?;
            act(PlayStep::Key(shortcut))
        }
        Instruction::Type => act(PlayStep::Type(words.text("quoted text")?)),
        Instruction::Wait => act(PlayStep::Wait(words.duration()?)),
        Instruction::Shot => {
            let name = words.shot_name()?;
            let mut region = None;
            let mut zoom = None;
            while let Some(option) = words.peek() {
                match option {
                    "region" if region.is_none() => {
                        words.skip();
                        region = Some(words.region()?);
                    }
                    "zoom" if zoom.is_none() => {
                        words.skip();
                        zoom = Some(words.count("a zoom of 1 or more")?);
                    }
                    _ => break,
                }
            }
            Ok(Some(StepKind::Shot {
                name,
                region,
                zoom: zoom.unwrap_or(NonZeroU32::MIN),
            }))
        }
        Instruction::Probe => Ok(Some(StepKind::Probe(words.pair("a logical point x,y")?))),
        Instruction::Widgets => Ok(Some(StepKind::Widgets(
            words.peek().is_some().then(|| words.word_or_text()),
        ))),
    }
}

/// The words of one line: a quoted string with what follows it up to a space is one word.
#[derive(Debug)]
struct Words {
    words: Vec<String>,
    next: usize,
}

impl Words {
    fn of(line: &str) -> Result<Self, ParseErrorKind> {
        let mut words = Vec::new();
        let mut chars = line.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
                continue;
            }
            let mut word = String::new();
            let mut quoted = false;
            while let Some(&c) = chars.peek() {
                if c == '"' {
                    quoted = !quoted;
                } else if c == '\\' && quoted {
                    word.push(c);
                    chars.next();
                    let escaped = chars.next().ok_or(ParseErrorKind::OpenQuote)?;
                    word.push(escaped);
                    continue;
                } else if c.is_whitespace() && !quoted {
                    break;
                }
                word.push(c);
                chars.next();
            }
            if quoted {
                return Err(ParseErrorKind::OpenQuote);
            }
            words.push(word);
        }
        Ok(Self { words, next: 0 })
    }

    fn peek(&self) -> Option<&str> {
        self.words.get(self.next).map(String::as_str)
    }

    fn next_word(&mut self, expected: &'static str) -> Result<String, ParseErrorKind> {
        let word = self
            .words
            .get(self.next)
            .cloned()
            .ok_or(ParseErrorKind::Missing(expected))?;
        self.skip();
        Ok(word)
    }

    fn skip(&mut self) {
        debug_assert!(self.next < self.words.len(), "a word was peeked");
        self.next += 1;
    }

    fn end(&self) -> Result<(), ParseErrorKind> {
        self.peek()
            .map_or(Ok(()), |word| Err(ParseErrorKind::Extra(word.to_owned())))
    }

    fn keyword(&mut self, keyword: &'static str) -> Result<(), ParseErrorKind> {
        let word = self.next_word(keyword)?;
        if word == keyword {
            Ok(())
        } else {
            Err(ParseErrorKind::Bad {
                expected: keyword,
                found: word,
            })
        }
    }

    /// `light` or `dark`.
    fn color_scheme(&mut self) -> Result<ColorScheme, ParseErrorKind> {
        const EXPECTED: &str = "`light` or `dark`";
        match self.next_word(EXPECTED)?.as_str() {
            "light" => Ok(ColorScheme::Light),
            "dark" => Ok(ColorScheme::Dark),
            found => Err(ParseErrorKind::Bad {
                expected: EXPECTED,
                found: found.to_owned(),
            }),
        }
    }

    /// A quoted string, its quotes and escapes taken off.
    fn text(&mut self, expected: &'static str) -> Result<String, ParseErrorKind> {
        let word = self.next_word(expected)?;
        unquote(&word)
            .filter(|(_, rest)| rest.is_empty())
            .map(|(text, _)| text)
            .ok_or(ParseErrorKind::Bad {
                expected,
                found: word,
            })
    }

    /// A quoted string, or a bare word as it is.
    fn word_or_text(&mut self) -> String {
        let word = self.words[self.next].clone();
        self.skip();
        bare(word)
    }

    /// A shot's name, bare or quoted.
    fn shot_name(&mut self) -> Result<ShotName, ParseErrorKind> {
        let expected = "a shot name of letters, digits, spaces, `-` and `_`";
        let word = self.next_word(expected)?;
        ShotName::checked(&bare(word.clone())).ok_or(ParseErrorKind::Bad {
            expected,
            found: word,
        })
    }

    fn system_scale(&mut self) -> Result<SystemScale, ParseErrorKind> {
        let expected = "a scale of 2e-4 or more";
        let word = self.next_word(expected)?;
        number(&word)
            .and_then(SystemScale::new)
            .ok_or(ParseErrorKind::Bad {
                expected,
                found: word,
            })
    }

    fn zoom(&mut self, expected: &'static str) -> Result<ZoomFactor, ParseErrorKind> {
        let word = self.next_word(expected)?;
        number(&word)
            .and_then(ZoomFactor::new)
            .ok_or(ParseErrorKind::Bad {
                expected,
                found: word,
            })
    }

    fn count(&mut self, expected: &'static str) -> Result<NonZeroU32, ParseErrorKind> {
        let word = self.next_word(expected)?;
        word.parse::<NonZeroU32>().ok().ok_or(ParseErrorKind::Bad {
            expected,
            found: word,
        })
    }

    fn pair(&mut self, expected: &'static str) -> Result<Vec2, ParseErrorKind> {
        let word = self.next_word(expected)?;
        pair(&word).ok_or(ParseErrorKind::Bad {
            expected,
            found: word,
        })
    }

    fn size(&mut self) -> Result<UVec2, ParseErrorKind> {
        let expected = "a size WxH in physical pixels";
        let word = self.next_word(expected)?;
        word.split_once('x')
            .and_then(|(w, h)| Some(UVec2::new(w.parse().ok()?, h.parse().ok()?)))
            .filter(|size| size.x > 0 && size.y > 0)
            .ok_or(ParseErrorKind::Bad {
                expected,
                found: word,
            })
    }

    fn duration(&mut self) -> Result<Duration, ParseErrorKind> {
        let expected = "a time of 60s at most, as 300ms or 2s";
        let word = self.next_word(expected)?;
        let duration = if let Some(ms) = word.strip_suffix("ms") {
            ms.parse::<u64>().ok().map(Duration::from_millis)
        } else {
            // `try_from_secs_f64` refuses a negative, a NaN and one past `Duration`'s range,
            // where `from_secs_f64` panics.
            word.strip_suffix('s')
                .and_then(|seconds| seconds.parse::<f64>().ok())
                .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
        };
        duration
            .filter(|&duration| duration <= WAIT_MAX)
            .ok_or(ParseErrorKind::Bad {
                expected,
                found: word,
            })
    }

    /// `"text"`, `"text"#2`, `x,y`, either with `+dx,dy`.
    fn locator(&mut self) -> Result<Locator, ParseErrorKind> {
        let expected = "a place: \"text\", \"text\"#2 or x,y, with +dx,dy to move it";
        let word = self.next_word(expected)?;
        locator(&word).ok_or(ParseErrorKind::Bad {
            expected,
            found: word,
        })
    }

    /// `x,y,w,h`, or a locator whose rect the region is.
    fn region(&mut self) -> Result<Region, ParseErrorKind> {
        let word = self.next_word("a region")?;
        let parts: Option<Vec<f32>> = word.split(',').map(number).collect();
        if let Some([x, y, w, h]) = parts.as_deref()
            && *w > 0.0
            && *h > 0.0
        {
            return Ok(Region::Rect(Rect::new(*x, *y, *w, *h)));
        }
        locator(&word).map(Region::At).ok_or(ParseErrorKind::Bad {
            expected: "a region: x,y,w,h or a place",
            found: word,
        })
    }

    /// `button left|right|middle` and `mods ctrl+shift`, in any order, each at most once.
    fn press(&mut self) -> Result<Press, ParseErrorKind> {
        let (mut button, mut mods) = (None, None);
        while let Some(option) = self.peek() {
            match option {
                "button" if button.is_none() => {
                    self.skip();
                    let word = self.next_word("left, right or middle")?;
                    button = Some(match word.as_str() {
                        "left" => PointerButton::Left,
                        "right" => PointerButton::Right,
                        "middle" => PointerButton::Middle,
                        _ => {
                            return Err(ParseErrorKind::Bad {
                                expected: "left, right or middle",
                                found: word,
                            });
                        }
                    });
                }
                "mods" if mods.is_none() => {
                    self.skip();
                    let word = self.next_word("modifiers, as ctrl+shift")?;
                    mods = Some(word.parse().map_err(|_| ParseErrorKind::Bad {
                        expected: "modifiers, as ctrl+shift",
                        found: word,
                    })?);
                }
                _ => break,
            }
        }
        Ok(Press {
            button: button.unwrap_or(PointerButton::Left),
            mods: mods.unwrap_or(ShortcutMods::NONE),
        })
    }
}

/// A quoted string's text, or a bare word as it is.
fn bare(word: String) -> String {
    let text = unquote(&word)
        .filter(|(_, rest)| rest.is_empty())
        .map(|(text, _)| text);
    text.unwrap_or(word)
}

/// The text between a word's leading quotes, its escapes taken off, and what follows the closing
/// quote; `None` for a word that does not start with a quote.
fn unquote(word: &str) -> Option<(String, &str)> {
    let rest = word.strip_prefix('"')?;
    let mut text = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, c)) = chars.next() {
        match c {
            '"' => return Some((text, &rest[idx + 1..])),
            '\\' => text.push(escaped(&mut chars)?),
            c => text.push(c),
        }
    }
    None
}

/// The character an escape after a backslash names, as Rust's `Debug` of a string writes it, so a
/// report's quoted text reads back as it was: `\n`, `\t`, `\r`, `\0`, `\u{..}`, or the next
/// character as it is.
fn escaped(chars: &mut impl Iterator<Item = (usize, char)>) -> Option<char> {
    Some(match chars.next()?.1 {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        'u' => {
            if chars.next()?.1 != '{' {
                return None;
            }
            let mut code = 0_u32;
            loop {
                match chars.next()?.1 {
                    '}' => break char::from_u32(code)?,
                    digit => code = code.checked_mul(16)? + digit.to_digit(16)?,
                }
            }
        }
        c => c,
    })
}

fn number(word: &str) -> Option<f32> {
    word.parse::<f32>().ok().filter(|value| value.is_finite())
}

fn pair(word: &str) -> Option<Vec2> {
    let (x, y) = word.split_once(',')?;
    Some(Vec2::new(number(x)?, number(y)?))
}

fn locator(word: &str) -> Option<Locator> {
    let (base, offset) = if let Some((text, rest)) = unquote(word) {
        let text = Locator::text(text);
        if let Some(rest) = rest.strip_prefix('#') {
            let end = rest.find('+').unwrap_or(rest.len());
            let nth = rest[..end].parse::<usize>().ok()?;
            (text.with_nth(nth), &rest[end..])
        } else {
            (text, rest)
        }
    } else {
        // `x,y` with an optional `+dx,dy`: the offset starts at the `+` after the comma.
        let comma = word.find(',')?;
        let end = word[comma..].find('+').map_or(word.len(), |at| comma + at);
        (Locator::point(pair(&word[..end])?), &word[end..])
    };
    if offset.is_empty() {
        return Some(base);
    }
    let by = pair(offset.strip_prefix('+')?)?;
    Some(base.with_offset(by))
}

#[cfg(test)]
mod tests;
