//! Parse diagnostics.
//!
//! CommonMark has no syntax errors, so markdown-mode parses always return an empty diagnostics list;
//! the list exists for MDX mode (unclosed elements and expressions, malformed tags)
//! and for input-level limits.
//! Diagnostics never abort the parse, an AST is always produced.

use crate::pos::Span;
use std::fmt::Display;

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub span: Span,
}

impl Diagnostic {
    pub(crate) fn new(kind: DiagnosticKind, span: Span) -> Self {
        Self { kind, span }
    }
}

// non_exhaustive keeps those additions from being breaking changes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiagnosticKind {
    /// The source exceeds the maximum supported size (4 GiB).
    SourceTooLong,
    /// An MDX `{` without its `}` in the same container or, in text, the same paragraph.
    UnclosedExpression,
    /// A character no MDX tag can have there, or a tag without its `>`.
    InvalidJsxTag,
    /// An MDX element without its closing tag in the same parent.
    UnclosedJsxElement,
    /// An MDX closing tag without its opening one right before it in the same parent.
    UnexpectedJsxClosingTag,
}

impl Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match &self.kind {
            DiagnosticKind::SourceTooLong => "source exceeds the maximum supported size (4 GiB)",
            DiagnosticKind::UnclosedExpression => {
                "expected a `}` that closes this expression (in a container, each of its lines needs the prefix)"
            }
            DiagnosticKind::InvalidJsxTag => {
                "unexpected character or end in this JSX tag (write `\\<` for text, `{/* */}` for a comment)"
            }
            DiagnosticKind::UnclosedJsxElement => {
                "expected a closing tag for this element before its parent ends"
            }
            DiagnosticKind::UnexpectedJsxClosingTag => {
                "unexpected closing tag, no element with its name is open here"
            }
        };
        write!(f, "{message} at {}..{}", self.span.start, self.span.end)
    }
}
