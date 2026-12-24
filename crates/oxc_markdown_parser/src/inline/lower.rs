//! Lowering: proto-nodes over the joined text to the arena AST, spans mapped back to the source.

use oxc_allocator::{Allocator, ArenaBox, ArenaVec};

use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::input::Input;
use crate::mdx::{Item, Siblings};
use crate::pos::Span;

use super::{PLinkKind, PN};

pub(super) struct Lower<'x, 'a> {
    pub allocator: &'a Allocator,
    pub input: &'x Input<'x>,
    pub diagnostics: &'x mut Vec<Diagnostic>,
}

impl<'a> Lower<'_, 'a> {
    fn children(&mut self, nodes: Vec<PN>) -> ArenaVec<'a, Inline<'a>> {
        let mut out = Siblings::new(self.allocator, 0);
        for node in nodes {
            self.push(node, &mut out);
        }
        out.finish(self.allocator, self.diagnostics)
    }

    pub(super) fn push(&mut self, pn: PN, out: &mut Siblings<'a, Inline<'a>>) {
        let Self { allocator, input, .. } = *self;
        match pn {
            PN::Text(r) => {
                let span = input.span(r.clone());
                let text = &input.text[r];
                let contains_cjk = !input.ascii && !text.is_ascii() && text.chars().any(is_cjk);
                // Bracket and delimiter runs arrive as their own text pieces;
                // contiguous pieces merge into one node (as mdast does).
                if let Some(Inline::Text(prev)) = out.nodes.last_mut()
                    && prev.span.end == span.start
                {
                    prev.span.end = span.end;
                    prev.contains_cjk |= contains_cjk;
                    return;
                }
                out.push(Inline::Text(Text { span, contains_cjk }));
            }
            PN::SoftBreak(p) => {
                out.push(Inline::SoftBreak(SoftBreak { span: Span::empty(input.offset(p)) }));
            }
            PN::HardBreak { kind, r } => {
                out.push(Inline::HardBreak(HardBreak { kind, span: input.span(r) }));
            }
            PN::Code { r, content } => {
                let pieces = input.pieces_in(content, allocator);
                out.push(Inline::CodeSpan(ArenaBox::new_in(
                    CodeSpan { pieces, span: input.span(r) },
                    &allocator,
                )));
            }
            PN::Html { r } => {
                let pieces = input.pieces_in(r.clone(), allocator);
                out.push(Inline::HtmlInline(ArenaBox::new_in(
                    HtmlInline { pieces, span: input.span(r) },
                    &allocator,
                )));
            }
            PN::Autolink { r, email } => {
                out.push(Inline::Autolink(Autolink { span: input.span(r), email }));
            }
            PN::AutolinkLiteral(r) => {
                out.push(Inline::AutolinkLiteral(AutolinkLiteral { span: input.span(r) }));
            }
            PN::FootnoteRef { label, r } => {
                out.push(Inline::FootnoteReference(ArenaBox::new_in(
                    FootnoteReference { label: input.span(label), span: input.span(r) },
                    &allocator,
                )));
            }
            PN::MathSpan(r) => {
                let pieces = input.pieces_in(r.clone(), allocator);
                out.push(Inline::MathSpan(ArenaBox::new_in(
                    MathSpan { pieces, span: input.span(r) },
                    &allocator,
                )));
            }
            PN::WikiLink(r) => {
                out.push(Inline::WikiLink(WikiLink { span: input.span(r) }));
            }
            PN::Liquid(r) => {
                let pieces = input.pieces_in(r.clone(), allocator);
                out.push(Inline::Liquid(ArenaBox::new_in(
                    Liquid { pieces, span: input.span(r) },
                    &allocator,
                )));
            }
            PN::MdxExpression(r) => {
                out.item(allocator, input, Item::Expression(r), self.diagnostics);
            }
            PN::MdxJsxTag(tag) => out.item(allocator, input, Item::Tag(*tag), self.diagnostics),
            PN::MdxDirectiveAttributes(r) => {
                let pieces = input.pieces_in(r.clone(), allocator);
                out.push(Inline::MdxDirectiveAttributes(ArenaBox::new_in(
                    MdxDirectiveAttributes { pieces, span: input.span(r) },
                    &allocator,
                )));
            }
            PN::Emph { marker, len, children, r } => {
                let inner = self.children(children);
                let span = input.span(r);
                if marker == b'~' {
                    out.push(Inline::Strikethrough(ArenaBox::new_in(
                        Strikethrough { tildes: len, children: inner, span },
                        &allocator,
                    )));
                } else if len == 2 {
                    out.push(Inline::Strong(ArenaBox::new_in(
                        Strong { marker, children: inner, span },
                        &allocator,
                    )));
                } else {
                    out.push(Inline::Emphasis(ArenaBox::new_in(
                        Emphasis { marker, children: inner, span },
                        &allocator,
                    )));
                }
            }
            PN::Link { image, kind, children, text, r } => {
                let inner = self.children(children);
                let span = input.span(r);
                let kind = match kind {
                    PLinkKind::Inline { dest, angle_bracketed, title } => LinkKind::Inline {
                        destination: Destination { span: input.span(dest), angle_bracketed },
                        title: title.map(|tr| input.pieces_in(tr, allocator)),
                    },
                    PLinkKind::Reference { kind, label } => {
                        LinkKind::Reference { kind, label: input.pieces_in(label, allocator) }
                    }
                };
                if image {
                    out.push(Inline::Image(ArenaBox::new_in(
                        Image {
                            kind,
                            alt: input.pieces_in(text, allocator),
                            children: inner,
                            span,
                        },
                        &allocator,
                    )));
                } else {
                    out.push(Inline::Link(ArenaBox::new_in(
                        Link { kind, children: inner, span },
                        &allocator,
                    )));
                }
            }
        }
    }
}

/// Coarse CJK detection: the lexical fact only.
/// Classification (CJ vs K vs CJK punctuation) is formatter policy.
fn is_cjk(c: char) -> bool {
    matches!(u32::from(c),
        0x1100..=0x11FF     // Hangul Jamo
        | 0x2E80..=0x303F   // CJK radicals, Kangxi, CJK punctuation
        | 0x3040..=0x30FF   // Hiragana, Katakana
        | 0x3130..=0x318F   // Hangul compatibility Jamo
        | 0x31F0..=0x4DBF   // Katakana ext, CJK ext A
        | 0x4E00..=0x9FFF   // CJK unified
        | 0xAC00..=0xD7AF   // Hangul syllables
        | 0xF900..=0xFAFF   // CJK compatibility
        | 0xFE30..=0xFE4F   // CJK compatibility forms
        | 0xFF00..=0xFFEF   // Full/half-width forms
        | 0x20000..=0x3FFFD // CJK ext B+
    )
}
