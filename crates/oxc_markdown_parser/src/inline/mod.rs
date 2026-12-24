//! Inline phase.
//!
//! micromark-shaped single pass: special characters are scanned left to right;
//! code spans, autolinks, raw HTML, the extensions and MDX resolve immediately (they outrank everything),
//! `*`/`_` runs and brackets are only recorded;
//! a bracket close and the end of the run resolve them (`emphasis`, `link`),
//! and the flat node list becomes a tree once (`emphasis::build`).
//!
//! Positions are ranges into the joined logical text ([`Input`]);
//! every emitted span goes through its exact per-line map back to source offsets (`lower`).

mod autolink;
pub mod emphasis;
mod extension;
mod gfm_autolink;
mod html;
mod link;
mod lower;
mod mdx;
mod refmap;

pub use gfm_autolink::{LiteralKind, literal_kind};
pub use refmap::RefMap;

use std::ops::Range;

use oxc_allocator::{Allocator, ArenaVec};

use crate::ast::*;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::input::{Buffers, Input, IrSeg};
use crate::mdx::{Siblings, jsx};
use crate::options::Constructs;
use crate::syntax;
use emphasis::{Delim, Formed};
use link::Bracket;
use lower::Lower;

/// Proto-node over joined-text ranges; converted to the arena AST at the end.
pub enum PN {
    Text(Range<usize>),
    SoftBreak(usize),
    HardBreak {
        kind: HardBreakKind,
        r: Range<usize>,
    },
    Code {
        r: Range<usize>,
        content: Range<usize>,
    },
    Html {
        r: Range<usize>,
    },
    Autolink {
        r: Range<usize>,
        email: bool,
    },
    AutolinkLiteral(Range<usize>),
    FootnoteRef {
        label: Range<usize>,
        r: Range<usize>,
    },
    MathSpan(Range<usize>),
    WikiLink(Range<usize>),
    Liquid(Range<usize>),
    /// Braces included.
    MdxExpression(Range<usize>),
    MdxJsxTag(Box<jsx::Tag>),
    MdxDirectiveAttributes(Range<usize>),
    /// `len` marker characters each side: `**` / `__` is strong, `~` or `~~` strikethrough.
    Emph {
        marker: u8,
        len: u8,
        children: Vec<PN>,
        r: Range<usize>,
    },
    Link {
        image: bool,
        kind: PLinkKind,
        children: Vec<PN>,
        text: Range<usize>,
        r: Range<usize>,
    },
}

impl PN {
    fn start(&self) -> usize {
        self.range().start
    }

    fn range(&self) -> Range<usize> {
        match self {
            PN::SoftBreak(p) => *p..*p,
            PN::MdxJsxTag(tag) => tag.r.clone(),
            PN::Text(r)
            | PN::AutolinkLiteral(r)
            | PN::MathSpan(r)
            | PN::WikiLink(r)
            | PN::Liquid(r)
            | PN::MdxExpression(r)
            | PN::MdxDirectiveAttributes(r)
            | PN::HardBreak { r, .. }
            | PN::Code { r, .. }
            | PN::Html { r }
            | PN::Autolink { r, .. }
            | PN::FootnoteRef { r, .. }
            | PN::Emph { r, .. }
            | PN::Link { r, .. } => r.clone(),
        }
    }
}

pub enum PLinkKind {
    Inline { dest: Range<usize>, angle_bracketed: bool, title: Option<Range<usize>> },
    Reference { kind: ReferenceKind, label: Range<usize> },
}

/// Per-leaf buffers, cleared and reused across a document's leaves, and what accumulates over them.
pub struct Scratch {
    pub input: Buffers,
    nodes: Vec<PN>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Scratch {
    pub fn new(diagnostics: Vec<Diagnostic>) -> Self {
        Self { input: Buffers::default(), nodes: Vec::new(), diagnostics }
    }
}

/// What a text is of, where micromark tells its end differently.
#[derive(Clone, Copy)]
pub enum Leaf {
    /// A paragraph or a setext heading: whitespace after its text is still the text's.
    Paragraph,
    /// An ATX heading or a table cell: the text ends before it.
    Line,
}

pub fn inlines<'a>(
    allocator: &'a Allocator,
    source: &str,
    leaf: Leaf,
    segments: &[IrSeg],
    refs: &RefMap,
    constructs: &Constructs,
    scratch: &mut Scratch,
) -> ArenaVec<'a, Inline<'a>> {
    if segments.is_empty() {
        return ArenaVec::new_in(&allocator);
    }
    let input = Input::new(source, segments, &mut scratch.input);
    let mut tk = Tokenizer {
        t: input.text,
        line_end: 0,
        space_after: match leaf {
            Leaf::Paragraph => {
                let end = segments[segments.len() - 1].seg.span.end as usize;
                matches!(source.as_bytes().get(end), Some(b' ' | b'\t'))
            }
            Leaf::Line => false,
        },
        refs,
        constructs,
        pos: 0,
        text_start: 0,
        nodes: std::mem::take(&mut scratch.nodes),
        delims: Vec::new(),
        brackets: Vec::new(),
        formed: Vec::new(),
        first_delim_tilde: None,
        liquid_exhausted: [false; 2],
        wiki_dead: 0,
        email_start: 0,
        at_cursor: 0,
        no_error: scratch.diagnostics.is_empty(),
        error: None,
    };
    tk.next_email_start();
    tk.run();
    if let Some((kind, r)) = tk.error.take() {
        scratch.diagnostics.push(Diagnostic::new(kind, input.span(r)));
    }
    let mut lower = Lower { allocator, input: &input, diagnostics: &mut scratch.diagnostics };
    let mut out = Siblings::new(allocator, 0);
    emphasis::build(tk.nodes.drain(..), &mut tk.formed, |pn| lower.push(pn, &mut out));
    let out = out.finish(allocator, lower.diagnostics);
    scratch.nodes = tk.nodes;
    out
}

pub struct Tokenizer<'i, 'r> {
    t: &'i str,
    /// The end of the line last looked at, see [`Tokenizer::line_end`].
    line_end: usize,
    /// Whitespace followed the text, a paragraph's.
    space_after: bool,
    refs: &'r RefMap,
    constructs: &'r Constructs,
    pos: usize,
    text_start: usize,
    nodes: Vec<PN>,
    delims: Vec<Delim>,
    brackets: Vec<Bracket>,
    /// Emphasis pairs resolved but not yet built into nodes.
    formed: Vec<Formed>,
    /// Whether the first family whose construct succeeded in this run was strikethrough
    /// (any `*`/`_` run, any valid-length `~` run, flanking irrelevant);
    /// decides which family resolves first at the end of the run.
    first_delim_tilde: Option<bool>,
    /// Per closer kind (`%}` / `}}`):
    /// a liquid scan already reached the end of input without finding this closer,
    /// so every later attempt of the same kind fails too, skip the rescans (quadratic otherwise).
    liquid_exhausted: [bool; 2],
    /// Where a wiki link scan last failed:
    /// every `[[` before it fails at the same place, skip the rescans (quadratic otherwise).
    wiki_dead: usize,
    /// The next position a literal email may start at ([`gfm_autolink::next_email_start`]);
    /// `usize::MAX` when none is left.
    email_start: usize,
    /// Where the search for the next `@` resumes.
    at_cursor: usize,
    /// The document has no MDX syntax error so far; after one, MDX constructs are text
    /// (see `Engine::mdx_scan`).
    no_error: bool,
    error: Option<(DiagnosticKind, Range<usize>)>,
}

/// Bytes an arm of [`Tokenizer::run`] may act on:
/// the construct bytes, and where a `http` / `www` literal may start
/// (an email's start is a position, [`Tokenizer::email_start`]).
const fn stop_table() -> [bool; 256] {
    let mut table = [false; 256];
    let mut b = 0u8;
    while b < 0x80 {
        table[b as usize] = matches!(
            b,
            b'\n' | b'\\' | b'`' | b'$' | b'{' | b'<' | b'_' | b'*' | b'~' | b'[' | b'!' | b']'
        ) || gfm_autolink::is_start(b) && gfm_autolink::may_start(b, false);
        b += 1;
    }
    table
}
static STOP: [bool; 256] = stop_table();

impl Tokenizer<'_, '_> {
    fn run(&mut self) {
        let bytes = self.t.as_bytes();
        while self.pos < bytes.len() {
            if self.email_start < self.pos {
                self.next_email_start();
            }
            // Skip the run no arm acts on (non-ASCII included), up to where an email may start
            let limit = self.email_start.min(bytes.len());
            if self.pos < limit && !STOP[bytes[self.pos] as usize] {
                self.pos += 1;
                while self.pos < limit && !STOP[bytes[self.pos] as usize] {
                    self.pos += 1;
                }
                continue;
            }
            // A byte a new arm acts on must be added to `stop_table` too, or the skip above hides it
            match bytes[self.pos] {
                b'\n' => self.line_ending(),
                b'\\' => match bytes.get(self.pos + 1) {
                    Some(b'\n') => {
                        self.flush_text(self.pos);
                        self.nodes.push(PN::HardBreak {
                            kind: HardBreakKind::Backslash,
                            r: self.pos..self.pos + 1,
                        });
                        self.pos += 2;
                        self.skip_line_ws();
                    }
                    _ if syntax::escapes_next(bytes, self.pos) => self.pos += 2,
                    _ => self.pos += 1,
                },
                b'`' => self.backticks(),
                b'$' if self.constructs.math_text => self.math_span(),
                b'{' if self.try_liquid() => {}
                b'{' if self.constructs.mdx_expression_text && self.no_error => self.expression(),
                b'<' => {
                    let handled = self.angle();
                    if !handled {
                        self.pos += 1;
                    }
                }
                // Extensions run before core constructs in micromark,
                // so a literal email may start at `_` (atext);
                // attention only gets the run when the email attempt fails.
                b'_' if self.try_autolink_literal(b'_') => {}
                b'*' | b'_' => self.delimiter_run(),
                b'~' if self.constructs.gfm_strikethrough => self.delimiter_run(),
                c if gfm_autolink::is_start(c) => {
                    if !self.try_autolink_literal(c) {
                        // Every gate rejects an ASCII letter before the start,
                        // so no literal starts in the rest of the word:
                        // past its letters and the start byte right after them
                        let letters = bytes[self.pos..]
                            .iter()
                            .take_while(|b| b.is_ascii_alphabetic())
                            .count();
                        self.pos += letters.max(1);
                        if letters > 0
                            && bytes.get(self.pos).copied().is_some_and(gfm_autolink::is_start)
                        {
                            self.pos += 1;
                        }
                    }
                }
                // Footnote calls are extension constructs and outrank the core label start;
                // `![^…]` leaves the `!` as text.
                b'[' if self.try_footnote_call() => {}
                b'[' if self.try_wiki_link() => {}
                b'[' => self.open_bracket(false),
                b'!' if bytes.get(self.pos + 1) == Some(&b'[') => self.open_bracket(true),
                b']' => self.close_bracket(),
                _ => self.pos += 1,
            }
        }
        // Final line: trailing whitespace is stripped, never a break
        self.flush_text(self.t.trim_end_matches([' ', '\t']).len());
        self.process_emphasis_final();
    }

    /// Moves `email_start` to the first candidate at or after the current position.
    fn next_email_start(&mut self) {
        let next = if self.constructs.gfm_autolink_literal {
            gfm_autolink::next_email_start(self.t, self.at_cursor, self.pos)
        } else {
            None
        };
        (self.email_start, self.at_cursor) = next.unwrap_or((usize::MAX, self.t.len()));
    }

    /// GFM autolink literal attempt at the current byte `b`.
    /// Most bytes fail `may_start` before the previous character is decoded,
    /// the scanner's previous-character gates keep the rest O(1);
    /// literals never start inside an open bracket label.
    fn try_autolink_literal(&mut self, b: u8) -> bool {
        let try_email = self.email_start == self.pos;
        if !gfm_autolink::may_start(b, try_email)
            || !self.constructs.gfm_autolink_literal
            || !self.brackets.is_empty()
        {
            return false;
        }
        let prev = self.t[..self.pos].chars().next_back();
        let Some(end) = gfm_autolink::scan(self.t, self.pos, prev, try_email) else { return false };
        self.flush_text(self.pos);
        self.nodes.push(PN::AutolinkLiteral(self.pos..end));
        self.pos = end;
        self.text_start = end;
        true
    }

    /// A defined footnote label `[^…]` starting at `at`;
    /// returns (label range, position past the `]`).
    /// Skips all work when the document has no footnote definitions.
    pub(crate) fn footnote_label(&self, at: usize) -> Option<(Range<usize>, usize)> {
        if !self.constructs.gfm_footnote || self.refs.footnotes_is_empty() {
            return None;
        }
        let (label, end) = syntax::link_target::footnote_label(self.t, at)?;
        self.refs
            .contains_footnote(&syntax::label::normalize(&self.t[label.clone()]))
            .then_some((label, end))
    }

    /// GFM footnote call `[^label]` at the current `[`. Only defined labels match;
    /// anything else falls back to the ordinary bracket machinery.
    fn try_footnote_call(&mut self) -> bool {
        let Some((label, end)) = self.footnote_label(self.pos) else { return false };
        self.flush_text(self.pos);
        self.push_footnote_call(label, self.pos, end);
        true
    }

    /// Shared tail of the two footnote-call paths (plain `[^…]` and the failed-image fallback).
    pub(crate) fn push_footnote_call(&mut self, label: Range<usize>, at: usize, end: usize) {
        self.nodes.push(PN::FootnoteRef { label, r: at..end });
        self.pos = end;
        self.text_start = end;
    }

    fn open_bracket(&mut self, image: bool) {
        self.flush_text(self.pos);
        let width = 1 + usize::from(image);
        self.nodes.push(PN::Text(self.pos..self.pos + width));
        self.brackets.push(Bracket {
            node: self.nodes.len() - 1,
            delim_len: self.delims.len(),
            image,
            active: true,
            text_start: self.pos,
        });
        self.pos += width;
        self.text_start = self.pos;
    }

    /// Consumes leading whitespace of a (logical) line: stripped from text,
    /// but still present in the raw buffer for code spans.
    fn skip_line_ws(&mut self) {
        while matches!(self.t.as_bytes().get(self.pos), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
        self.text_start = self.pos;
    }

    pub(crate) fn flush_text(&mut self, upto: usize) {
        if self.text_start < upto {
            self.nodes.push(PN::Text(self.text_start..upto));
        }
        self.text_start = upto.max(self.text_start);
    }

    fn line_ending(&mut self) {
        let p = self.pos;
        let run = &self.t[self.text_start..p];
        let trimmed = run.trim_end_matches([' ', '\t']);
        let trail = run.len() - trimmed.len();
        self.flush_text(p - trail);
        // A hard break needs a trailing run of two-plus spaces;
        // a tab in the run demotes it to stripped whitespace (micromark behavior).
        if trail >= 2 && run.as_bytes()[run.len() - trail..].iter().all(|&b| b == b' ') {
            self.nodes.push(PN::HardBreak { kind: HardBreakKind::Spaces, r: p - trail..p });
        } else {
            self.nodes.push(PN::SoftBreak(p));
        }
        self.pos = p + 1;
        self.skip_line_ws();
    }

    fn backticks(&mut self) {
        let start = self.pos;
        let n = syntax::run_len(&self.t.as_bytes()[start..], b'`');
        let Some(close) = matching_run(self.t.as_bytes(), start + n, b'`', n) else {
            self.pos = start + n;
            return;
        };
        let mut content = start + n..close;
        let c = &self.t[content.clone()];
        if c.len() >= 2
            && c.starts_with([' ', '\n'])
            && c.ends_with([' ', '\n'])
            && !c.bytes().all(|b| b == b' ' || b == b'\n')
        {
            content = content.start + 1..content.end - 1;
        }
        self.flush_text(start);
        self.nodes.push(PN::Code { r: start..close + n, content });
        self.pos = close + n;
        self.text_start = self.pos;
    }

    /// `<`: an MDX tag, or autolink, then raw HTML.
    fn angle(&mut self) -> bool {
        if self.constructs.mdx_jsx_text && self.no_error {
            return self.tag();
        }
        if self.constructs.autolink
            && let Some((end, email)) = autolink::scan(self.t, self.pos)
        {
            self.flush_text(self.pos);
            self.nodes.push(PN::Autolink { r: self.pos..end, email });
            self.pos = end;
            self.text_start = end;
            return true;
        }
        if self.constructs.html_text
            && let Some(end) = html::scan(self.t, self.pos)
        {
            self.flush_text(self.pos);
            self.nodes.push(PN::Html { r: self.pos..end });
            self.pos = end;
            self.text_start = end;
            return true;
        }
        false
    }
}

/// Start of the first run of exactly `n` `marker` bytes at or after `from`
/// (code spans and math share this closing-run rule).
pub fn matching_run(bytes: &[u8], from: usize, marker: u8, n: usize) -> Option<usize> {
    let mut j = from;
    loop {
        let at = j + bytes[j..].iter().position(|&b| b == marker)?;
        let m = syntax::run_len(&bytes[at..], marker);
        if m == n {
            return Some(at);
        }
        j = at + m;
    }
}
