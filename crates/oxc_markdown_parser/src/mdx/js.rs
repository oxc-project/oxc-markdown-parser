//! The JavaScript lexer that finds where an MDX expression or ESM block ends, without parsing it.
//!
//! It reads a line at a time and carries its state over:
//! the logical lines of a construct are not contiguous in the source (container prefixes),
//! and only a template literal, a block comment, a continued string and JSX cross a line ending.
//!
//! What it tells apart: strings, template literals, comments, regular expressions, brackets and JSX,
//! and for that whether an operand comes next (a `/` is then a regular expression, a `<` JSX),
//! which after a `}` depends on what the braces were: a statement's block, a function's body, an object.
//! It accepts code that is not JavaScript; the consumer's parser rejects that.
//!
//! What it cannot tell without the grammar is in `DIVERGENCES.md`, "Where a JavaScript expression ends" and "Where an ESM block ends".

use memchr::{memchr2, memmem};

use crate::syntax::unicode::is_whitespace;

/// See the module docs.
#[derive(Debug)]
pub struct Lexer {
    stack: Vec<Open>,
    next: Next,
    last: Last,
    /// What is announced and has not come yet, innermost last, and how deep the stack was there.
    pending: Vec<(Pending, usize)>,
    /// For a module: what its last statement still needs.
    module: Option<Need>,
}

/// What a module's `import` or `export` still needs before it can end.
/// [`Lexer::is_complete`] adds what any code needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Need {
    Nothing,
    /// Any token.
    Token,
    /// A `from` if one comes, after the braces of an `export {}`.
    From,
    /// The module's name, after any other.
    Source,
}

impl Need {
    /// What is needed after `token`, one outside any bracket. `statement`: one can start there.
    fn after(self, token: &str, statement: bool) -> Self {
        match (self, token) {
            (Self::Source, "'" | "\"") => Self::Nothing,
            (Self::Source, _) | (Self::Token, "*") | (Self::From, "from") => Self::Source,
            // `import` anywhere else is an expression's (`import("a")`)
            (_, "import") if statement => Self::Source,
            (_, "export" | "with") if statement => Self::Token,
            (Self::Token, "const" | "let" | "var") => Self::Token,
            (Self::Token, "{") => Self::From,
            _ => Self::Nothing,
        }
    }
}

/// What comes next, by what came before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// A `/` is a division, a `<` a comparison.
    Operator,
    /// A `/` starts a regular expression, a `<` JSX.
    Operand,
    /// An operand's place too, but a `{` is a block, a `function` or `class` a declaration.
    Statement,
}

/// What is open around the current position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    /// The `(` of a statement's head: a statement follows its `)`.
    Head,
    /// Any other `(`, or a `[`.
    Group,
    Brace(Brace),
    Template,
    /// A template literal's `${`.
    Substitution,
    Comment,
    /// A string, with its quote.
    Quote(u8),
    /// A JSX attribute's string: no escapes, and it may cross lines.
    JsxQuote(u8),
    JsxTag(Tag),
    /// Between an element's tags.
    JsxText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Brace {
    /// Statements, and no operator after the `}`: a block, the body of a declaration, a method or an arrow function.
    Block,
    /// A function expression's body: statements, and an operator after the `}`.
    Function,
    /// An object, a pattern, a class's members or JSX's braces: no statements, and an operator after the `}`.
    Object,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    /// `function` or `class`: the braces that will be its body.
    Body(Brace),
    /// `case`: a statement follows its `:`.
    Case,
    /// A ternary's `?`: an operand follows its `:`.
    Ternary,
}

/// How far a JSX tag is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag {
    /// Only its `<`.
    Start,
    Opening,
    /// An opening tag's `/`, before its `>`.
    SelfClosing,
    Closing,
}

/// What the last token means for the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Last {
    /// `.` or `#`: a word is a name, whatever it spells.
    Dot,
    /// `if`, `for`, …: a `(` opens a statement's head.
    HeadKeyword,
    /// `=>`: a `{` opens a function's body.
    Arrow,
    /// `class`: a `(` makes it a method's name, a `:` a property's.
    Class,
    /// `function`: a `:` makes it a property's name.
    Function,
    /// A word at a statement's start: a `:` makes it a label.
    Label,
    /// `async`: a `function` after it starts where it does.
    Async {
        statement: bool,
    },
    /// `return`, `break`, …: a line break ends its statement.
    LineBound,
    Other,
}

impl Lexer {
    /// At the start of an expression, past its `{`.
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            next: Next::Operand,
            last: Last::Other,
            pending: Vec::new(),
            module: None,
        }
    }

    /// At the start of a module, or of a part of one.
    pub fn module() -> Self {
        Self { next: Next::Statement, module: Some(Need::Nothing), ..Self::new() }
    }

    /// Whether a module can end where the last line did.
    /// When not, more has to come: a parser would complain about the end, not about anything before it.
    /// Known ceiling: the `=` of a `const` or a pattern, and what `async` or `import` starts, are not waited for.
    /// A parser rejects what is cut there.
    pub fn is_complete(&self) -> bool {
        self.stack.is_empty()
            && self.pending.is_empty()
            && self.next != Next::Operand
            && matches!(self.module, Some(Need::Nothing | Need::From))
    }

    /// Whether the next line starts inside a string or a template literal.
    pub fn in_literal(&self) -> bool {
        matches!(self.stack.last(), Some(Open::Template | Open::Quote(_) | Open::JsxQuote(_)))
    }

    /// Reads one line (without its line ending),
    /// up to the `}` that ends the expression if it is there: its position.
    pub fn line(&mut self, line: &str) -> Option<usize> {
        self.line_break();
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            i = match self.stack.last() {
                Some(Open::Comment) => self.comment(bytes, i),
                Some(Open::Template) => self.template(bytes, i),
                Some(&Open::Quote(quote)) => {
                    let (end, continued) = string_end(bytes, i, quote);
                    if continued {
                        return None;
                    }
                    self.stack.pop();
                    end
                }
                Some(&Open::JsxQuote(quote)) => match memchr::memchr(quote, &bytes[i..]) {
                    Some(at) => {
                        self.stack.pop();
                        i + at + 1
                    }
                    None => bytes.len(),
                },
                Some(&Open::JsxTag(tag)) => self.jsx_tag(line, i, tag),
                Some(Open::JsxText) => self.jsx_text(bytes, i),
                _ if bytes[i] == b'}' => {
                    let brace = |it: &Open| matches!(it, Open::Brace(_) | Open::Substitution);
                    let Some(at) = self.stack.iter().rposition(brace) else { return Some(i) };
                    let kind = self.stack[at];
                    let block = kind == Open::Brace(Brace::Block);
                    self.next = if block { Next::Statement } else { Next::Operator };
                    self.last = Last::Other;
                    // An unclosed bracket in the braces goes with them
                    self.stack.truncate(at);
                    self.drop_unmet();
                    i + 1
                }
                _ => self.token(line, i),
            };
        }
        // A string continues only past a `\`, which returned above
        if matches!(self.stack.last(), Some(Open::Quote(_))) {
            self.stack.pop();
        }
        None
    }

    fn line_break(&mut self) {
        if self.last == Last::LineBound {
            self.next = Next::Statement;
            self.last = Last::Other;
        }
    }

    fn comment(&mut self, bytes: &[u8], i: usize) -> usize {
        match memmem::find(&bytes[i..], b"*/") {
            Some(at) => {
                self.stack.pop();
                i + at + 2
            }
            None => bytes.len(),
        }
    }

    fn template(&mut self, bytes: &[u8], mut i: usize) -> usize {
        while let Some(&b) = bytes.get(i) {
            match b {
                b'\\' => i += 2,
                b'`' => {
                    self.stack.pop();
                    return i + 1;
                }
                b'$' if bytes.get(i + 1) == Some(&b'{') => {
                    self.stack.push(Open::Substitution);
                    self.next = Next::Operand;
                    self.last = Last::Other;
                    return i + 2;
                }
                _ => i += 1,
            }
        }
        i
    }

    /// One token of JavaScript proper (`}` aside), or a run of whitespace.
    fn token(&mut self, line: &str, i: usize) -> usize {
        let bytes = line.as_bytes();
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        // Comments and whitespace leave `last` alone
        match (b, next) {
            (b'/', Some(b'/')) => return line_comment_end(line, i),
            (b'/', Some(b'*')) => {
                self.stack.push(Open::Comment);
                return i + 2;
            }
            _ => {}
        }
        let (len, word) = word_or_space(&line[i..]);
        if len > 0 && !word {
            if self.last == Last::LineBound && line[i..i + len].contains(LINE_SEPARATORS) {
                self.line_break();
            }
            return i + len;
        }
        let last = std::mem::replace(&mut self.last, Last::Other);
        let after = if word { Next::Operator } else { Next::Operand };
        let next_was = std::mem::replace(&mut self.next, after);
        let operand = next_was != Next::Operator;
        // An operand right after another: a line break ended the statement before it
        let statement = next_was == Next::Statement || !operand && self.in_statements();
        if let Some(need) = self.module
            && self.stack.is_empty()
            && last != Last::Dot
        {
            let token = &line[i..i + len.max(1)];
            self.module = Some(need.after(token, statement));
            // Whatever the word is, it names something (`export * as class from "a"`)
            if word && need == Need::Source {
                return i + len;
            }
        }
        if word {
            return self.word(line, i, i + len, last, operand, statement);
        }
        match b {
            b'{' => {
                let brace = match self.take_pending(|it| matches!(it, Pending::Body(_))) {
                    Some(Pending::Body(brace)) => brace,
                    // Right after an operand, a method's body
                    _ if statement || !operand || last == Last::Arrow => Brace::Block,
                    _ => Brace::Object,
                };
                self.stack.push(Open::Brace(brace));
                if brace != Brace::Object {
                    self.next = Next::Statement;
                }
            }
            b';' if self.in_statements() => self.next = Next::Statement,
            b':' if matches!(last, Last::Class | Last::Function) => {
                self.pending.pop();
            }
            b':' => {
                let colon = |it| matches!(it, Pending::Case | Pending::Ternary);
                if last == Last::Label || self.take_pending(colon) == Some(Pending::Case) {
                    self.next = Next::Statement;
                }
            }
            b'?' if next == Some(b'?') => return i + 2,
            // Not a `?.`, but one before a number is (`a?.5:b`)
            b'?' if next != Some(b'.') || bytes.get(i + 2).is_some_and(u8::is_ascii_digit) => {
                self.announce(Pending::Ternary);
            }
            b'=' if next == Some(b'>') => {
                self.last = Last::Arrow;
                return i + 2;
            }
            b'(' | b'[' => {
                let head = b == b'(' && last == Last::HeadKeyword;
                if last == Last::Class {
                    self.pending.pop();
                }
                self.stack.push(if head { Open::Head } else { Open::Group });
            }
            b')' | b']' => {
                self.next = Next::Operator;
                if matches!(self.stack.last(), Some(Open::Head | Open::Group))
                    && self.stack.pop() == Some(Open::Head)
                {
                    self.next = Next::Statement;
                }
                self.drop_unmet();
            }
            b'\'' | b'"' => {
                self.next = Next::Operator;
                self.stack.push(Open::Quote(b));
            }
            b'`' => {
                self.next = Next::Operator;
                self.stack.push(Open::Template);
            }
            // One that does not close on its line is no regular expression
            b'/' if operand && let Some(end) = regex_end(bytes, i) => {
                self.next = Next::Operator;
                return end;
            }
            // A shift: no JSX starts at its second `<`
            b'<' if next == Some(b'<') => return i + 2,
            b'<' if operand => {
                self.next = Next::Operator;
                self.stack.push(Open::JsxTag(Tag::Start));
            }
            // Postfix, or before an operand that no `/` or `<` starts
            b'+' | b'-' if next == Some(b) => {
                self.next = Next::Operator;
                return i + 2;
            }
            // A spread's dots name nothing
            b'.' if bytes[i..].starts_with(b"...") => return i + 3,
            b'.' | b'#' => self.last = Last::Dot,
            _ => {}
        }
        i + 1
    }

    /// Whether the innermost bracket holds statements.
    fn in_statements(&self) -> bool {
        match self.stack.last() {
            Some(open) => matches!(open, Open::Brace(brace) if *brace != Brace::Object),
            None => self.module.is_some(),
        }
    }

    fn announce(&mut self, pending: Pending) {
        self.pending.push((pending, self.stack.len()));
    }

    /// The innermost thing announced at this depth, if it is a `wanted` one.
    fn take_pending(&mut self, wanted: impl Fn(Pending) -> bool) -> Option<Pending> {
        let depth = self.stack.len();
        self.pending.pop_if(|(it, at)| *at == depth && wanted(*it)).map(|(it, _)| it)
    }

    /// What was announced in a bracket just closed never came.
    fn drop_unmet(&mut self) {
        let depth = self.stack.len();
        while self.pending.pop_if(|(_, at)| *at > depth).is_some() {}
    }

    /// An identifier, a keyword or a number, at `start..end`.
    /// `operand`, `statement`: whether one starts here.
    fn word(
        &mut self,
        line: &str,
        start: usize,
        mut end: usize,
        last: Last,
        operand: bool,
        statement: bool,
    ) -> usize {
        let bytes = line.as_bytes();
        if last == Last::Dot {
            return end;
        }
        // A number's `.` and fraction (`1.`, `1.5`)
        if bytes[start].is_ascii_digit() && bytes.get(end) == Some(&b'.') {
            let (len, word) = word_or_space(&line[end + 1..]);
            end += 1 + if word { len } else { 0 };
            return end;
        }
        match &bytes[start..end] {
            b"if" | b"while" | b"for" | b"with" | b"switch" | b"catch" => {
                self.last = Last::HeadKeyword;
            }
            // `for await (`
            b"await" if last == Last::HeadKeyword => self.last = Last::HeadKeyword,
            b"else" | b"do" | b"try" | b"finally" => {
                self.next = Next::Statement;
            }
            // Elsewhere it is a property's name
            b"case" if self.in_statements() => {
                self.next = Next::Operand;
                self.announce(Pending::Case);
            }
            // As a label
            b"default" if self.in_statements() => {
                self.next = Next::Operand;
                self.last = Last::Label;
            }
            b"function" => {
                let statement =
                    if let Last::Async { statement } = last { statement } else { statement };
                let body = if statement { Brace::Block } else { Brace::Function };
                self.announce(Pending::Body(body));
                self.last = Last::Function;
            }
            b"class" => {
                let body = if statement { Brace::Block } else { Brace::Object };
                self.announce(Pending::Body(body));
                self.last = Last::Class;
            }
            b"async" => self.last = Last::Async { statement },
            b"in" | b"instanceof" | b"typeof" | b"void" | b"delete" | b"new" | b"throw"
            | b"extends" | b"await" => {
                self.next = Next::Operand;
            }
            b"return" | b"yield" => {
                self.next = Next::Operand;
                self.last = Last::LineBound;
            }
            b"break" | b"continue" | b"debugger" => self.last = Last::LineBound,
            // Only between a `for`'s binding and its iterable; elsewhere it names a variable
            b"of" if !operand && self.stack.last() == Some(&Open::Head) => {
                self.next = Next::Operand;
            }
            // The label of a `break` or `continue`
            _ if last == Last::LineBound && !operand => self.last = Last::LineBound,
            _ if statement => self.last = Last::Label,
            _ => {}
        }
        end
    }

    fn jsx_text(&mut self, bytes: &[u8], i: usize) -> usize {
        let Some(at) = memchr2(b'<', b'{', &bytes[i..]) else { return bytes.len() };
        if bytes[i + at] == b'<' {
            self.stack.push(Open::JsxTag(Tag::Start));
        } else {
            self.jsx_expression();
        }
        i + at + 1
    }

    fn jsx_expression(&mut self) {
        self.stack.push(Open::Brace(Brace::Object));
        self.next = Next::Operand;
        self.last = Last::Other;
    }

    /// One token of a tag, a comment in it or a run of whitespace.
    fn jsx_tag(&mut self, line: &str, i: usize, tag: Tag) -> usize {
        let bytes = line.as_bytes();
        let b = bytes[i];
        let (len, word) = word_or_space(&line[i..]);
        if len > 0 && !word {
            return i + len;
        }
        let mut now = if tag == Tag::Start { Tag::Opening } else { tag };
        match (b, bytes.get(i + 1)) {
            (b'/', Some(b'/')) => return bytes.len(),
            (b'/', Some(b'*')) => {
                self.stack.push(Open::Comment);
                return i + 2;
            }
            (b'/', _) => now = if tag == Tag::Start { Tag::Closing } else { Tag::SelfClosing },
            (b'>', _) => {
                self.stack.pop();
                match now {
                    Tag::Start | Tag::Opening => self.stack.push(Open::JsxText),
                    Tag::SelfClosing => {}
                    // The element's text ends with it
                    Tag::Closing => {
                        self.stack.pop();
                    }
                }
                // For the JavaScript around the whole element
                self.next = Next::Operator;
                self.last = Last::Other;
                return i + 1;
            }
            _ => {}
        }
        if let Some(top) = self.stack.last_mut() {
            *top = Open::JsxTag(now);
        }
        match b {
            b'\'' | b'"' => self.stack.push(Open::JsxQuote(b)),
            b'{' => self.jsx_expression(),
            b'<' => self.stack.push(Open::JsxTag(Tag::Start)),
            _ => {}
        }
        i + len.max(1)
    }
}

/// Where a string's content from `i` ends: past its `quote`, or the end of the line;
/// `true` when a `\` before the line ending continues it.
fn string_end(bytes: &[u8], mut i: usize, quote: u8) -> (usize, bool) {
    while let Some(&b) = bytes.get(i) {
        match b {
            b'\\' if i + 1 == bytes.len() => return (i + 1, true),
            b'\\' => i += 2,
            _ if b == quote => return (i + 1, false),
            _ => i += 1,
        }
    }
    (bytes.len(), false)
}

/// They end a line for JavaScript, not for markdown.
const LINE_SEPARATORS: [char; 2] = ['\u{2028}', '\u{2029}'];

/// Where the `//` comment at `i` ends.
fn line_comment_end(line: &str, i: usize) -> usize {
    line[i..].find(LINE_SEPARATORS).map_or(line.len(), |at| i + at)
}

/// Where the regular expression at `i` ends, its flags included;
/// `None` when nothing closes it on the line.
fn regex_end(bytes: &[u8], i: usize) -> Option<usize> {
    let mut class = false;
    let mut p = i + 1;
    loop {
        match bytes.get(p)? {
            b'\\' => p += 1,
            b'[' => class = true,
            b']' => class = false,
            b'/' if !class => {
                let flags = bytes[p + 1..].iter().take_while(|b| b.is_ascii_alphanumeric()).count();
                return Some(p + 1 + flags);
            }
            _ => {}
        }
        p += 1;
    }
}

/// The byte length of the word (`true`) or the whitespace (`false`) at the start of `s`, 0 for neither.
fn word_or_space(s: &str) -> (usize, bool) {
    if s.starts_with(|c: char| c.is_ascii_punctuation() && !matches!(c, '_' | '$')) {
        return (0, false);
    }
    let rest = s.trim_start_matches(is_whitespace);
    if rest.len() < s.len() {
        return (s.len() - rest.len(), false);
    }
    // Any other non-ASCII character is an identifier's
    let ends = |c: char| {
        is_whitespace(c) || c.is_ascii() && !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$'))
    };
    let end = s.find(ends).unwrap_or(s.len());
    (end, end > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the code's `}` is, over as many lines as it takes.
    fn expression_end(code: &str) -> Option<usize> {
        let mut lexer = Lexer::new();
        let mut start = 0;
        code.split('\n').find_map(|line| {
            let end = lexer.line(line).map(|end| start + end);
            start += line.len() + 1;
            end
        })
    }

    /// `¦` marks the end each expression should have.
    #[test]
    fn ends_at_the_closing_brace() {
        for marked in [
            "a¦}",
            "¦}",
            "{a: {b: 1}}¦} }",
            "'}' + \"}\" + '\\'}'¦}",
            "'a\\\n}'¦}",
            "`}${{a: `}`}}}\n}`¦}",
            "`\\`}`¦}",
            "/* } */¦}",
            "a // }\n¦}",
            "/* '\n } */ b¦}",
            "/}/.test(a)¦}",
            "/[/}]/.test(a)¦}",
            "/\\/}/g¦}",
            "a / b¦} / c}",
            "a++ / b¦}/.test(a)}",
            "(a) / b¦}/.test(a)}",
            "1. / b¦}/.test(a)}",
            "a.if / b¦}/.test(a)}",
            "[a] / b¦}/}",
            "typeof /}/¦}",
            "() => { a ? b ? c : /d/u : {} / e }¦}/ }",
            "() => { if (a) {} /}/.test(b) }¦}",
            "() => { if (a) /}/.test(b) }¦}",
            "() => { if (a) {} else {} /`/.test(b) }¦} `",
            "() => { for (const a of /}/.exec(b)) {} }¦}",
            "(function() { {} /[}'\"]/.test(a) }) // \" }\n()¦}",
            "() => { a\n{} /}/.test(b) }¦}",
            "() => { a: {} /}/.test(b) }¦}",
            "() => { switch (a) { case b: {} /}/.test(b) } }¦}",
            "() => { switch (a) { case b ? c : {} / /}/: {} /}/.test(d) } }¦}",
            "() => { switch (a) { default: {} /}/.test(b) } }¦}",
            "() => { a?.5:b; a?.b; a ?? b; c: {} /}/.test(d) }¦}",
            "(function(a = class {}) {} / b)¦}/ }",
            "<a>'<\u{a0}/a>¦}",
            "<é ü=' '/>¦}",
            "{class: {} / b, function: {} / b, case: {} / b, default: {} / b}¦}/ }",
            "() => { switch (a) { case {} / b: {} /}/.test(c) } }¦}",
            "() => { function f(a = {}) {} /}/.test(b) }¦}",
            "() => { async function f() {} /}/.test(b) }¦}",
            "() => { class A extends B { c() {} } /}/.test(b) }¦}",
            "() => { const f = () => {}\n/}/.test(b) }¦}",
            "() => { const f = () => {}\n{} /}/.test(b) }¦}",
            "() => { try {} catch {} /}/.test(b) }¦}",
            "() => { for (;;) {} /}/.test(b) }¦}",
            "() => { return {} / b }¦}/ }",
            "() => { return\n{} /}/.test(b) }¦}",
            "() => { return // a\n/}/.test(b) }¦}",
            "function*() { yield\n{} /}/.test(b) }¦}",
            "() => { debugger\n/}/.test(b) }¦}",
            "() => { for (;;) { break\n/}/.test(b) } }¦}",
            "() => { a: for (;;) { break a\n/}/.test(b) } }¦}",
            "() => { return a\n/ b }¦}/ }",
            "() => { debugger\u{2028}/}/.test(b) }¦}",
            "{return: 1,\nbreak: {} / b, continue\n: {} / b}¦}/ }",
            "() => { a = {} / b }¦}/ }",
            "() => { a ? b : {} / c }¦}/ }",
            "() => { a = async function() {} / b }¦}/ }",
            "() => { a = class { b() {} } / c }¦}/ }",
            "{} / a¦}/ }",
            "{ a() {} } / b¦}/ }",
            "{ a() { b; {} /}/.test(c) } }¦}",
            "{ class() { {} /}/.test(a) } }¦}",
            "class { a() { b; {} /}/.test(c) } }¦}",
            "< a>'</ a > // '\n¦}",
            "a < b¦}</b>}",
            "1<<n¦}",
            "a< <b>'</b>¦}",
            "<a>it's } ` // /* {b}</a>¦}",
            "<a b='}\n' c={'}'} d=\"\\\" />¦}",
            "<><a /><b.c>'</b.c></>¦}",
            "<a b=<c>'</c>>'</a>¦}",
            "a ? <b>'</b> : <c />¦}",
            "() => { return <a>'</a> }¦}",
            "<a /* > ' */ b>'</a\n>¦}",
            "<a>{/* } */}'</a>¦}",
            "a\u{a0}/ b¦}/.c}",
            "a // \u{2028} ¦}",
        ] {
            assert_eq!(
                expression_end(&marked.split('¦').collect::<String>()),
                marked.find('¦'),
                "{marked:?}"
            );
        }
    }

    /// Whether each module can end after its last line.
    #[test]
    fn complete_modules() {
        let complete = |code: &str| {
            let mut lexer = Lexer::module();
            for line in code.split('\n') {
                assert_eq!(lexer.line(line), None, "{code:?}");
            }
            lexer.is_complete()
        };
        for code in [
            "import 'a'",
            "import a, {b} from \"a\" // c",
            "import a from 'a' with {type: 'json'}",
            "export {a, default as b}",
            "export * as a from 'a'",
            "export * as class from 'a'",
            "import {class as a, function as b} from 'a'",
            "export const a = async from => from",
            "export let {from} = from",
            "export const a = b",
            "export const {a, b: {c}} = d;",
            "export let a",
            "export const a = import('b')",
            "export default function f() { if (a) {} /`/.test(b) }",
            "export default f()",
            "export default a ? b : c",
            "export default async () => {}",
            "export async function* f() {}",
            "export class A extends B {}",
            "export const a = <b>it's</b>",
            "export type A = string",
            "export const a = 1\nexport const b = 2",
        ] {
            assert!(complete(code), "{code:?}");
        }
        for code in [
            "import",
            "import {a} from",
            "import {a}",
            "import a from 'a' with",
            "export",
            "export *",
            "export {a} from",
            "export const",
            "export const a =",
            "export const a = b +",
            "export const a = b.",
            "export const a = b ? c",
            "export const a = {",
            "export const a = `",
            "export const a = <b>",
            "export const a = () =>",
            "export const a = 1 /*",
            "export default",
            "export default function f()",
            "export class A",
            "export const a = 1\nimport b",
        ] {
            assert!(!complete(code), "{code:?}");
        }
    }

    #[test]
    fn unclosed() {
        for code in ["", "a", "{}", "`}", "'}", "/* }", "<a>}", "<a b='}", "(a", "// }"] {
            // A string ends with its line, so its `}` is not seen again
            assert_eq!(expression_end(code), None, "{code:?}");
        }
    }
}
