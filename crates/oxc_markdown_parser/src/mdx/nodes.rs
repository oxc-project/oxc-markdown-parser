//! MDX nodes from what the block and the inline phase scanned.
//!
//! Both phases find tags one by one, as micromark does;
//! [`Siblings`] makes elements of them, once a parent's children are known.

use std::ops::Range;

use oxc_allocator::{Allocator, ArenaBox, ArenaVec};

use crate::ast::*;
use crate::cursor::Cursor;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::input::Input;
use crate::pos::{Segment, Span};
use crate::syntax::unicode::is_whitespace;

use super::js::Lexer;
use super::jsx;

/// A tag or an expression, in positions of the [`Input`] it was scanned from.
pub enum Item {
    Tag(jsx::Tag),
    /// Braces included.
    Expression(Range<usize>),
}

/// `pieces` without the one-byte delimiters around them, a continuation line also without what `strip` takes off.
fn inner(pieces: &[Segment], strip: impl Fn(Segment) -> Segment) -> impl Iterator<Item = Segment> {
    pieces.iter().enumerate().map(move |(i, &(mut piece))| {
        piece.span.end -= u32::from(i + 1 == pieces.len());
        if i == 0 {
            piece.span.start += 1;
            return piece;
        }
        strip(piece)
    })
}

/// An expression's continuation line past the indent MDX takes off.
/// What is left of a tab there is in mdast's `value`, but not in what acorn reads (micromark-util-events-to-acorn).
fn strip_indent(source: &str, piece: Segment) -> Segment {
    let mut cur = Cursor::resume(source, piece);
    // micromark-factory-mdx-expression's `indentSize`
    cur.skip_indent_up_to(2);
    Segment::new(Span::new(cur.offset(), piece.span.end), 0)
}

impl MdxExpression<'_> {
    /// The code between the braces as MDX hands it to JavaScript, one segment for each of `pieces`:
    /// a continuation line has lost up to 2 columns of indent, or the whole tab they end in
    /// (inside a template literal too).
    pub fn code_pieces(&self, source: &str) -> impl Iterator<Item = Segment> {
        inner(&self.pieces, move |piece| strip_indent(source, piece))
    }

    /// For each of `pieces`, the line past the indent MDX takes off, if it starts inside a string or a template literal.
    ///
    /// There, whitespace is part of a value, at the end of the line before it too.
    /// To keep the value in another place, print the container's prefix, 2 spaces (MDX takes them off again) and this;
    /// `pieces` will not do, a tab may be another width there.
    /// Any other line can be indented at will.
    pub fn literal_lines(&self, source: &str) -> Vec<Option<Span>> {
        let mut lines = vec![None; self.pieces.len()];
        self.find_literals(source, &self.pieces, &mut lines);
        lines
    }

    /// `pieces`: the lines to report, from the one the expression opens on, which can be a tag's.
    fn find_literals(&self, source: &str, pieces: &[Segment], lines: &mut [Option<Span>]) {
        if self.pieces.len() == 1 {
            return;
        }
        let mut lexer = Lexer::new();
        for ((code, piece), line) in inner(&self.pieces, |piece| piece).zip(pieces).zip(lines) {
            if lexer.in_literal() {
                *line = Some(strip_indent(source, *piece).span);
            }
            let end = lexer.line(code.span.slice(source));
            debug_assert_eq!(end, None, "the parse ended at the `}}` past the last piece");
        }
    }
}

impl MdxJsxTag<'_> {
    /// [`MdxExpression::literal_lines`] of the attributes' expressions, for each of the tag's `pieces`.
    /// Not of its strings: MDX takes all the indent off their lines.
    pub fn literal_lines(&self, source: &str) -> Vec<Option<Span>> {
        let mut lines = vec![None; self.pieces.len()];
        for attribute in &self.attributes {
            let expression = match attribute {
                MdxJsxAttribute::Spread(expression) => &**expression,
                MdxJsxAttribute::Named(named) => match &named.value {
                    Some(MdxJsxAttributeValue::Expression(expression)) => expression,
                    _ => continue,
                },
            };
            // The line it opens on, whose piece is the last to start before it
            let start = expression.span.start;
            let first = self.pieces.partition_point(|piece| piece.span.start <= start) - 1;
            expression.find_literals(source, &self.pieces[first..], &mut lines[first..]);
        }
        lines
    }
}

impl MdxJsxString<'_> {
    /// The text between the quotes, one segment for each of `pieces`, character references not decoded.
    /// A continuation line has lost all of its indent.
    #[expect(clippy::cast_possible_truncation)] // in-line lengths
    pub fn value_pieces(&self, source: &str) -> impl Iterator<Item = Segment> {
        inner(&self.pieces, move |piece| {
            let line = piece.span.slice(source);
            let indent = line.len() - line.trim_start_matches(is_whitespace).len();
            Segment::new(Span::new(piece.span.start + indent as u32, piece.span.end), 0)
        })
    }
}

/// A name's parts between whitespace, see [`MdxJsxTag::name`].
fn name<'x>(input: &'x Input, r: Range<usize>) -> impl Iterator<Item = Span> + use<'x> {
    let text = &input.text[r.clone()];
    text.split(is_whitespace).filter(|part| !part.is_empty()).map(move |part| {
        let at = r.start + (part.as_ptr() as usize - text.as_ptr() as usize);
        input.span(at..at + part.len())
    })
}

fn expression<'a>(allocator: &'a Allocator, input: &Input, r: Range<usize>) -> MdxExpression<'a> {
    MdxExpression { pieces: input.pieces_in(r.clone(), allocator), span: input.span(r) }
}

fn opening_tag<'a>(allocator: &'a Allocator, input: &Input, tag: jsx::Tag) -> MdxJsxTag<'a> {
    let name = |r| ArenaVec::from_iter_in(name(input, r), &allocator);
    let attributes = tag.attributes.into_iter().map(|attribute| match attribute {
        jsx::Attribute::Spread(r) => {
            MdxJsxAttribute::Spread(ArenaBox::new_in(expression(allocator, input, r), &allocator))
        }
        jsx::Attribute::Named { name: r_name, value, r } => {
            let value = value.map(|value| match value {
                jsx::Value::Expression(r) => {
                    MdxJsxAttributeValue::Expression(expression(allocator, input, r))
                }
                jsx::Value::String(r) => {
                    let pieces = input.pieces_in(r.clone(), allocator);
                    MdxJsxAttributeValue::String(MdxJsxString { pieces, span: input.span(r) })
                }
            });
            let attribute = MdxJsxNamedAttribute { name: name(r_name), value, span: input.span(r) };
            MdxJsxAttribute::Named(ArenaBox::new_in(attribute, &allocator))
        }
    });
    MdxJsxTag {
        attributes: ArenaVec::from_iter_in(attributes, &allocator),
        name: name(tag.name),
        self_closing: tag.self_closing,
        pieces: input.pieces_in(tag.r.clone(), allocator),
        span: input.span(tag.r),
    }
}

/// A node that can be a JSX element's child, an MDX one included.
pub trait Node<'a>: Sized {
    fn span(&self) -> Span;
    fn element(allocator: &'a Allocator, element: MdxJsxElement<'a, Self>) -> Self;
    fn expression(allocator: &'a Allocator, expression: MdxExpression<'a>) -> Self;
}

impl<'a> Node<'a> for Block<'a> {
    fn span(&self) -> Span {
        Block::span(self)
    }
    fn element(allocator: &'a Allocator, element: MdxJsxElement<'a, Self>) -> Self {
        Block::MdxJsx(ArenaBox::new_in(element, &allocator))
    }
    fn expression(allocator: &'a Allocator, expression: MdxExpression<'a>) -> Self {
        Block::MdxExpression(ArenaBox::new_in(expression, &allocator))
    }
}

impl<'a> Node<'a> for Inline<'a> {
    fn span(&self) -> Span {
        Inline::span(self)
    }
    fn element(allocator: &'a Allocator, element: MdxJsxElement<'a, Self>) -> Self {
        Inline::MdxJsx(ArenaBox::new_in(element, &allocator))
    }
    fn expression(allocator: &'a Allocator, expression: MdxExpression<'a>) -> Self {
        Inline::MdxExpression(ArenaBox::new_in(expression, &allocator))
    }
}

/// The children of one parent, added in source order; what is between two tags goes into an element.
/// An element's tags must have the same parent, any other tag is a syntax error.
pub struct Siblings<'a, N> {
    pub nodes: ArenaVec<'a, N>,
    /// The open elements, outermost first: each one's opening tag, and where its children start in `nodes`.
    open: Vec<(MdxJsxTag<'a>, usize)>,
}

impl<'a, N: Node<'a>> Siblings<'a, N> {
    pub fn new(allocator: &'a Allocator, capacity: usize) -> Self {
        Self { nodes: ArenaVec::with_capacity_in(capacity, &allocator), open: Vec::new() }
    }

    pub fn push(&mut self, node: N) {
        // Siblings are added in source order
        debug_assert!(self.nodes.last().is_none_or(|prev| prev.span().end <= node.span().start));
        self.nodes.push(node);
    }

    /// Adds what a phase scanned. An unexpected closing tag is reported and left out.
    pub fn item(
        &mut self,
        allocator: &'a Allocator,
        input: &Input,
        item: Item,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        match item {
            Item::Expression(r) => {
                self.push(N::expression(allocator, expression(allocator, input, r)));
            }
            Item::Tag(tag) if tag.closing => {
                let name = input.text[tag.name].chars().filter(|c| !is_whitespace(*c));
                let matches = self.open.last().is_some_and(|(open, _)| {
                    open.name.iter().flat_map(|part| part.slice(input.source).chars()).eq(name)
                });
                let span = input.span(tag.r);
                if matches {
                    self.close(allocator, Some(span));
                } else {
                    report(diagnostics, DiagnosticKind::UnexpectedJsxClosingTag, span);
                }
            }
            Item::Tag(tag) => {
                let tag = opening_tag(allocator, input, tag);
                let self_closing = tag.self_closing;
                self.open.push((tag, self.nodes.len()));
                if self_closing {
                    self.close(allocator, None);
                }
            }
        }
    }

    /// All the children. An element still open is reported, and takes the rest of them.
    pub fn finish(
        mut self,
        allocator: &'a Allocator,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> ArenaVec<'a, N> {
        if let Some((tag, _)) = self.open.last() {
            report(diagnostics, DiagnosticKind::UnclosedJsxElement, tag.span);
            while !self.open.is_empty() {
                self.close(allocator, None);
            }
        }
        self.nodes
    }

    /// Ends the innermost open element.
    fn close(&mut self, allocator: &'a Allocator, closing: Option<Span>) {
        let Some((opening, from)) = self.open.pop() else { return };
        let children = ArenaVec::from_iter_in(self.nodes.drain(from..), &allocator);
        let end = closing.or(children.last().map(Node::span)).unwrap_or(opening.span).end;
        let span = Span::new(opening.span.start, end);
        self.push(N::element(allocator, MdxJsxElement { opening, closing, children, span }));
    }
}

/// Only the first syntax error found is reported, see `Engine::mdx_scan`:
/// the block phase's before any in text, wherever they are.
fn report(diagnostics: &mut Vec<Diagnostic>, kind: DiagnosticKind, span: Span) {
    if diagnostics.is_empty() {
        diagnostics.push(Diagnostic::new(kind, span));
    }
}
