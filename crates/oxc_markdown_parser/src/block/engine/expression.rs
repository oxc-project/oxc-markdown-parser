//! Flow MDX expressions (`{…}` alone on its lines) in the line loop.

use crate::block::cursor::Cursor;
use crate::block::ir::Ir;
use crate::block::scan;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::pos::Span;
use crate::syntax::js::Lexer;

use super::{Engine, Tag, next_line_start};

/// Columns of indent a continuation line of an expression gives up, on top of its container prefixes
/// (micromark-factory-mdx-expression's `indentSize`).
pub const EXPRESSION_INDENT: usize = 2;

impl<'s> Engine<'s> {
    /// Reads the expression starting at `cur` (at the `{`), blank lines and block starts included.
    /// `None` when something follows its `}`, a paragraph then, whose text may still hold it.
    /// The lines read so far are that paragraph's even where one looks like a list item, a blockquote
    /// or a footnote definition: micromark opens none while it is in a flow construct.
    ///
    /// Every line must have the container prefixes: a lazy one is an error, as is the end of the container.
    /// micromark reports either right here, where the text could never hold the expression.
    /// The first error ends the search for expressions: consumers stop at one,
    /// and an unclosed `{` per line would make each scan to the end of the document.
    /// Known ceiling: nested expressions that each open on a line of their own and have text after their `}`
    /// are read once per level (8,000 levels take half a second); a cache of where each `}` leads would end that.
    /// So is one line of unclosed regular expressions (`/[/[/[…`), once per `/`.
    pub(super) fn expression_scan(&mut self, mut cur: Cursor<'s>, content_end: u32) -> Option<Tag> {
        if !self.diagnostics.is_empty() {
            return None;
        }
        let start = cur.offset();
        cur.bump(1);
        let mut lexer = Lexer::new();
        let mut pieces = Vec::new();
        let mut line_end = content_end;
        loop {
            let tail = cur.tail();
            if let Some(close) = lexer.line(tail) {
                if !scan::is_blank(&tail[close + 1..]) {
                    if line_end != content_end {
                        self.no_container_to = line_end;
                    }
                    return None;
                }
                let end = Span::at(cur.offset(), 0..close).end;
                pieces.push(cur.segment(end));
                let block = Ir::MdxExpression { pieces, span: Span::new(start, end + 1) };
                return Some(Tag { block, last_line_end: line_end });
            }
            pieces.push(cur.segment(line_end));
            let next = next_line_start(self.source, line_end).and_then(|at| self.prefixed_line(at));
            let Some((next, next_end)) = next else {
                let span = Span::new(start, start + 1);
                self.diagnostics.push(Diagnostic::new(DiagnosticKind::UnclosedExpression, span));
                return None;
            };
            (cur, line_end) = (next, next_end);
            cur.skip_indent_up_to(EXPRESSION_INDENT);
        }
    }
}
