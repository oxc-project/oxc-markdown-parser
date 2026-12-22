//! Flow MDX in the line loop: JSX tags and expressions, alone on their lines.

use crate::block::cursor::Cursor;
use crate::block::ir::{Ir, IrSeg};
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::mdx::Item;
use crate::options::Constructs;
use crate::pos::Span;
use crate::syntax::js::Lexer;
use crate::syntax::jsx::{Scanner, Step};
use crate::syntax::skip_ws;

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
                    let block = Ir::Mdx { items: run.items, segments, span };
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

/// Tags and expressions (no two in a row) with only spaces and tabs between them, read a line at a time.
#[derive(Default)]
pub struct Run {
    items: Vec<Item>,
    open: Option<Open>,
}

enum Open {
    Tag(Scanner),
    Expression { lexer: Lexer, start: usize },
}

pub enum RunStep {
    /// The line ends after a whole one: it, at this byte, is the last.
    Done(usize),
    /// One goes on. `opened`: the byte it does at, when it is this line's. `kind`: the error when no line follows.
    More { kind: DiagnosticKind, opened: Option<usize> },
    /// Something else is on the line.
    Text,
    /// These bytes cannot be in a tag.
    Error(std::ops::Range<usize>),
}

impl Run {
    /// Reads `line`, whose first byte is at `base` in the lines joined so far.
    pub fn line(&mut self, constructs: &Constructs, line: &str, base: usize) -> RunStep {
        let mut i = 0;
        let mut opened = None;
        loop {
            match self.open.take() {
                Some(Open::Tag(mut scanner)) => match scanner.line(&line[i..], base + i) {
                    Step::Done(len) => {
                        i += len;
                        self.items.push(Item::Tag(scanner.finish()));
                    }
                    Step::More => {
                        self.open = Some(Open::Tag(scanner));
                        return RunStep::More { kind: DiagnosticKind::InvalidJsxTag, opened };
                    }
                    Step::Text => return RunStep::Text,
                    Step::Error { at, len } => return RunStep::Error(i + at..i + at + len),
                },
                Some(Open::Expression { mut lexer, start }) => {
                    let Some(close) = lexer.line(&line[i..]) else {
                        self.open = Some(Open::Expression { lexer, start });
                        return RunStep::More { kind: DiagnosticKind::UnclosedExpression, opened };
                    };
                    i += close + 1;
                    self.items.push(Item::Expression(start..base + i));
                }
                None => {}
            }
            let end = i;
            i = skip_ws(line.as_bytes(), i, 0);
            self.open = match line.as_bytes().get(i) {
                None => return RunStep::Done(end),
                Some(b'<') if constructs.mdx_jsx_flow => Some(Open::Tag(Scanner::new(base + i))),
                // micromark takes a tag right after an expression, not another expression
                Some(b'{')
                    if constructs.mdx_expression_flow
                        && !matches!(self.items.last(), Some(Item::Expression(_))) =>
                {
                    Some(Open::Expression { lexer: Lexer::new(), start: base + i })
                }
                Some(_) => return RunStep::Text,
            };
            opened = Some(i);
            i += 1;
        }
    }
}
