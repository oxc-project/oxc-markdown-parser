//! The extension text constructs that resolve immediately, like code spans:
//! math (`$`), wiki links (`[[…]]`), liquid (`{% %}` / `{{ }}`),
//! MDX expressions (`{ }`) and JSX tags.

use std::ops::Range;

use crate::diagnostic::DiagnosticKind;
use crate::syntax;
use crate::syntax::js::Lexer;
use crate::syntax::jsx::{Scanner, Step};

use super::{PN, Tokenizer, matching_run};

impl Tokenizer<'_, '_> {
    /// `$$ … $$` math (micromark-extension-math; `$ … $` too with `math_text_single_dollar`):
    /// the opening run is maximal, the closing run must match it exactly,
    /// content may span line endings but not the end of input.
    /// Resolves immediately, like code spans, failed attempt consumes the whole run
    /// (mid-run `$`s can never open, matching micromark's previous-character gate).
    pub(super) fn math_span(&mut self) {
        let start = self.pos;
        let n = syntax::run_len(&self.t.as_bytes()[start..], b'$');
        let min = if self.constructs.math_text_single_dollar { 1 } else { 2 };
        let close =
            if n < min { None } else { matching_run(self.t.as_bytes(), start + n, b'$', n) };
        let Some(close) = close else {
            self.pos = start + n;
            return;
        };
        self.flush_text(start);
        self.nodes.push(PN::MathSpan(start..close + n));
        self.pos = close + n;
        self.text_start = self.pos;
    }

    /// `[[target]]` (alias-less braindb grammar): no line endings inside,
    /// the target needs at least one non-whitespace byte,
    /// and the first `]` must start the closing `]]`, anything else fails the construct.
    pub(super) fn try_wiki_link(&mut self) -> bool {
        if !self.constructs.wiki_link {
            return false;
        }
        let bytes = self.t.as_bytes();
        let start = self.pos;
        if bytes.get(start + 1) != Some(&b'[') || start + 2 < self.wiki_dead {
            return false;
        }
        let mut i = start + 2;
        let mut data = false;
        loop {
            match bytes.get(i) {
                None | Some(b'\n') => {
                    self.wiki_dead = i;
                    return false;
                }
                Some(b']') => {
                    if !(data && bytes.get(i + 1) == Some(&b']')) {
                        self.wiki_dead = i;
                        return false;
                    }
                    self.flush_text(start);
                    self.nodes.push(PN::WikiLink(start..i + 2));
                    self.pos = i + 2;
                    self.text_start = self.pos;
                    return true;
                }
                Some(&b) => {
                    data |= !matches!(b, b' ' | b'\t');
                    i += 1;
                }
            }
        }
    }

    /// `{% … %}` / `{{ … }}` in text:
    /// the closer is the first occurrence of the matching two-byte sequence (no nesting),
    /// may span line endings, fails at the end of input.
    pub(super) fn try_liquid(&mut self) -> bool {
        if !self.constructs.liquid {
            return false;
        }
        let start = self.pos;
        let Some(closer) = syntax::liquid::open(&self.t[start..]) else { return false };
        let exhausted = &mut self.liquid_exhausted[usize::from(closer == b'}')];
        if *exhausted {
            return false;
        }
        let Some(after) = syntax::liquid::close(&self.t[start + 2..], closer) else {
            // No closer of this kind exists from here on; every later attempt fails too
            *exhausted = true;
            return false;
        };
        let end = start + 2 + after;
        self.flush_text(start);
        self.nodes.push(PN::Liquid(start..end));
        self.pos = end;
        self.text_start = self.pos;
        true
    }

    /// `{ … }` in MDX, over as many lines as the JavaScript in it takes (lazy ones too);
    /// unclosed, it is an error. A directive's attributes are none.
    pub(super) fn expression(&mut self) {
        let start = self.pos;
        let attributes = syntax::directive::attributes(self.t, start).filter(|&(marker, _)| {
            // The directive's marker must be text, not in a code span or the like
            let node = self.nodes.iter().rev().find(|node| node.start() <= marker);
            node.is_none_or(|node| matches!(node, PN::Text(_)) || node.range().end <= marker)
        });
        let (node, end) = if let Some((_, end)) = attributes {
            (PN::DirectiveAttributes(start..end), end)
        } else {
            let mut lexer = Lexer::new();
            let close =
                self.each_line(start + 1, |line, base| lexer.line(line).map(|close| base + close));
            let Some(close) = close else {
                self.mdx_error(DiagnosticKind::UnclosedExpression, start..start + 1);
                self.pos += 1;
                return;
            };
            (PN::Expression(start..close + 1), close + 1)
        };
        self.flush_text(start);
        self.nodes.push(node);
        self.pos = end;
        self.text_start = end;
    }

    /// A JSX tag in MDX, over as many lines as it takes; a `<` before a space is text, any other no tag is an error.
    pub(super) fn tag(&mut self) -> bool {
        let start = self.pos;
        // The end of the text is not that of a line, which would make it text
        if start + 1 == self.t.len() && !self.space_after {
            self.mdx_error(DiagnosticKind::InvalidJsxTag, start..start + 1);
            return false;
        }
        let mut scanner = Scanner::new(start);
        let end = self.each_line(start + 1, |line, base| match scanner.line(line, base) {
            Step::More => None,
            step => Some((step, base)),
        });
        match end {
            Some((Step::Done(len), base)) => {
                self.flush_text(start);
                self.nodes.push(PN::Tag(Box::new(scanner.finish())));
                self.pos = base + len;
                self.text_start = self.pos;
                return true;
            }
            Some((Step::Error { at, len }, base)) => {
                self.mdx_error(DiagnosticKind::InvalidJsxTag, base + at..base + at + len);
            }
            Some((Step::Text, _)) => {}
            None | Some((Step::More, _)) => {
                self.mdx_error(DiagnosticKind::InvalidJsxTag, start..start + 1);
            }
        }
        false
    }

    /// What `f` finds first in what is left of the line at `from`, then in each line after it.
    /// It gets a line and its position.
    fn each_line<T>(
        &mut self,
        mut from: usize,
        mut f: impl FnMut(&str, usize) -> Option<T>,
    ) -> Option<T> {
        while from <= self.t.len() {
            let end = self.line_end(from);
            if let Some(found) = f(&self.t[from..end], from) {
                return Some(found);
            }
            from = end + 1;
        }
        None
    }

    /// The end of the line at `at`. Positions only grow, so it is searched for once per line.
    fn line_end(&mut self, at: usize) -> usize {
        if self.line_end < at {
            let rest = &self.t.as_bytes()[at..];
            self.line_end = at + memchr::memchr(b'\n', rest).unwrap_or(rest.len());
        }
        self.line_end
    }

    fn mdx_error(&mut self, kind: DiagnosticKind, r: Range<usize>) {
        self.error = Some((kind, r));
        self.no_error = false;
    }
}
