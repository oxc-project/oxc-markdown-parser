//! The `{…}` attributes of a text (`:name[label]{…}`) or leaf (`::name[label]{…}`) directive.
//!
//! Neither directive is a construct here. But MDX would read its attributes as an expression,
//! and `{name="star"}` is one (an assignment): formatted, it is no attribute anymore.
//! The grammar is micromark-extension-directive's, so what it would not read as attributes stays an expression
//! (but for the leaf form in a heading or a cell, see [`attributes`]).

use crate::syntax::unicode::{is_punctuation, is_whitespace};

/// Brackets nested in a label, at most (micromark's limit); it also bounds the scan back to the label's `[`.
const MAX_NESTED: usize = 32;

/// The attributes starting at `at` (a `{`) in `text`, when a directive's name or label is right before them:
/// where the directive's marker is, and where they end.
/// `text` is a leaf's logical text, its lines joined with `\n`;
/// that of a heading or a cell looks like a line of its own too, where the leaf form has no meaning,
/// but keeping its braces as written does no harm.
pub fn attributes(text: &str, at: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let colon = name_colon(text, at)?;
    if escaped(bytes, colon) {
        return None;
    }
    // A `:` before the marker, not escaped, leaves only the leaf form: two of them, alone on their line
    if colon == 0 || bytes[colon - 1] != b':' || escaped(bytes, colon - 1) {
        return Some((colon, scan_attributes(text, at, false)?));
    }
    let before = text[..colon - 1].trim_end_matches([' ', '\t']);
    if !(before.is_empty() || before.ends_with('\n')) || text[colon..at].contains('\n') {
        return None;
    }
    let end = scan_attributes(text, at, true)?;
    let after = text[end..].trim_start_matches([' ', '\t']);
    (after.is_empty() || after.starts_with('\n')).then_some((colon - 1, end))
}

/// Whether an odd run of `\` is right before `p`.
fn escaped(bytes: &[u8], p: usize) -> bool {
    bytes[..p].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}

/// The `:` of the directive whose name, and label if any, end at `at`.
fn name_colon(text: &str, at: usize) -> Option<usize> {
    let end = if text[..at].ends_with(']') { label_start(text, at)? } else { at };
    let before = text[..end].trim_end_matches(is_name_char);
    let name = &text[before.len()..end];
    let edge = ['-', '_'];
    (!name.is_empty() && !name.starts_with(edge) && !name.ends_with(edge) && before.ends_with(':'))
        .then(|| before.len() - 1)
}

/// A character of a directive's name, or of an attribute's (which may also hold `.` and `:`).
fn is_name_char(c: char) -> bool {
    matches!(c, '-' | '_') || !is_whitespace(c) && !is_punctuation(c)
}

/// The `[` of the label whose `]` is right before `end`: brackets balance in it, escaped ones aside.
fn label_start(text: &str, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if escaped(bytes, end - 1) {
        return None;
    }
    let mut depth = 0usize;
    for p in (0..end).rev() {
        if !matches!(bytes[p], b'[' | b']') || escaped(bytes, p) {
            continue;
        }
        if bytes[p] == b']' {
            depth += 1;
            if depth > MAX_NESTED + 1 {
                return None;
            }
        } else {
            depth -= 1;
            if depth == 0 {
                return Some(p);
            }
        }
    }
    None
}

/// `{#id .class name name=value name="value"}`, past its `}`.
fn scan_attributes(text: &str, at: usize, leaf: bool) -> Option<usize> {
    let mut rest = text[at..].strip_prefix('{')?;
    let is_ws = |c: char| matches!(c, ' ' | '\t') || c == '\n' && !leaf;
    let ends_value = |c: char| c == '}' || matches!(c, ' ' | '\t' | '\n');
    let bad = |c: char| matches!(c, '"' | '\'' | '<' | '=' | '>' | '`');
    // The run up to where a value without quotes ends, unless a character it cannot hold comes first
    let value = |s: &str, stops: &dyn Fn(char) -> bool| {
        let end = s.find(|c| stops(c) || bad(c))?;
        (end > 0 && stops(s[end..].chars().next()?)).then_some(end)
    };
    loop {
        rest = rest.trim_start_matches(is_ws);
        let first = rest.chars().next()?;
        match first {
            '}' => return Some(text.len() - rest.len() + 1),
            '#' | '.' => {
                let end = value(&rest[1..], &|c| ends_value(c) || matches!(c, '#' | '.'))?;
                rest = &rest[1 + end..];
            }
            _ => {
                if !is_name_char(first) {
                    return None;
                }
                let end = rest.find(|c| !is_name_char(c) && !matches!(c, '.' | ':'))?;
                rest = &rest[end..];
                let Some(after) = rest.trim_start_matches(is_ws).strip_prefix('=') else {
                    continue;
                };
                rest = after.trim_start_matches(is_ws);
                match rest.chars().next()? {
                    quote @ ('"' | '\'') => {
                        let end = rest[1..].find(|c| c == quote || leaf && c == '\n')?;
                        rest = rest[1 + end..].strip_prefix(quote)?;
                        if !rest.starts_with(ends_value) {
                            return None;
                        }
                    }
                    _ => rest = &rest[value(rest, &ends_value)?..],
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `¦` marks the end of the attributes at the first `{`; without one there are none.
    #[test]
    fn finds_attributes() {
        for marked in [
            ":a{}¦",
            ":icon{name=\"star}\" x}¦ y",
            "x:a{.b#c.d}¦",
            ":a[b [c] \\]]{d = e f='g\nh'}¦}",
            ":a{b\nc}¦",
            ":日本-語{a:b.c=d/e}¦",
            "12:30{x}¦",
            "\\::a{b}¦",
            "x\n ::a[b]{c}¦ \ny",
            // Not a directive's
            "a {b}",
            ":a {b}",
            ":{b}",
            ":-a{b}",
            ":a-{b}",
            "\\:a{b}",
            "x ::a{b}",
            "::a{b} x",
            "::a{b\nc}",
            "::a[b\nc]{d}",
            ":a[]\\]{b}",
            ":::a{b}",
            "a]{b}",
            // Not attributes
            ":a{b + c}",
            ":a{b(c)}",
            ":a{{b: c}}",
            ":a{b=}",
            ":a{b=\"c\"d}",
            ":a{b=c\"d\"}",
            ":a{.}",
            ":a{b",
        ] {
            let text = marked.split('¦').collect::<String>();
            let at = text.find('{').unwrap();
            assert_eq!(attributes(&text, at).map(|(_, end)| end), marked.find('¦'), "{marked:?}");
        }
    }

    #[test]
    fn label_nesting() {
        for (n, found) in [(MAX_NESTED, true), (MAX_NESTED + 1, false)] {
            let text = format!(":a[{}{}]{{b}}", "[".repeat(n), "]".repeat(n));
            assert_eq!(attributes(&text, text.len() - 3).is_some(), found, "{n}");
        }
    }
}
