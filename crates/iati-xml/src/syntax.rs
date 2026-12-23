// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Shared XML 1.0 token checks. The projection ships the same module so it
//! can be used without the full schema. scripts/check.sh verifies parity.
use std::borrow::Cow;

// quick-xml exposes raw quoted bytes and may accept adjacent attributes.
// Scan once, without recursion or scratch allocations. A declaration is a
// closed, ordered sequence of pseudo-attributes, never a general start tag.
pub fn attributes(mut raw: &[u8], declaration: bool) -> bool {
    fn trim(s: &[u8]) -> &[u8] {
        let i = s
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
            .count();
        &s[i..]
    }
    let mut state = 0;
    while !raw.is_empty() {
        let s = trim(raw);
        if s.len() == raw.len() {
            return false;
        }
        if s.is_empty() {
            break;
        }
        let Some(end) = s
            .iter()
            .position(|c| matches!(c, b'=' | b' ' | b'\t' | b'\n' | b'\r'))
        else {
            return false;
        };
        let key = &s[..end];
        let Some(rest) = trim(&s[end..]).strip_prefix(b"=") else {
            return false;
        };
        let [quote @ (b'\'' | b'"'), rest @ ..] = trim(rest) else {
            return false;
        };
        let Some(end) = rest.iter().position(|b| b == quote) else {
            return false;
        };
        if declaration {
            state = match (state, key, &rest[..end]) {
                (0, b"version", b"1.0") => 1,
                (1, b"encoding", v)
                    if v.first().is_some_and(u8::is_ascii_alphabetic)
                        && v.iter()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(b)) =>
                {
                    2
                }
                (1 | 2, b"standalone", b"yes" | b"no") => 3,
                _ => return false,
            };
        }
        raw = &rest[end + 1..];
    }
    !declaration || state != 0
}

pub fn attribute(raw: &str) -> Result<Cow<'_, str>, quick_xml::escape::EscapeError> {
    if raw.contains(['\r', '\n', '\t']) {
        let s = raw.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
        return Ok(Cow::Owned(quick_xml::escape::unescape(&s)?.into_owned()));
    }
    quick_xml::escape::unescape(raw)
}

fn start(c: char) -> bool {
    matches!(c,'A'..='Z'|'a'..='z'|'_'|'\u{c0}'..='\u{d6}'|'\u{d8}'..='\u{f6}'|'\u{f8}'..='\u{2ff}'|'\u{370}'..='\u{37d}'|'\u{37f}'..='\u{1fff}'|'\u{200c}'..='\u{200d}'|'\u{2070}'..='\u{218f}'|'\u{2c00}'..='\u{2fef}'|'\u{3001}'..='\u{d7ff}'|'\u{f900}'..='\u{fdcf}'|'\u{fdf0}'..='\u{fffd}'|'\u{10000}'..='\u{effff}')
}
pub fn name_char(c: char) -> bool {
    start(c)
        || matches!(c, '-'|'.'|'0'..='9'|'\u{b7}'|'\u{300}'..='\u{36f}'|'\u{203f}'..='\u{2040}')
}
pub fn qname(s: &str) -> bool {
    // IATI names are ASCII, so decide those in one pass over the bytes.
    let (mut colons, mut first) = (0, true);
    for byte in s.bytes() {
        match byte {
            b':' if first || colons == 1 => return false,
            b':' => (colons, first) = (1, true),
            b'A'..=b'Z' | b'a'..=b'z' | b'_' => first = false,
            b'-' | b'.' | b'0'..=b'9' if !first => {}
            0x80.. => return qname_any(s),
            _ => return false,
        }
    }
    !first
}
/// The same rule for names with characters beyond ASCII.
fn qname_any(s: &str) -> bool {
    s.matches(':').count() <= 1
        && s.split(':').all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(start) && chars.all(name_char)
        })
}

pub const XML: &str = "http://www.w3.org/XML/1998/namespace";
pub const XMLNS: &str = "http://www.w3.org/2000/xmlns/";
pub fn valid_declaration(k: &str, value: &str) -> bool {
    k != "xmlns:xmlns"
        && (k == "xmlns" || !value.is_empty())
        && value.len() <= 4096
        && value != XMLNS
        && (k == "xmlns:xml") == (value == XML)
}

#[cfg(test)]
mod tests {
    use super::{qname, qname_any};

    #[test]
    fn the_single_pass_name_check_agrees_with_the_general_rule() {
        let names = [
            "code",
            "iso-date",
            "value-date",
            "xml:lang",
            "xmlns:iati-extra",
            "_x",
            "a.b",
            "A1",
            "",
            ":",
            "a:",
            ":a",
            "a:b:c",
            "a::b",
            "1a",
            "-a",
            ".a",
            "a:1",
            "a:-b",
            "a b",
            "a<b",
            "a=b",
            "a\u{0}",
            "é",
            "été",
            "a:é",
            "é:a",
            "aé",
            "a·b",
            "·a",
            "é:",
            "a:b:é",
            "1é",
            "a é",
            "名前",
            "x:名前",
            "a\u{300}",
            "\u{300}a",
        ];
        for name in names {
            assert_eq!(qname(name), qname_any(name), "{name:?}");
        }
        // Every pair of the characters that matter, so no state is missed.
        let alphabet = ['a', 'Z', '_', '1', '-', '.', ':', ' ', 'é', '·'];
        for a in alphabet {
            for b in alphabet {
                for c in alphabet {
                    for d in alphabet {
                        let name: String = [a, b, c, d].iter().collect();
                        assert_eq!(qname(&name), qname_any(&name), "{name:?}");
                    }
                }
            }
        }
        assert!(qname("xml:lang") && qname("iso-date") && !qname("a:b:c") && !qname(""));
    }
}
