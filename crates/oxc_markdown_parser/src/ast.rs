//! AST node definitions.
//!
//! Node taxonomy (heading / paragraph / list / html / emphasis / …),
//! sibling order and spans follow CommonMark's grammar;
//! a printer's dispatch is written per this unit.
//!
//! Beyond that the shapes deliberately diverge from mdast:
//!
//! - No cooked values: consumers slice the original source through [`Span`]s.
//!   Inline node spans are original-source offsets, never rebuilt-buffer ones.
//! - Style facts a printer would otherwise re-derive by peeking at the source
//!   (markers, fence chars, reference kinds, break kinds, …) are first-class fields.
//! - Formatter policy (sentence splitting, CJK classification, alignment judgment) stays out;
//!   the AST records lexical facts only.
//!
//! Blank lines are not stored on nodes: `ParserReturn::blanks` lists them once,
//! and sibling spans locate the ones between two blocks (`List::tight` is computed from it).

use oxc_allocator::{ArenaBox, ArenaVec};

use crate::pos::{Segment, Span};

/// The document.
#[derive(Debug)]
pub struct Root<'a> {
    pub children: ArenaVec<'a, Block<'a>>,
    pub span: Span,
}

/// Flow (block-level) content.
// Variant names mirror the node struct names;
// the Block/Inline suffixes disambiguate the flow/phrasing pairs (CodeBlock vs CodeSpan, …).
#[expect(clippy::enum_variant_names)]
#[derive(Debug)]
pub enum Block<'a> {
    Paragraph(ArenaBox<'a, Paragraph<'a>>),
    Heading(ArenaBox<'a, Heading<'a>>),
    ThematicBreak(ThematicBreak),
    CodeBlock(ArenaBox<'a, CodeBlock<'a>>),
    HtmlBlock(ArenaBox<'a, HtmlBlock<'a>>),
    Blockquote(ArenaBox<'a, Blockquote<'a>>),
    List(ArenaBox<'a, List<'a>>),
    Definition(ArenaBox<'a, Definition<'a>>),
    Table(ArenaBox<'a, Table<'a>>),
    FootnoteDefinition(ArenaBox<'a, FootnoteDefinition<'a>>),
    MathBlock(ArenaBox<'a, MathBlock<'a>>),
    /// `{% … %}` / `{{ … }}` standing alone at flow level;
    /// kept verbatim so it can't be absorbed into neighboring blocks.
    Liquid(ArenaBox<'a, Liquid<'a>>),
    ContainerDirective(ArenaBox<'a, ContainerDirective<'a>>),
    MdxEsm(MdxEsm),
    MdxExpression(ArenaBox<'a, MdxExpression<'a>>),
    MdxJsx(ArenaBox<'a, MdxJsxElement<'a, Block<'a>>>),
}

impl Block<'_> {
    pub fn span(&self) -> Span {
        match self {
            Block::Paragraph(n) => n.span,
            Block::Heading(n) => n.span,
            Block::ThematicBreak(n) => n.span,
            Block::CodeBlock(n) => n.span,
            Block::HtmlBlock(n) => n.span,
            Block::Blockquote(n) => n.span,
            Block::List(n) => n.span,
            Block::Definition(n) => n.span,
            Block::Table(n) => n.span,
            Block::FootnoteDefinition(n) => n.span,
            Block::MathBlock(n) => n.span,
            Block::Liquid(n) => n.span,
            Block::ContainerDirective(n) => n.span,
            Block::MdxEsm(n) => n.span,
            Block::MdxExpression(n) => n.span,
            Block::MdxJsx(n) => n.span,
        }
    }
}

/// Phrasing (inline) content.
// Same policy as [`Block`]: HtmlInline pairs with HtmlBlock.
#[expect(clippy::enum_variant_names)]
#[derive(Debug)]
pub enum Inline<'a> {
    Text(Text),
    /// A soft line break (newline inside a paragraph).
    /// Rendered as `\n`; proseWrap policy decides its fate downstream.
    SoftBreak(SoftBreak),
    Emphasis(ArenaBox<'a, Emphasis<'a>>),
    Strong(ArenaBox<'a, Strong<'a>>),
    Strikethrough(ArenaBox<'a, Strikethrough<'a>>),
    CodeSpan(ArenaBox<'a, CodeSpan<'a>>),
    Link(ArenaBox<'a, Link<'a>>),
    Image(ArenaBox<'a, Image<'a>>),
    Autolink(Autolink),
    /// GFM bare URL / email, printed verbatim.
    AutolinkLiteral(AutolinkLiteral),
    HtmlInline(ArenaBox<'a, HtmlInline<'a>>),
    HardBreak(HardBreak),
    FootnoteReference(ArenaBox<'a, FootnoteReference>),
    /// `$ … $`, printed verbatim.
    MathSpan(ArenaBox<'a, MathSpan<'a>>),
    /// `[[target]]`, printed verbatim.
    WikiLink(WikiLink),
    /// `{% … %}` / `{{ … }}` inside text, kept verbatim.
    Liquid(ArenaBox<'a, Liquid<'a>>),
    MdxExpression(ArenaBox<'a, MdxExpression<'a>>),
    /// `{…}` right after `:name` or `:name[…]` in MDX.
    DirectiveAttributes(ArenaBox<'a, DirectiveAttributes<'a>>),
    MdxJsx(ArenaBox<'a, MdxJsxElement<'a, Inline<'a>>>),
}

impl Inline<'_> {
    pub fn span(&self) -> Span {
        match self {
            Inline::Text(n) => n.span,
            Inline::SoftBreak(n) => n.span,
            Inline::Emphasis(n) => n.span,
            Inline::Strong(n) => n.span,
            Inline::Strikethrough(n) => n.span,
            Inline::CodeSpan(n) => n.span,
            Inline::Link(n) => n.span,
            Inline::Image(n) => n.span,
            Inline::Autolink(n) => n.span,
            Inline::AutolinkLiteral(n) => n.span,
            Inline::HtmlInline(n) => n.span,
            Inline::HardBreak(n) => n.span,
            Inline::FootnoteReference(n) => n.span,
            Inline::MathSpan(n) => n.span,
            Inline::WikiLink(n) => n.span,
            Inline::Liquid(n) => n.span,
            Inline::MdxExpression(n) => n.span,
            Inline::DirectiveAttributes(n) => n.span,
            Inline::MdxJsx(n) => n.span,
        }
    }
}

#[derive(Debug)]
pub struct Paragraph<'a> {
    pub children: ArenaVec<'a, Inline<'a>>,
    /// Source lines that entered this paragraph as lazy continuations
    /// (unprefixed lines inside a blockquote/list).
    /// A printer must not merge or re-wrap across these: doing so changes meaning.
    pub lazy_lines: ArenaVec<'a, Span>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Heading<'a> {
    /// 1–6 for ATX, 1–2 for setext.
    pub level: u8,
    pub kind: HeadingKind<'a>,
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub enum HeadingKind<'a> {
    Atx,
    /// The underline is printed verbatim (its length is preserved).
    Setext {
        underline: Span,
        /// Source lines that entered the underlying paragraph as lazy continuations,
        /// as on [`Paragraph::lazy_lines`].
        /// A printer keeping the setext form must not merge or re-wrap across these.
        lazy_lines: ArenaVec<'a, Span>,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct ThematicBreak {
    pub span: Span,
}

#[derive(Debug)]
pub struct CodeBlock<'a> {
    pub kind: CodeBlockKind,
    /// Logical content lines (container prefixes and fence/code indent stripped).
    /// The printer recomputes the minimum fence length from them.
    pub lines: ArenaVec<'a, Segment>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub enum CodeBlockKind {
    Fenced {
        /// `` ` `` or `~`.
        fence: u8,
        /// The info string's first word (mdast `lang`), if any.
        lang: Option<Span>,
        /// The rest of the info string after `lang` and the whitespace (mdast `meta`), if any.
        meta: Option<Span>,
    },
    /// Preserved as indented (never converted to fenced).
    Indented,
}

/// A raw HTML block. Contents are never parsed or formatted.
#[derive(Debug)]
pub struct HtmlBlock<'a> {
    /// CommonMark HTML block type 1–7.
    /// Types 1–5 run to their end marker (type 1 closing tag, `-->`, `?>`, `>`, `]]>`);
    /// types 6–7 end at a blank line,
    /// which is how markdown content interleaves between unbalanced tags.
    pub kind: u8,
    /// Logical content lines, verbatim.
    pub lines: ArenaVec<'a, Segment>,
    /// Whether the block's final line ending belongs to its content
    /// (micromark: `html.value` ends with a line ending).
    /// Only types 1–5, in two cases.
    /// The block was still open at EOF (or at a directive's closing fence), outside any blockquote.
    /// The line that closed its container opened a new one (list item, blockquote, footnote definition).
    /// Types 6–7 end at their last content line, so never.
    pub trailing_newline: bool,
    pub span: Span,
}

#[derive(Debug)]
pub struct Blockquote<'a> {
    pub children: ArenaVec<'a, Block<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub struct List<'a> {
    pub marker: ListMarker,
    /// Loose lists render children as paragraphs;
    /// blank-line placement around items decides this at parse time.
    pub tight: bool,
    pub children: ArenaVec<'a, ListItem<'a>>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub enum ListMarker {
    /// `-` / `*` / `+`.
    Bullet { marker: u8 },
    /// `.` / `)` after the number.
    Ordered { delimiter: u8 },
}

#[derive(Debug)]
pub struct ListItem<'a> {
    /// The marker itself: `-`, or the full `123.`.
    /// Ordered numbers stay raw
    /// (CommonMark caps them at 999,999,999; arithmetic on them overflows).
    pub marker: Span,
    /// Spaces between the marker and the content, for aligned-list judgment.
    /// At most 4 with `code_indented`; without it there is no limit, and a run past 255 reads as 255.
    pub padding: u8,
    /// GFM task list checkbox, when the item starts with one.
    /// The first paragraph begins after the checkbox and the whitespace before same-line content;
    /// when only whitespace follows on that line it stays in the paragraph,
    /// as the line's soft or hard break.
    pub checkbox: Option<TaskCheckbox>,
    /// A blank line separates two of this item's children (mdast's `listItem.spread`).
    /// Looseness is judged per item downstream (Prettier: this, or a blank line before the next item),
    /// while [`List::tight`] is the whole list's cmark verdict.
    pub spread: bool,
    pub children: ArenaVec<'a, Block<'a>>,
    pub span: Span,
}

/// `[ ]`, `[x]` or `[X]` (the raw span keeps the case).
#[derive(Clone, Copy, Debug)]
pub struct TaskCheckbox {
    pub span: Span,
    pub checked: bool,
}

/// A link reference definition: `[label]: dest "title"`.
///
/// Label and title may span lines,
/// and a multi-line span would include the container prefixes between them,
/// so both are logical-line pieces (see [`Segment::join`]).
/// Normalize the label from the joined pieces;
/// a title's continuation pieces keep their leading whitespace raw (micromark strips all of it).
#[derive(Debug)]
pub struct Definition<'a> {
    /// Between the brackets.
    pub label: ArenaVec<'a, Segment>,
    pub destination: Destination,
    /// Including the quotes.
    pub title: Option<ArenaVec<'a, Segment>>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Table<'a> {
    /// One entry per column of the delimiter row.
    /// Alignments beyond the header row's cell count are dropped (GFM).
    pub align: ArenaVec<'a, TableAlign>,
    /// The first row is the header.
    pub children: ArenaVec<'a, TableRow<'a>>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug)]
pub struct TableRow<'a> {
    pub children: ArenaVec<'a, TableCell<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub struct TableCell<'a> {
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub struct FootnoteDefinition<'a> {
    pub label: Span,
    pub children: ArenaVec<'a, Block<'a>>,
    pub span: Span,
}

/// `$$ … $$` display math, content is kept raw.
/// As with code fences, the fence length is not stored
/// (printers normalize to `$$`; the `$` run at `span.start` gives it if ever needed).
#[derive(Debug)]
pub struct MathBlock<'a> {
    /// Raw text after the opening fence (`$$meta`), leading whitespace stripped.
    /// Never contains `$`.
    pub meta: Option<Span>,
    /// Logical content lines (container prefixes and the opening fence's indent stripped),
    /// fence lines excluded.
    pub lines: ArenaVec<'a, Segment>,
    pub span: Span,
}

/// A container directive:
///
/// ```markdown
/// :::note[label]{.class}
/// children
/// :::
/// ```
#[derive(Debug)]
pub struct ContainerDirective<'a> {
    /// The whole opening fence line, kept verbatim.
    /// Dialects disagree on its grammar (remark-directive vs markdown-it-container),
    /// so it is never normalized.
    pub opening: Span,
    /// The closing fence line, if the directive was explicitly closed.
    /// Nesting uses longer fences; as with code fences, the length is not stored
    /// (the `:` run at `opening.start` gives it).
    pub closing: Option<Span>,
    pub children: ArenaVec<'a, Block<'a>>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub span: Span,
    /// Every byte is ASCII.
    /// Contains CJK characters.
    /// Classification (CJ vs K vs punctuation) is formatter policy and happens downstream.
    pub contains_cjk: bool,
}

#[derive(Debug)]
pub struct Emphasis<'a> {
    /// `*` or `_`. Normalization is context-dependent,
    /// so the source marker is a required input, not a derivable one.
    pub marker: u8,
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Strong<'a> {
    /// `*` or `_`.
    pub marker: u8,
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

/// GFM `~~x~~` (`~x~` too with `gfm_strikethrough_single_tilde`).
#[derive(Debug)]
pub struct Strikethrough<'a> {
    /// 1 or 2.
    pub tildes: u8,
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub struct CodeSpan<'a> {
    /// Content between the backtick runs, one segment per line
    /// (a multi-line code span crosses container prefixes, so a single span can't cover it;
    /// a partially consumed tab leaves virtual spaces in `padding`).
    /// The printer recomputes the minimum backtick run length from these.
    /// Inside a table cell a `|` is `\|` in the source and stays so (nothing to escape).
    pub pieces: ArenaVec<'a, Segment>,
    pub span: Span,
}

/// `[text](dest "title")` or `[text][label]` / `[text][]` / `[text]`.
#[derive(Debug)]
pub struct Link<'a> {
    pub kind: LinkKind<'a>,
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

/// `![alt](dest "title")` and the reference forms.
#[derive(Debug)]
pub struct Image<'a> {
    pub kind: LinkKind<'a>,
    /// The raw text between `![` and `]`, as logical-line pieces
    /// (a printer reproduces it as written; mdast cooks it to `alt`).
    pub alt: ArenaVec<'a, Segment>,
    /// The alt text parsed as inline content.
    /// Nested link/image syntax is preserved here, not cooked.
    pub children: ArenaVec<'a, Inline<'a>>,
    pub span: Span,
}

/// Titles and labels are logical-line pieces for the same reason as on [`Definition`].
#[derive(Debug)]
pub enum LinkKind<'a> {
    Inline {
        destination: Destination,
        /// Including the quotes.
        title: Option<ArenaVec<'a, Segment>>,
    },
    Reference {
        kind: ReferenceKind,
        /// The text the reference resolves through:
        /// the second bracket's interior for `Full`, the link text for `Collapsed`/`Shortcut`.
        label: ArenaVec<'a, Segment>,
    },
}

/// Reference-link form.
/// Only `Full` is reformatted; the others are printed verbatim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    /// `[text][label]`
    Full,
    /// `[text][]`
    Collapsed,
    /// `[text]`
    Shortcut,
}

/// A link/image destination, excluding the title.
#[derive(Clone, Copy, Debug)]
pub struct Destination {
    /// Covers the `<`/`>` when angle-bracketed.
    pub span: Span,
    /// `<dest>` form. Whether brackets are needed on output is a lexical judgment
    /// (spaces, `(`, `<`, `\` …), computed from the raw span.
    pub angle_bracketed: bool,
}

/// `<https://example.com>` / `<user@example.com>`.
#[derive(Clone, Copy, Debug)]
pub struct Autolink {
    pub span: Span,
    /// Email autolinks render with an implied `mailto:` that must not leak into output.
    pub email: bool,
}

/// GFM autolink literal (`www.example.com`, bare `https://…` / email).
#[derive(Clone, Copy, Debug)]
pub struct AutolinkLiteral {
    pub span: Span,
}

/// A raw inline HTML tag or comment.
/// The tag is a verbatim token; text around it is markdown.
#[derive(Debug)]
pub struct HtmlInline<'a> {
    /// Verbatim content, one segment per line, leading whitespace of continuation lines included
    /// (what mdast's `html.value` holds; only micromark's HTML compiler strips up to 3 columns of it).
    pub pieces: ArenaVec<'a, Segment>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub struct SoftBreak {
    /// Zero-width, at the first content byte of the following line
    /// (past the line ending and any container prefix).
    /// The line ending itself is not covered: it lies between the two sibling spans.
    pub span: Span,
}

#[derive(Clone, Copy, Debug)]
pub struct HardBreak {
    pub kind: HardBreakKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardBreakKind {
    /// Two-plus trailing spaces before the newline.
    Spaces,
    /// `\` before the newline.
    Backslash,
}

/// GFM `[^label]`.
#[derive(Clone, Copy, Debug)]
pub struct FootnoteReference {
    pub label: Span,
    pub span: Span,
}

/// `$ … $` inline math.
/// The whole construct, `$` sequences included, is kept raw;
/// content is never trimmed or decoded.
#[derive(Debug)]
pub struct MathSpan<'a> {
    /// Verbatim construct, one segment per line
    /// (a multi-line span crosses container prefixes, so a single span can't cover it).
    pub pieces: ArenaVec<'a, Segment>,
    pub span: Span,
}

/// `[[target]]`, alias-less.
/// Always single-line; the target is `span + 2 .. span - 2`, kept raw.
#[derive(Clone, Copy, Debug)]
pub struct WikiLink {
    pub span: Span,
}

/// A `{% … %}` / `{{ … }}` template tag, block-level or inline.
/// Never interpreted: the whole construct, delimiters included, is kept verbatim.
#[derive(Debug)]
pub struct Liquid<'a> {
    /// Verbatim construct, one segment per line (multi-line tags cross container prefixes).
    pub pieces: ArenaVec<'a, Segment>,
    pub span: Span,
}

/// MDX `import` and `export` statements, up to a blank line that a JavaScript lexer finds outside of them.
///
/// The code is not validated. A consumer must parse it as a module,
/// and check that each statement is an `import` or an `export`: any other is an error to MDX.
#[derive(Clone, Copy, Debug)]
pub struct MdxEsm {
    pub span: Span,
}

/// An MDX `{expr}`, a block of its own or in text.
///
/// Its end is a JavaScript lexer's reading, the code itself is not validated:
/// a consumer must parse it as one expression with nothing after it (or as comments only),
/// and when that fails, the boundary may be wrong too.
#[derive(Debug)]
pub struct MdxExpression<'a> {
    /// The code between the braces as MDX hands it to JavaScript, one segment per line:
    /// a continuation line has lost its container prefixes, and then up to 2 columns of indent
    /// (inside a template literal too).
    pub pieces: ArenaVec<'a, Segment>,
    /// Braces included.
    pub span: Span,
}

/// The `{…}` that would be a text or leaf directive's attributes (`:icon{name="star"}`, `::video[Title]{#id}`).
///
/// Directives of these forms are not a construct, their names and labels are text.
/// But some MDX pipelines read them, and none may see the attributes changed:
/// they are neither JavaScript nor prose, print them verbatim.
#[derive(Debug)]
pub struct DirectiveAttributes<'a> {
    /// Verbatim, braces included, one segment per line.
    pub pieces: ArenaVec<'a, Segment>,
    pub span: Span,
}

/// An MDX JSX element.
///
/// A block, its children blocks, when tags and expressions alone fill the lines of its tags
/// (with no two expressions in a row); otherwise in text, its children inlines (`<A>text</A>`).
#[derive(Debug)]
pub struct MdxJsxElement<'a, N> {
    pub opening: MdxJsxTag<'a>,
    /// The closing tag; `None` for `<A />`, or after a syntax error.
    /// It holds the opening one's name and nothing else; to print it, use that:
    /// over several lines in a container, this has the prefixes in it.
    pub closing: Option<Span>,
    pub children: ArenaVec<'a, N>,
    pub span: Span,
}

/// An opening (or self-closing) tag. Its grammar is MDX's own: do not print it through a JavaScript parser.
#[derive(Debug)]
pub struct MdxJsxTag<'a> {
    /// `a`, `a.b-c` or `a:b`; empty for a fragment.
    /// One piece, unless whitespace is around a `.` or `:` in it (`a . b` is three), which is not the name's.
    pub name: ArenaVec<'a, Span>,
    pub attributes: ArenaVec<'a, MdxJsxAttribute<'a>>,
    pub self_closing: bool,
    /// The whole tag verbatim, one segment per line.
    pub pieces: ArenaVec<'a, Segment>,
    pub span: Span,
}

#[derive(Debug)]
pub enum MdxJsxAttribute<'a> {
    Named(ArenaBox<'a, MdxJsxNamedAttribute<'a>>),
    /// `{...a}`, the dots part of the code.
    /// It is not one expression to JavaScript, but an object's only member, and it cannot be empty.
    Spread(ArenaBox<'a, MdxExpression<'a>>),
}

impl MdxJsxAttribute<'_> {
    pub fn span(&self) -> Span {
        match self {
            MdxJsxAttribute::Named(n) => n.span,
            MdxJsxAttribute::Spread(n) => n.span,
        }
    }
}

#[derive(Debug)]
pub struct MdxJsxNamedAttribute<'a> {
    /// `a` or `a:b`, in pieces as [`MdxJsxTag::name`].
    pub name: ArenaVec<'a, Span>,
    pub value: Option<MdxJsxAttributeValue<'a>>,
    pub span: Span,
}

#[derive(Debug)]
pub enum MdxJsxAttributeValue<'a> {
    String(MdxJsxString<'a>),
    /// It cannot be empty, unlike an expression anywhere else.
    Expression(MdxExpression<'a>),
}

/// An attribute's string.
#[derive(Debug)]
pub struct MdxJsxString<'a> {
    /// The text between the quotes, one segment per line, character references not decoded.
    /// A continuation line has lost all of its indent: its value has none.
    pub pieces: ArenaVec<'a, Segment>,
    /// Quotes included.
    pub span: Span,
}
