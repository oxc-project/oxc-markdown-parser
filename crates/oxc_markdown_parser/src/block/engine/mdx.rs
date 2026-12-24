//! Flow MDX in the line loop: JSX tags and expressions, alone on their lines, and ESM.

use crate::block::ir::Ir;
use crate::cursor::Cursor;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::input::IrSeg;
use crate::mdx::{Run, RunStep, js::Lexer};
use crate::pos::Span;

use super::{Engine, Tag};

impl<'s> Engine<'s> {
    /// Reads the tags and expressions starting at `cur`, blank lines and block starts in them included.
    /// `None` when something else is on their last line, a paragraph then, whose text may still hold them.
    /// The lines read so far are that paragraph's even where one looks like a list item, a blockquote
    /// or a footnote definition: micromark opens none while it is in a flow construct.
    ///
    /// Every line must have the container prefixes: a lazy one is an error, as is the end of the container.
    /// micromark reports either right here, where the text could never hold the construct.
    /// The first error ends the search for MDX: consumers stop at one,
    /// and an unclosed `{` per line would make each scan to the end of the document.
    /// Known ceiling, as micromark's: when text follows, the paragraph's other lines are tried too, each to its end.
    /// So thousands of lines that each start with a `{` or `<`, all in one construct (nested, or in one comment),
    /// take quadratic time (8,000 of them half a second).
    /// So is one line of unclosed regular expressions (`/[/[/[…`), once per `/`.
    pub(super) fn mdx_scan(&mut self, mut cur: Cursor<'s>, content_end: u32) -> Option<Tag> {
        if !self.diagnostics.is_empty() {
            return None;
        }
        let start = cur.offset();
        let mut line_end = content_end;
        let mut run = Run::default();
        // The first byte of what is open at the end of a line
        let mut opened = Span::empty(start);
        let mut segments = Vec::new();
        // The lines as `Input` joins them
        let mut joined = 0;
        loop {
            let seg = cur.segment(line_end);
            segments.push(IrSeg { seg, lazy: false });
            let base = joined + usize::from(seg.padding);
            let line = seg.span.slice(self.source);
            let error = match run.line(&self.constructs, line, base) {
                RunStep::Done(end) => {
                    let span = Span::new(start, Span::at(seg.span.start, 0..end).end);
                    let block = Ir::MdxRun { items: run.items, segments, span };
                    return Some(Tag { block, last_line_end: line_end });
                }
                RunStep::Text => {
                    if line_end != content_end {
                        self.no_container_to = line_end;
                    }
                    return None;
                }
                RunStep::Error(r) => {
                    Diagnostic::new(DiagnosticKind::InvalidJsxTag, Span::at(seg.span.start, r))
                }
                RunStep::More { kind, opened: at } => {
                    if let Some(at) = at {
                        opened = Span::at(seg.span.start, at..at + 1);
                    }
                    if let Some(next) = self.next_prefixed_line(line_end) {
                        joined = base + line.len() + 1;
                        (cur, line_end) = next;
                        continue;
                    }
                    Diagnostic::new(kind, opened)
                }
            };
            self.diagnostics.push(error);
            return None;
        }
    }

    /// Opens the ESM block starting at `cur`:
    /// up to the first blank line its code can end before, or the end of the container.
    /// The ceiling of [`Self::mdx_scan`] for regular expressions is this one's too.
    pub(super) fn open_esm(&mut self, mut cur: Cursor<'s>, mut line_end: u32) {
        let start = cur.offset();
        // End of the last line that is not blank: incomplete code can have blank lines after it
        let mut end = line_end;
        let mut lexer = Lexer::module();
        let mut invalid = false;
        loop {
            // A `}` that closes nothing: no JavaScript, whatever follows
            invalid = invalid || lexer.line(cur.tail()).is_some();
            let Some(next) = self.next_prefixed_line(line_end) else { break };
            (cur, line_end) = next;
            if !cur.is_blank() {
                end = line_end;
            } else if invalid || lexer.is_complete() {
                break;
            }
        }
        self.open_tag(Tag {
            block: Ir::MdxEsm { span: Span::new(start, end) },
            last_line_end: end,
        });
    }
}
