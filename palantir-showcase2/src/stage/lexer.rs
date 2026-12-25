//! As much of Rust's lexing as cutting a function out of its file and marking its fields takes.

use std::ops::Range;

use crate::stage::listing::Role;

/// The words a listing shows quieter than the names between them.
const KEYWORDS: [&str; 13] = [
    "as", "const", "else", "false", "for", "if", "in", "let", "match", "move", "mut", "return",
    "true",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Word,
    Comment,
    /// A string, a `char`, a lifetime or a number.
    Literal,
    /// One space or one mark.
    Mark,
}

#[derive(Clone, Debug)]
struct Lexeme {
    span: Range<usize>,
    kind: Kind,
}

#[derive(Debug)]
struct Lexer<'a> {
    text: &'a str,
    at: usize,
}

impl Iterator for Lexer<'_> {
    type Item = Lexeme;

    fn next(&mut self) -> Option<Lexeme> {
        let rest = &self.text[self.at..];
        let first = rest.chars().next()?;
        let (kind, len) = if rest.starts_with("//") {
            (Kind::Comment, rest.find('\n').unwrap_or(rest.len()))
        } else if rest.starts_with("/*") {
            (Kind::Comment, block_comment(rest))
        } else if let Some(len) = raw_string(rest) {
            (Kind::Literal, len)
        } else if first == '"' {
            (Kind::Literal, quoted(rest, '"'))
        } else if first == '\'' {
            (Kind::Literal, char_or_lifetime(rest))
        } else if first.is_ascii_digit() {
            (Kind::Literal, word(rest))
        } else if is_word(first) {
            (Kind::Word, word(rest))
        } else {
            (Kind::Mark, first.len_utf8())
        };
        let span = self.at..self.at + len;
        self.at = span.end;
        Some(Lexeme { span, kind })
    }
}

fn is_word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn word(text: &str) -> usize {
    text.find(|c| !is_word(c)).unwrap_or(text.len())
}

/// The length of the literal `text` starts with, up to the `quote` that no backslash escapes.
fn quoted(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            _ if c == quote => return at + c.len_utf8(),
            _ => {}
        }
    }
    text.len()
}

/// `'x'` and `'\n'` are a `char`; a quote no other closes past one character is a lifetime's.
fn char_or_lifetime(text: &str) -> usize {
    let mut chars = text.chars().skip(1);
    if chars.next() == Some('\\') || chars.next() == Some('\'') {
        quoted(text, '\'')
    } else {
        1 + word(&text[1..])
    }
}

/// The length of the raw string `text` starts with, if it starts with one.
fn raw_string(text: &str) -> Option<usize> {
    let after = text.strip_prefix('r')?;
    let hashes = after.len() - after.trim_start_matches('#').len();
    let inside = after[hashes..].strip_prefix('"')?;
    let open = text.len() - inside.len();
    let close = inside
        .match_indices('"')
        .map(|(at, _)| at + 1)
        .find(|&at| inside[at..].starts_with(&text[1..=hashes]))
        .map_or(inside.len(), |at| at + hashes);
    Some(open + close)
}

/// The length of the block comment `text` starts with, those inside it counted.
fn block_comment(text: &str) -> usize {
    let mut depth = 0_usize;
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with("/*") {
            depth += 1;
            at += 2;
        } else if rest.starts_with("*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    text.len()
}

/// Where the body of `function` lies in `text`, its braces left out.
pub(super) fn body(text: &str, function: &str) -> Option<Range<usize>> {
    let mut lexemes = Lexer { text, at: 0 }.filter(|lexeme| lexeme.kind != Kind::Comment);
    loop {
        let word = lexemes.find(|lexeme| lexeme.kind == Kind::Word)?;
        if &text[word.span] == "fn" {
            let name = lexemes.find(|lexeme| lexeme.kind == Kind::Word)?;
            if &text[name.span] == function {
                break;
            }
        }
    }
    let mut depth = 0_usize;
    let mut start = 0;
    for lexeme in lexemes.filter(|lexeme| lexeme.kind == Kind::Mark) {
        match &text[lexeme.span.clone()] {
            "{" => {
                if depth == 0 {
                    start = lexeme.span.end;
                }
                depth += 1;
            }
            "}" => {
                depth -= 1;
                if depth == 0 {
                    return Some(start..lexeme.span.start);
                }
            }
            _ => {}
        }
    }
    None
}

/// `body` in stretches of one role, in order and with no gap.
pub(super) fn roles(body: &'static str) -> Vec<(Range<usize>, Role)> {
    let mut stretches: Vec<(Range<usize>, Role)> = Vec::new();
    let mut lexer = Lexer { text: body, at: 0 };
    while let Some(Lexeme { span, kind }) = lexer.next() {
        let text = &body[span.clone()];
        let (span, role) = match kind {
            Kind::Word if text == "self" => match field(&body[span.end..]) {
                Some(field) => {
                    lexer.at = span.end + 1 + field.len();
                    (span.start..lexer.at, Role::Field(field))
                }
                None => (span, Role::Plain),
            },
            Kind::Word if KEYWORDS.contains(&text) => (span, Role::Quiet),
            Kind::Comment => (span, Role::Quiet),
            Kind::Word | Kind::Literal | Kind::Mark => (span, Role::Plain),
        };
        match stretches.last_mut() {
            Some((last, last_role)) if *last_role == Role::Plain && role == Role::Plain => {
                last.end = span.end;
            }
            _ => stretches.push((span, role)),
        }
    }
    stretches
}

/// The field `.name` that `text` starts with, and not a method.
fn field(text: &'static str) -> Option<&'static str> {
    let name = text.strip_prefix('.')?;
    let (field, after) = name.split_at(word(name));
    (!field.is_empty() && !after.starts_with('(')).then_some(field)
}
