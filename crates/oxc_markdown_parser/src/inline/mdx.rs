//! MDX's expressions (`{ }`) and JSX tags in text.

use std::ops::Range;

use crate::diagnostic::DiagnosticKind;
use crate::mdx::directive;
use crate::mdx::js::Lexer;
use crate::mdx::jsx::{Scanner, Step};

use super::{PN, Tokenizer};

impl Tokenizer<'_, '_> {
    /// `{ … }` in MDX, over as many lines as the JavaScript in it takes (lazy ones too);
    /// unclosed, it is an error. A directive's attributes are none.
    pub(super) fn expression(&mut self) {
        let start = self.pos;
        let attributes = directive::attributes(self.t, start).filter(|&(marker, _)| {
            // The directive's marker must be text, not in a code span or the like
            let node = self.nodes.iter().rev().find(|node| node.start() <= marker);
            node.is_none_or(|node| matches!(node, PN::Text(_)) || node.range().end <= marker)
        });
        let (node, end) = if let Some((_, end)) = attributes {
            (PN::MdxDirectiveAttributes(start..end), end)
        } else {
            let mut lexer = Lexer::new();
            let close =
                self.each_line(start + 1, |line, base| lexer.line(line).map(|close| base + close));
            let Some(close) = close else {
                self.mdx_error(DiagnosticKind::UnclosedExpression, start..start + 1);
                self.pos += 1;
                return;
            };
            (PN::MdxExpression(start..close + 1), close + 1)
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
                self.nodes.push(PN::MdxJsxTag(Box::new(scanner.finish())));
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
