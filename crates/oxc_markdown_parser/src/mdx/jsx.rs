//! The tag grammar of MDX's JSX: micromark-extension-mdx-jsx's, which is not JavaScript's
//! (no comments between tokens, no element as an attribute's value, `a.b-c` is a name, `{a, b}` a value).
//!
//! Like [`js`](super::js), it reads a line at a time.
//! Positions are the caller's: each line comes with that of its first byte.

use std::ops::Range;

use crate::syntax::unicode::is_whitespace;

use super::js::Lexer;

/// A tag, opening or closing.
#[derive(Debug)]
pub struct Tag {
    pub r: Range<usize>,
    pub closing: bool,
    pub self_closing: bool,
    /// Whitespace in it is not the name's (`a . b`); empty for a fragment.
    pub name: Range<usize>,
    pub attributes: Vec<Attribute>,
}

#[derive(Debug)]
pub enum Attribute {
    /// The name is as a tag's.
    Named { name: Range<usize>, value: Option<Value>, r: Range<usize> },
    /// Braces included.
    Spread(Range<usize>),
}

#[derive(Debug)]
pub enum Value {
    /// Quotes included.
    String(Range<usize>),
    /// Braces included.
    Expression(Range<usize>),
}

/// What a line did to a [`Scanner`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The tag ends in it, at this byte.
    Done(usize),
    /// The tag goes on.
    More,
    /// A space or the line's end is right after the `<`: no tag, but text.
    Text,
    /// This character cannot be there.
    Error { at: usize, len: usize },
}

#[derive(Debug)]
pub struct Scanner {
    tag: Tag,
    state: State,
}

/// What was read last, by what can follow. Whitespace can, anywhere but after the `<`.
#[derive(Debug)]
enum State {
    /// The `<`, right before.
    Start,
    /// The `<`, maybe with whitespace after it that is no space or line ending.
    Opening,
    /// `</`.
    Closing,
    /// A name so far. `separator`: the `.` or `:` in it.
    Name { separator: Option<char> },
    /// A `.` or `:` in a name.
    NameSeparator { separator: char },
    /// A whole attribute.
    Attribute,
    /// An attribute's name so far. `local`: past its `:`.
    AttributeName { local: bool },
    /// The `:` in an attribute's name.
    AttributeSeparator,
    /// `=`.
    Initializer,
    /// Part of a string.
    String { quote: u8, start: usize },
    /// Part of an expression. `spread`: an attribute itself, not one's value.
    Expression { lexer: Lexer, start: usize, spread: bool },
    /// The `/` of `/>`.
    SelfClosing,
}

impl Scanner {
    /// A tag whose `<` is at `start`; its lines start past that.
    pub fn new(start: usize) -> Self {
        let tag = Tag {
            r: start..start,
            closing: false,
            self_closing: false,
            name: start..start,
            attributes: Vec::new(),
        };
        Self { tag, state: State::Start }
    }

    /// The tag, after [`Step::Done`].
    pub fn finish(self) -> Tag {
        self.tag
    }

    /// Reads `line` (without its line ending), whose first byte is at `base`.
    pub fn line(&mut self, line: &str, base: usize) -> Step {
        if matches!(self.state, State::Start) {
            if matches!(line.bytes().next(), None | Some(b' ' | b'\t')) {
                return Step::Text;
            }
            self.state = State::Opening;
        }
        let mut i = 0;
        loop {
            match &mut self.state {
                State::String { quote, start } => {
                    let Some(at) = memchr::memchr(*quote, &line.as_bytes()[i..]) else {
                        return Step::More;
                    };
                    i += at + 1;
                    let value = Value::String(*start..base + i);
                    self.end_value(value);
                    continue;
                }
                State::Expression { lexer, start, spread } => {
                    let Some(at) = lexer.line(&line[i..]) else { return Step::More };
                    i += at + 1;
                    let r = *start..base + i;
                    if *spread {
                        self.tag.attributes.push(Attribute::Spread(r));
                        self.state = State::Attribute;
                    } else {
                        self.end_value(Value::Expression(r));
                    }
                    continue;
                }
                _ => {}
            }
            let rest = line[i..].trim_start_matches(is_whitespace);
            i = line.len() - rest.len();
            let Some(c) = rest.chars().next() else { return Step::More };
            let name = if is_name_start(c) {
                rest.find(|c| !is_name_part(c)).unwrap_or(rest.len())
            } else {
                0
            };
            let token = base + i..base + i + name.max(1);
            match self.token(c, name > 0, token) {
                Some(true) => return Step::Done(i + 1),
                Some(false) => i += name.max(1),
                None => return Step::Error { at: i, len: c.len_utf8() },
            }
        }
    }

    /// Takes a name (`name`) or the single character `c`, at `at`: `true` when it ends the tag,
    /// `None` when it cannot be there.
    fn token(&mut self, c: char, name: bool, at: Range<usize>) -> Option<bool> {
        self.state = match (&self.state, c) {
            (State::Opening, '/') => {
                self.tag.closing = true;
                State::Closing
            }
            (State::Opening | State::Closing, _) if name => {
                self.tag.name = at;
                State::Name { separator: None }
            }
            (State::NameSeparator { separator }, _) if name => {
                let separator = Some(*separator);
                self.tag.name.end = at.end;
                State::Name { separator }
            }
            (State::Name { separator: None | Some('.') }, '.')
            | (State::Name { separator: None }, ':') => {
                self.tag.name.end = at.end;
                State::NameSeparator { separator: c }
            }
            (State::AttributeSeparator, _) if name => {
                self.extend_attribute(at);
                State::AttributeName { local: true }
            }
            (State::AttributeName { local: false }, ':') => {
                self.extend_attribute(at);
                State::AttributeSeparator
            }
            (State::AttributeName { .. }, '=') => State::Initializer,
            (State::Initializer, '"' | '\'') => {
                State::String { quote: if c == '"' { b'"' } else { b'\'' }, start: at.start }
            }
            (State::Initializer, '{') => {
                State::Expression { lexer: Lexer::new(), start: at.start, spread: false }
            }
            (
                State::Opening
                | State::Closing
                | State::Name { .. }
                | State::Attribute
                | State::AttributeName { .. }
                | State::SelfClosing,
                '>',
            ) => {
                self.tag.r.end = at.end;
                return Some(true);
            }
            // Nothing else in a closing tag
            _ if self.tag.closing => return None,
            (State::Name { .. } | State::Attribute | State::AttributeName { .. }, _) => match c {
                '/' => {
                    self.tag.self_closing = true;
                    State::SelfClosing
                }
                '{' => State::Expression { lexer: Lexer::new(), start: at.start, spread: true },
                _ if name => {
                    let name = at.clone();
                    self.tag.attributes.push(Attribute::Named { name, value: None, r: at });
                    State::AttributeName { local: false }
                }
                _ => return None,
            },
            _ => return None,
        };
        Some(false)
    }

    fn extend_attribute(&mut self, at: Range<usize>) {
        if let Some(Attribute::Named { name, r, .. }) = self.tag.attributes.last_mut() {
            r.end = at.end;
            name.end = at.end;
        }
    }

    fn end_value(&mut self, new: Value) {
        if let Some(Attribute::Named { value, r, .. }) = self.tag.attributes.last_mut() {
            let (Value::String(at) | Value::Expression(at)) = &new;
            r.end = at.end;
            *value = Some(new);
        }
        self.state = State::Attribute;
    }
}

/// An identifier's start. MDX asks for Unicode's `ID_Start`;
/// this takes any non-ASCII character but whitespace, for a table less.
fn is_name_start(c: char) -> bool {
    if c.is_ascii() { c.is_ascii_alphabetic() || matches!(c, '$' | '_') } else { !is_whitespace(c) }
}

/// An identifier's part, or JSX's `-`.
fn is_name_part(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-'
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tag at the start of `text`, or where the scan stopped.
    fn scan(text: &str) -> Result<Tag, Step> {
        let mut scanner = Scanner::new(0);
        let mut base = 1;
        for line in text[1..].split('\n') {
            match scanner.line(line, base) {
                Step::Done(end) => {
                    let tag = scanner.finish();
                    assert_eq!(tag.r, 0..base + end);
                    return Ok(tag);
                }
                Step::More => base += line.len() + 1,
                Step::Error { at, len } => return Err(Step::Error { at: base + at, len }),
                step @ Step::Text => return Err(step),
            }
        }
        Err(Step::More)
    }

    /// The tag's name and attributes.
    fn parts(text: &str) -> String {
        let tag = scan(text).unwrap();
        let mut out = vec![text[tag.name.clone()].to_string()];
        for attribute in &tag.attributes {
            out.push(match attribute {
                Attribute::Spread(r) => text[r.clone()].to_string(),
                Attribute::Named { name, value, r } => {
                    let value = match value {
                        Some(Value::String(r) | Value::Expression(r)) => &text[r.clone()],
                        None => "",
                    };
                    assert!(text[r.clone()].ends_with(value));
                    format!("{}={value}", &text[name.clone()])
                }
            });
        }
        out.join(" ")
    }

    #[test]
    fn tags() {
        for (text, expected) in [
            ("<a>", "a"),
            ("<>", ""),
            ("</>", ""),
            ("</ a\n>", "a"),
            ("<a.b-c.d/>", "a.b-c.d"),
            ("<a . b/ >", "a . b"),
            ("<a:b c:d e>", "a:b c:d= e="),
            ("<日本 é='1'>", "日本 é='1'"),
            ("<a·b ℘>", "a·b ℘="),
            ("<\u{a0}\n a>", "a"),
            ("<a b='>\n' c = {'}'}d{...e}/>", "a b='>\n' c={'}'} d= {...e}"),
            ("<a b={`\n}`}\nc>", "a b={`\n}`} c="),
        ] {
            assert_eq!(parts(text), expected, "{text:?}");
        }
    }

    #[test]
    fn stops() {
        for (text, step) in [
            ("< a>", Step::Text),
            ("<\na>", Step::Text),
            ("<", Step::Text),
            ("<a", Step::More),
            ("<a b='", Step::More),
            ("<a b={", Step::More),
            ("<1", Step::Error { at: 1, len: 1 }),
            ("<!--", Step::Error { at: 1, len: 1 }),
            ("<a@b>", Step::Error { at: 2, len: 1 }),
            ("<http://a>", Step::Error { at: 6, len: 1 }),
            ("<a:b.c>", Step::Error { at: 4, len: 1 }),
            ("<a.b:c>", Step::Error { at: 4, len: 1 }),
            ("<a. >", Step::Error { at: 4, len: 1 }),
            ("<a b=c>", Step::Error { at: 5, len: 1 }),
            ("<a b=<c/>>", Step::Error { at: 5, len: 1 }),
            ("<a b:c:d>", Step::Error { at: 6, len: 1 }),
            ("<a / b>", Step::Error { at: 5, len: 1 }),
            ("</a b>", Step::Error { at: 4, len: 1 }),
            ("</a/>", Step::Error { at: 3, len: 1 }),
            ("<a /* b */>", Step::Error { at: 4, len: 1 }),
        ] {
            assert_eq!(scan(text).unwrap_err(), step, "{text:?}");
        }
    }
}
