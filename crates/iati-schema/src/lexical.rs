// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::Kind;

pub fn space(c: char) -> bool {
    matches!(c, ' ' | '\r' | '\n' | '\t')
}
pub fn xml_char(c: char) -> bool {
    matches!(c,'\t'|'\n'|'\r'|'\u{20}'..='\u{d7ff}'|'\u{e000}'..='\u{fffd}'|'\u{10000}'..='\u{10ffff}')
}
pub use crate::syntax::{name_char, qname};
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|x| x.is_ascii_digit())
}
fn two(s: &str) -> Option<u8> {
    if s.len() == 2 && digits(s) {
        s.parse().ok()
    } else {
        None
    }
}
fn time(data: &str) -> Option<()> {
    let (whole, fraction) = data
        .split_once('.')
        .map_or((data, None), |(a, b)| (a, Some(b)));
    if fraction.is_some_and(|f| !digits(f)) {
        return None;
    }
    let mut hms = whole.split(':');
    let h = two(hms.next()?)?;
    let m = two(hms.next()?)?;
    let s = two(hms.next()?)?;
    let midnight =
        h == 24 && m == 0 && s == 0 && fraction.is_none_or(|f| f.bytes().all(|b| b == b'0'));
    (hms.next().is_none() && ((h < 24 && m < 60 && s < 60) || midnight)).then_some(())
}
fn civil(s: &str, with_time: bool) -> Option<()> {
    if !s.is_ascii() {
        return None;
    }
    let s = s.strip_prefix('-').unwrap_or(s);
    let base = if let Some(b) = s.strip_suffix('Z') {
        b
    } else if s.len() >= 16 && matches!(s.as_bytes()[s.len() - 6], b'+' | b'-') {
        let (main, zone) = s.split_at(s.len() - 6);
        let (h, m) = zone[1..].split_once(':')?;
        let (h, m) = (two(h)?, two(m)?);
        if h > 14 || m > 59 || (h == 14 && m != 0) {
            return None;
        }
        main
    } else {
        s
    };
    let date = if with_time {
        let (d, t) = base.split_once('T')?;
        time(t)?;
        d
    } else {
        base
    };
    let (year, md) = date.split_once('-')?;
    if year.len() < 4
        || (year.len() > 4 && year.starts_with('0'))
        || !digits(year)
        || year.bytes().all(|b| b == b'0')
    {
        return None;
    }
    let (m, d) = md.split_once('-')?;
    let (m, d) = (two(m)?, two(d)?);
    // Calendar recurrence is 400 years. Retain arbitrary-length XSD years in the model.
    let y: u16 = year[year.len() - 4..].parse().ok()?;
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (d > 0 && d <= last).then_some(())
}

pub fn valid(k: Kind, s: &str) -> bool {
    let v = s.trim_matches(space);
    let abs = v.strip_prefix(['+', '-']).unwrap_or(v);
    match k {
        Kind::Any | Kind::Text | Kind::Uri => true,
        Kind::Boolean => matches!(v, "true" | "false" | "1" | "0"),
        Kind::Decimal => {
            if let Some((a, b)) = abs.split_once('.') {
                (!a.is_empty() || !b.is_empty())
                    && (a.is_empty() || digits(a))
                    && (b.is_empty() || digits(b))
            } else {
                digits(abs)
            }
        }
        Kind::Int => digits(abs) && v.parse::<i32>().is_ok(),
        Kind::PositiveInteger => {
            digits(abs) && !v.starts_with('-') && abs.bytes().any(|b| b != b'0')
        }
        Kind::NonNegativeInteger => {
            digits(abs) && (!v.starts_with('-') || abs.bytes().all(|b| b == b'0'))
        }
        Kind::Date | Kind::DateTime => civil(v, k == Kind::DateTime).is_some(),
        Kind::NmToken => !v.is_empty() && v.chars().all(|c| c == ':' || name_char(c)),
        Kind::Language => {
            s.is_empty()
                || v.split('-').enumerate().all(|(i, p)| {
                    (1..=8).contains(&p.len())
                        && p.bytes()
                            .all(|b| b.is_ascii_alphabetic() || i > 0 && b.is_ascii_digit())
                })
        }
    }
}
