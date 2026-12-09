//! GFM autolink literals (`www.…`, `http[s]://…`, bare emails),
//! a port of micromark-extension-gfm-autolink-literal's state machine:
//! previous-character gates, the underscore rule for the domain's last two segments,
//! balanced-paren paths, and trailing-punctuation trimming via lookahead.

// Non-boundary breaks below use [`is_whitespace`]:
// micromark checks `markdownLineEndingOrSpace(code) || unicodeWhitespace(code)`,
// which is exactly JS `\s`, not Rust's `char::is_whitespace`.
use crate::syntax::unicode::{is_punctuation, is_whitespace};

/// Bytes a literal attempt is made at: the atext an email starts with
/// (`_` aside, which attention takes when the attempt fails).
pub const fn is_start(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')
}

/// Whether [`scan`] can match at byte `b`:
/// `http` / `www` start with their letter, anything else only an email (`try_email`).
pub const fn may_start(b: u8, try_email: bool) -> bool {
    try_email || matches!(b, b'h' | b'H' | b'w' | b'W')
}

/// Attempts a literal at `pos`, `prev` is the character before it.
/// `try_email`: whether `pos` is where an email may start ([`next_email_start`]), the only place one is tried.
/// Returns the end position.
pub fn scan(t: &str, pos: usize, prev: Option<char>, try_email: bool) -> Option<usize> {
    if try_email && let Some(end) = email(t, pos, prev) {
        return Some(end);
    }
    match t.as_bytes()[pos] {
        b'h' | b'H' => http(t, pos, prev),
        b'w' | b'W' => www(t, pos, prev),
        _ => None,
    }
}

/// The kind of an autolink literal.
///
/// Derived with the same disambiguation the parser used
/// (an `@`-run that scans as a full email wins over `www.`);
/// public so renderers/printers derive the href scheme identically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteralKind {
    /// `http://` / `https://`: the text already carries its scheme.
    Http,
    /// `www.…`: prepend `http://`.
    Www,
    /// Bare email: prepend `mailto:`.
    Email,
}

/// Classifies a matched autolink literal.
pub fn literal_kind(text: &str) -> LiteralKind {
    let b = text.as_bytes();
    // Byte-wise compare: domains accept non-ASCII,
    // so a `str` slice at 7/8 could split a character (`www.aa日x`) and panic.
    if b.len() >= 7 && b[..7].eq_ignore_ascii_case(b"http://")
        || b.len() >= 8 && b[..8].eq_ignore_ascii_case(b"https://")
    {
        return LiteralKind::Http;
    }
    if b.contains(&b'@') && email(text, 0, None) == Some(text.len()) {
        return LiteralKind::Email;
    }
    LiteralKind::Www
}

/// The bytes an email's local part is made of.
const fn is_atext(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.' | b'_')
}

/// The first position at or after `floor` where [`email`] may match, searching the `@`s from `from` on;
/// with the position past that `@`, to resume from.
/// An email's local part is the atext run right before an `@`, with no atext before it ([`email`]'s gate):
/// anywhere else it fails. A run reaching back past `floor` is cut there, where the gate rejects it.
pub fn next_email_start(t: &str, mut from: usize, floor: usize) -> Option<(usize, usize)> {
    let bytes = t.as_bytes();
    loop {
        let at = from + memchr::memchr(b'@', &bytes[from..])?;
        from = at + 1;
        let mut start = at;
        while start > floor && is_atext(bytes[start - 1]) {
            start -= 1;
        }
        if start < at {
            return Some((start, from));
        }
    }
}

fn char_at(t: &str, i: usize) -> Option<char> {
    t.get(i..).and_then(|s| s.chars().next())
}

fn email(t: &str, pos: usize, prev: Option<char>) -> Option<usize> {
    if prev.is_some_and(|c| c == '/' || u8::try_from(c).is_ok_and(is_atext)) {
        return None;
    }
    let bytes = t.as_bytes();
    let mut i = pos;
    while bytes.get(i).copied().is_some_and(is_atext) {
        i += 1;
    }
    if i == pos || bytes.get(i) != Some(&b'@') {
        return None;
    }
    i += 1;
    let (mut data, mut dot) = (false, false);
    loop {
        match bytes.get(i) {
            Some(b'.') => {
                // The dot joins the domain only when followed by more of it
                if !bytes.get(i + 1).copied().is_some_and(|b| b.is_ascii_alphanumeric()) {
                    break;
                }
                dot = true;
                i += 1;
            }
            Some(b'-' | b'_') => {
                data = true;
                i += 1;
            }
            Some(&b) if b.is_ascii_alphanumeric() => {
                data = true;
                i += 1;
            }
            _ => break,
        }
    }
    // The domain must end with a letter
    (data && dot && bytes.get(i - 1).copied().is_some_and(|b| b.is_ascii_alphabetic())).then_some(i)
}

fn www(t: &str, pos: usize, prev: Option<char>) -> Option<usize> {
    // micromark's `previousWww`: a few ASCII punctuation marks
    // or `markdownLineEndingOrSpace` (ASCII space/tab/line ending only, so NBSP blocks the link).
    if !matches!(prev, None | Some('(' | '*' | '_' | '[' | ']' | '~' | ' ' | '\t' | '\n')) {
        return None;
    }
    let bytes = t.as_bytes();
    let prefix = bytes.get(pos..pos + 4)?;
    if !prefix[..3].iter().all(|b| matches!(b, b'w' | b'W')) || prefix[3] != b'.' {
        return None;
    }
    let mut i = pos + 4;
    bytes.get(i)?;
    domain(t, &mut i)?;
    path(t, &mut i);
    Some(i)
}

fn http(t: &str, pos: usize, prev: Option<char>) -> Option<usize> {
    if prev.is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let bytes = t.as_bytes();
    let mut i = pos;
    while bytes.get(i).copied().is_some_and(|b| b.is_ascii_alphabetic()) && i - pos < 5 {
        i += 1;
    }
    if !t[pos..i].eq_ignore_ascii_case("http") && !t[pos..i].eq_ignore_ascii_case("https") {
        return None;
    }
    if t.get(i..i + 3) != Some("://") {
        return None;
    }
    i += 3;
    let next = char_at(t, i)?;
    // micromark's `afterProtocol`: ASCII controls only (`asciiControl`)
    if is_whitespace(next) || next.is_ascii_control() || is_punctuation(next) {
        return None;
    }
    domain(t, &mut i)?;
    path(t, &mut i);
    Some(i)
}

/// Domain run;
/// fails on an underscore in the last two dot-separated segments
/// or when nothing substantial was consumed.
fn domain(t: &str, i: &mut usize) -> Option<()> {
    let (mut underscore_last, mut underscore_prev, mut seen) = (false, false, false);
    let mut not_trail_until = 0;
    while let Some(c) = char_at(t, *i) {
        match c {
            '.' | '_' => {
                if *i >= not_trail_until {
                    match trail_check(t, *i) {
                        Ok(()) => break,
                        Err(scanned_to) => not_trail_until = scanned_to,
                    }
                }
                if c == '_' {
                    underscore_last = true;
                } else {
                    underscore_prev = underscore_last;
                    underscore_last = false;
                }
                *i += 1;
            }
            c if is_whitespace(c) => break,
            c if c != '-' && is_punctuation(c) => break,
            c => {
                seen = true;
                *i += c.len_utf8();
            }
        }
    }
    (!underscore_prev && !underscore_last && seen).then_some(())
}

/// Path run: parens balance;
/// a trail-class character ends the path when everything after it (to whitespace/EOF/`<`) is trail.
fn path(t: &str, i: &mut usize) {
    let (mut open, mut close) = (0usize, 0usize);
    let mut not_trail_until = 0;
    while let Some(c) = char_at(t, *i) {
        match c {
            '(' => {
                open += 1;
                *i += 1;
            }
            ')' if close < open => {
                close += 1;
                *i += 1;
            }
            '!' | '"' | '&' | '\'' | ')' | '*' | ',' | '.' | ':' | ';' | '<' | '?' | ']' | '_'
            | '~' => {
                if *i >= not_trail_until {
                    match trail_check(t, *i) {
                        Ok(()) => break,
                        Err(scanned_to) => not_trail_until = scanned_to,
                    }
                }
                if c == ')' {
                    close += 1;
                }
                *i += 1;
            }
            c if is_whitespace(c) => break,
            c => *i += c.len_utf8(),
        }
    }
}

/// Whether everything from `i` to whitespace/EOF/`<` is trailing punctuation (and thus not part of the link).
/// `Err` carries how far the scan reached.
/// Failed check fails identically for every trail-class position before that point,
/// so callers memoize it to stay linear on long punctuation runs.
/// (The `&…;` shape trims regardless of whether it names a real entity — deliberately unlike `decode::entity`.)
fn trail_check(t: &str, mut i: usize) -> Result<(), usize> {
    let bytes = t.as_bytes();
    loop {
        let Some(c) = char_at(t, i) else { return Ok(()) };
        match c {
            '<' => return Ok(()),
            c if is_whitespace(c) => return Ok(()),
            '!' | '"' | '\'' | ')' | '*' | ',' | '.' | ':' | ';' | '?' | '_' | '~' => i += 1,
            '&' => {
                i += 1;
                let run = bytes[i..].iter().take_while(|b| b.is_ascii_alphabetic()).count();
                if run == 0 || bytes.get(i + run) != Some(&b';') {
                    return Err(i + run);
                }
                i += run + 1;
            }
            ']' => {
                i += 1;
                match char_at(t, i) {
                    None | Some('(' | '[') => return Ok(()),
                    Some(c) if is_whitespace(c) => return Ok(()),
                    _ => {}
                }
            }
            _ => return Err(i),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At an email candidate (the tokenizer's gate)
    fn scan(t: &str, pos: usize, prev: Option<char>) -> Option<usize> {
        super::scan(t, pos, prev, true)
    }

    #[test]
    fn literal_kinds() {
        assert_eq!(literal_kind("http://x.y"), LiteralKind::Http);
        assert_eq!(literal_kind("HTTPS://x.y"), LiteralKind::Http);
        assert_eq!(literal_kind("www.x.y"), LiteralKind::Www);
        assert_eq!(literal_kind("a@b.cd"), LiteralKind::Email);
        assert_eq!(literal_kind("www.aa日x"), LiteralKind::Www, "non-ASCII must not panic");
    }

    #[test]
    fn scans_with_trailing_punctuation_trimmed() {
        assert_eq!(scan("www.x.y.", 0, None), Some(7));
        assert_eq!(scan("http://x.y/p(q)", 0, None), Some(15));
        assert_eq!(scan("http://x.y/p)", 0, None), Some(12), "unbalanced paren excluded");
        assert_eq!(scan("a@b.cd,", 0, None), Some(6));
        assert_eq!(super::scan("a@b.cd", 0, None, false), None, "no email off a candidate");
    }

    #[test]
    fn previous_character_gates() {
        assert_eq!(scan("www.x.y", 0, Some(' ')), Some(7));
        assert_eq!(scan("www.x.y", 0, Some('_')), Some(7), "micromark's `previousWww` admits `_`");
        assert_eq!(scan("www.x.y", 0, Some('a')), None);
        assert_eq!(scan("www.x.y", 0, Some('\u{A0}')), None, "NBSP is not a markdown space");
        assert_eq!(scan("http://x.y", 0, Some('a')), None);
        assert_eq!(scan("http://x.y", 0, Some('1')), Some(10));
        assert_eq!(scan("a@b.cd", 0, Some('/')), None);
        assert_eq!(scan("a@b.cd", 0, Some('.')), None, "atext before an email is part of it");
    }

    #[test]
    fn no_match_where_may_start_rejects() {
        for b in (0..0x80u8).filter(|&b| !may_start(b, false)) {
            for rest in ["ttp://x.y", "ww.x.y", "@b.cd"] {
                let t = format!("{}{rest}", char::from(b));
                assert_eq!(super::scan(&t, 0, None, false), None, "{t:?}");
            }
        }
    }

    #[test]
    fn starts_are_atext_but_underscore() {
        for b in 0..=u8::MAX {
            assert_eq!(is_start(b), b != b'_' && is_atext(b), "{b}");
        }
    }

    #[test]
    fn emails_start_only_at_candidates() {
        // The tokenizer tries an email nowhere else
        for t in [
            "a@b.cd",
            "x a.b+c@d.ef",
            "a@b@c.de",
            "日a@b.cd",
            "_a@b.cd",
            "/a@b.cd x@y.zz",
            "@a@b.cd",
        ] {
            for pos in (0..t.len()).filter(|&p| t.is_char_boundary(p)) {
                if email(t, pos, t[..pos].chars().next_back()).is_some() {
                    assert_eq!(
                        next_email_start(t, 0, pos).map(|(s, _)| s),
                        Some(pos),
                        "{t:?} at {pos}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_start_after_an_ascii_letter() {
        // The tokenizer skips the rest of a word on this
        for t in ["http://x.y", "HTTPS://x.y", "www.x.y", "a@b.cd", "+a@b.cd"] {
            assert_eq!(scan(t, 0, Some('a')), None, "{t}");
            assert_eq!(scan(t, 0, Some('Z')), None, "{t}");
        }
    }
}
