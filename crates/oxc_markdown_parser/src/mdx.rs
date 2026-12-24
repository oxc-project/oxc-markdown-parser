//! MDX nodes from what the block and the inline phase scanned.
//!
//! Both phases find tags one by one, as micromark does;
//! [`Siblings`] makes elements of them, once a parent's children are known.

use std::ops::Range;

use oxc_allocator::{Allocator, ArenaBox, ArenaVec};

use crate::ast::*;
use crate::block::Cursor;
use crate::diagnostic::{Diagnostic, DiagnosticKind};
use crate::inline::input::Input;
use crate::pos::{Segment, Span};
use crate::syntax::jsx;
use crate::syntax::unicode::is_whitespace;

/// A tag or an expression, in positions of the [`Input`] it was scanned from.
pub enum Item {
    Tag(jsx::Tag),
    /// Braces included.
    Expression(Range<usize>),
}

/// An expression's code, see [`MdxExpression::pieces`].
fn code<'x>(input: &'x Input, r: Range<usize>) -> impl Iterator<Item = Segment> + use<'x> {
    // An empty first piece is right after the `{`, not where the line ending there leads
    let start = input.offset(r.start - 1) + 1;
    input.pieces_iter(r).enumerate().map(move |(i, piece)| {
        if i == 0 {
            return if piece.span.is_empty() { Segment::new(Span::empty(start), 0) } else { piece };
        }
        let mut cur = Cursor::resume(input.source, piece);
        // micromark-factory-mdx-expression's `indentSize`
        cur.skip_indent_up_to(2);
        cur.segment(piece.span.end)
    })
}

/// A string's text, see [`MdxJsxString::pieces`].
#[expect(clippy::cast_possible_truncation)] // in-line lengths
fn string<'x>(input: &'x Input, r: Range<usize>) -> impl Iterator<Item = Segment> + use<'x> {
    code(input, r).enumerate().map(|(i, piece)| {
        if i == 0 {
            return piece;
        }
        let line = piece.span.slice(input.source);
        let indent = line.len() - line.trim_start_matches(is_whitespace).len();
        Segment::new(Span::new(piece.span.start + indent as u32, piece.span.end), 0)
    })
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
    let pieces = ArenaVec::from_iter_in(code(input, r.start + 1..r.end - 1), &allocator);
    MdxExpression { pieces, span: input.span(r) }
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
                    let text = string(input, r.start + 1..r.end - 1);
                    let pieces = ArenaVec::from_iter_in(text, &allocator);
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
