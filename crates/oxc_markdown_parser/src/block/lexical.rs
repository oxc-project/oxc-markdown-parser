//! Lexical predicates: grammar facts for formatters.
//!
//! A markdown formatter constantly synthesizes new line starts
//! (joining lines for prose wrap, stripping indent, removing escapes).
//! Whether the synthesized line would open a block is a grammar fact,
//! and approximating it downstream is the classic printer failure mode
//! (Prettier's `/^>|^(?:[*+-]|#{1,6}|\d+[).])$/` misses `:::`, fences, `<`, and `|`.
//! Each a documented meaning-breaking bug).
//! This module exposes the parser's own classification instead:
//! [`line_start`] runs the exact probe table the block engine uses, so the two cannot drift.
//!
//! Policy-free: these functions state what the grammar would do with a line,
//! never what a formatter should do about it.

use crate::options::Constructs;
use crate::syntax;

use super::probe::{Start, probe};
use super::scan;
use crate::cursor::Cursor;
use crate::mdx::{Run, RunStep};

/// What a line would open at flow position.
/// One variant per block construct;
/// the payload-free mirror of the engine's probe result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LineStart {
    Blockquote,
    /// Only reported with `in_paragraph` (an underline needs a paragraph).
    SetextUnderline,
    ThematicBreak,
    AtxHeading,
    CodeFence,
    HtmlBlock,
    MathFence,
    Liquid,
    /// A directive opening fence (`:::name…`): opens a container, interrupts a paragraph.
    DirectiveOpener,
    /// A bare `:::` run: closes an open directive, inert otherwise.
    DirectiveCloser,
    /// MDX `import` or `export` statements, only reported outside a paragraph.
    /// The caller has to know that the line starts at the document's left edge: in a container it is text.
    MdxEsm,
    /// An MDX tag or expression (more of them may follow), alone on the line or still open at its end.
    MdxJsxOrExpression,
    FootnoteDefinition,
    ListItem,
    /// Only reported with `in_paragraph`
    /// (a delimiter row activates by stealing the paragraph's last line as the header).
    TableDelimiterRow,
    /// A `|`-initiated line: a row if a table is open or forming.
    TableRow,
}

/// The number of an ordered list marker (`123.` / `123)`), for a printer that renumbers.
/// CommonMark caps markers at 9 digits, so the value always fits; `None` for a bullet.
pub fn ordered_number(marker: &str) -> Option<u32> {
    marker.trim_end_matches(['.', ')']).parse().ok()
}

/// Classifies what `line` (one line, no line ending) would start as a block,
/// or `None` for paragraph text.
/// `in_paragraph` enables the constructs that only exist relative to an open paragraph.
///
/// Leading indent is handled here: with `code_indented`, 4+ columns of indent is indented code (never a block start).
pub fn line_start(constructs: &Constructs, line: &str, in_paragraph: bool) -> Option<LineStart> {
    let tail = flow_tail(constructs, line)?;
    if let Some(start) =
        probe(constructs, tail, in_paragraph, !in_paragraph && tail.len() == line.len())
    {
        return Some(match start {
            Start::Quote => LineStart::Blockquote,
            Start::Setext(_) => LineStart::SetextUnderline,
            Start::ThematicBreak => LineStart::ThematicBreak,
            Start::Atx { .. } => LineStart::AtxHeading,
            Start::Fence { .. } => LineStart::CodeFence,
            Start::Html { .. } => LineStart::HtmlBlock,
            Start::MathFence { .. } => LineStart::MathFence,
            Start::Liquid => {
                // A tag closed on this line interrupts only when nothing follows its closer;
                // an unclosed one may still close on a later line.
                let closer = syntax::liquid::open(tail)?;
                if let Some(after) = syntax::liquid::close(&tail[2..], closer)
                    && !scan::is_blank(&tail[2 + after..])
                {
                    return None;
                }
                LineStart::Liquid
            }
            Start::Directive { .. } => LineStart::DirectiveOpener,
            Start::MdxJsxOrExpression => match Run::default().line(constructs, tail, 0) {
                RunStep::Done(_) | RunStep::More { .. } => LineStart::MdxJsxOrExpression,
                // Text, or an error wherever it is
                RunStep::Text | RunStep::Error(_) => return None,
            },
            Start::MdxEsm => LineStart::MdxEsm,
            Start::FootnoteDef { .. } => LineStart::FootnoteDefinition,
            Start::ListItem { .. } => LineStart::ListItem,
            Start::TableDelimiter(_) => LineStart::TableDelimiterRow,
        });
    }
    // Below the probe table:
    // line shapes that are inert on their own but significant next to an open construct.
    // Exactly what a formatter must not create by joining lines.
    if constructs.container_directive && scan::fence_close(tail, b':', 3) {
        return Some(LineStart::DirectiveCloser);
    }
    if constructs.gfm_table && tail.starts_with('|') {
        return Some(LineStart::TableRow);
    }
    None
}

/// Whether delimiter row `row` opens a table under `header`, the paragraph line right above it.
///
/// [`line_start`] reports any delimiter-shaped line as [`LineStart::TableDelimiterRow`];
/// the row steals `header` only when their cell counts match, otherwise both stay paragraph text
/// (the engine's `try_start_table`, which also rules out a lazy delimiter row or a deep header).
pub fn table_delimiter_activates(constructs: &Constructs, header: &str, row: &str) -> bool {
    flow_tail(constructs, header).is_some()
        && matches!(
            flow_tail(constructs, row).and_then(|tail| probe(constructs, tail, true, false)),
            Some(Start::TableDelimiter(align)) if scan::table_row_cells(header).len() == align.len()
        )
}

/// `line` from where a flow construct could start, `None` when it is indented-code-deep.
fn flow_tail<'s>(constructs: &Constructs, line: &'s str) -> Option<&'s str> {
    Cursor::new(line, 0).flow_start(constructs).map(|cursor| cursor.tail())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(line: &str, in_paragraph: bool) -> Option<LineStart> {
        line_start(&Constructs::markdown(), line, in_paragraph)
    }

    #[test]
    fn probe_table_mirrors_engine() {
        assert_eq!(md("> q", false), Some(LineStart::Blockquote));
        assert_eq!(md("---", true), Some(LineStart::SetextUnderline));
        assert_eq!(md("---", false), Some(LineStart::ThematicBreak));
        assert_eq!(md("# h", false), Some(LineStart::AtxHeading));
        assert_eq!(md("```rs", false), Some(LineStart::CodeFence));
        assert_eq!(md("<div>", false), Some(LineStart::HtmlBlock));
        assert_eq!(md("$$", false), Some(LineStart::MathFence));
        assert_eq!(md("{% t %}", false), Some(LineStart::Liquid));
        assert_eq!(md("{% t", false), Some(LineStart::Liquid));
        assert_eq!(md("{{ t }} text", false), None);
        assert_eq!(md("[^1]: n", false), Some(LineStart::FootnoteDefinition));
        assert_eq!(md("- item", false), Some(LineStart::ListItem));
        assert_eq!(md("plain text", true), None);
    }

    #[test]
    fn ordered_numbers() {
        assert_eq!(ordered_number("007."), Some(7));
        assert_eq!(ordered_number("999999999)"), Some(999_999_999));
        assert_eq!(ordered_number("-"), None);
    }

    #[test]
    fn covers_prettiers_documented_misses() {
        // The regex holes behind Blume's directive corruption and #19847.
        assert_eq!(md(":::note", false), Some(LineStart::DirectiveOpener));
        assert_eq!(md(":::", false), Some(LineStart::DirectiveCloser));
        assert_eq!(md(":::)", false), None, "an emoticon is paragraph text");
        assert_eq!(md("| - | - |", true), Some(LineStart::TableDelimiterRow));
        assert_eq!(md("| a | b |", false), Some(LineStart::TableRow));
    }

    #[test]
    fn table_delimiter_activates_on_matching_cells() {
        let md = Constructs::markdown();
        assert!(table_delimiter_activates(&md, "| a | b |", "| - | - |"));
        assert!(table_delimiter_activates(&md, "a | b", "--- | ---"));
        assert!(
            !table_delimiter_activates(&md, "| a | b |", "| - | - | - |"),
            "a cell count mismatch"
        );
        assert!(!table_delimiter_activates(&md, "| a | b |", "| a | b |"), "not a delimiter row");
        assert!(
            !table_delimiter_activates(&md, "    | a | b |", "| - | - |"),
            "an indented header"
        );
    }

    #[test]
    fn indent_is_indented_code() {
        assert_eq!(md("    # not a heading", false), None);
        assert_eq!(md("\t- not a list", false), None);
        assert_eq!(md("  \t- not a list", false), None);
        assert_eq!(md("   - list", false), Some(LineStart::ListItem));
    }

    #[test]
    fn no_indent_limit_without_indented_code() {
        let mdx = Constructs::mdx();
        assert_eq!(line_start(&mdx, "    # h", true), Some(LineStart::AtxHeading));
        assert_eq!(line_start(&mdx, "\t\t- list", false), Some(LineStart::ListItem));
        assert_eq!(line_start(&mdx, "      ---", true), Some(LineStart::SetextUnderline));
        assert!(table_delimiter_activates(&mdx, "    | a | b |", "      | - | - |"));
    }

    #[test]
    fn mdx() {
        let mdx = |line| line_start(&Constructs::mdx(), line, true);
        for line in ["{a} ", "{a", "<A>", "  <A b='", "</A> {b}<C/>"] {
            assert_eq!(mdx(line), Some(LineStart::MdxJsxOrExpression), "{line}");
        }
        assert_eq!(line_start(&Constructs::mdx(), "import a", false), Some(LineStart::MdxEsm));
        for line in ["import a", "{'}'} b", "<A>b", "< a", "<1"] {
            assert_eq!(mdx(line), None, "{line}");
        }
    }

    /// The rows below the probe table carry their own construct gates
    /// (the probe rows are pinned in `probe`'s tests).
    #[test]
    fn construct_gating() {
        let mut c = Constructs::markdown();
        c.container_directive = false;
        c.gfm_table = false;
        assert_eq!(line_start(&c, ":::", false), None);
        assert_eq!(line_start(&c, "| a |", false), None);
    }
}
