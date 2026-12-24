//! Tags and expressions alone on their lines, as the block phase reads them.

use crate::diagnostic::DiagnosticKind;
use crate::options::Constructs;
use crate::syntax::skip_ws;

use super::Item;
use super::js::Lexer;
use super::jsx::{Scanner, Step};

/// Tags and expressions (no two in a row) with only spaces and tabs between them, read a line at a time.
#[derive(Default)]
pub struct Run {
    pub items: Vec<Item>,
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
