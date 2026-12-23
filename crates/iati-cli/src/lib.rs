// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Library behind the `iati` command.
//!
//! The command is a thin layer over the published crates. [`totals`] answers a
//! question directly from XML. [`dataset`] writes a Parquet dataset that SQL engines
//! and dataframes read without any Rust, and replaces one publication at a time.
pub mod dataset;
pub mod input;
pub mod manifest;
pub mod rows;
pub mod sample;
pub mod sql;
pub mod totals;

/// The sources this executable was built from: `commit:` and the revision of a
/// release, or `source:` and a digest of the source files of any other build.
/// A dataset records it, and rows from one build are never mixed with another's.
pub const BUILD: &str = env!("IATI_BUILD");

/// A failure with a stable process exit code.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The request cannot be carried out as written. Exit code 2.
    #[error("{0}")]
    Usage(String),
    /// At least one input was refused and nothing was published for it. Exit code 3.
    #[error("{0}")]
    Rejected(String),
    /// The destination cannot be used safely, or failed verification. Exit code 4.
    #[error("{0}")]
    Destination(String),
    /// Reading or writing failed. Exit code 1.
    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
}
impl Error {
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Io { .. } => 1,
            Error::Usage(_) => 2,
            Error::Rejected(_) => 3,
            Error::Destination(_) => 4,
        }
    }
    /// Attach what was being read or written to an I/O failure.
    pub fn io(context: impl std::fmt::Display) -> impl FnOnce(std::io::Error) -> Error {
        let context = context.to_string();
        move |source| Error::Io { context, source }
    }
}
pub type Result<T> = std::result::Result<T, Error>;

/// Text taken from a publication or a file name, made safe to show on a terminal.
///
/// A control character could move the cursor, recolour the screen or start a line
/// that looks like the command's own. A direction mark or override could reorder
/// what is shown, and a Unicode line separator could break a line. Each is written
/// out as an escape such as `\u{9b}`, so nothing is hidden.
pub fn printable(text: &str) -> std::borrow::Cow<'_, str> {
    let unsafe_char = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{061c}'
                    | '\u{200e}'
                    | '\u{200f}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
            )
    };
    if !text.contains(unsafe_char) {
        return text.into();
    }
    let mut shown = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if unsafe_char(c) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    shown.into()
}

/// Longest reason kept for a refused publication.
const REASON: usize = 600;

/// A reason short enough to print and to store. A publisher controls the
/// identifier inside it, and one identifier can be megabytes long. The start says
/// where reading stopped and the end says why, so the middle is what goes.
pub fn concise(reason: String) -> String {
    if reason.chars().count() <= REASON {
        return reason;
    }
    let head: String = reason.chars().take(REASON / 2).collect();
    let skip = reason.chars().count() - REASON / 2;
    let tail: String = reason.chars().skip(skip).collect();
    format!("{head} … {tail}")
}

/// Render units of 10^-12 as a plain decimal without trailing zeros.
pub fn decimal_text(units: i128) -> String {
    const SCALE: u128 = 1_000_000_000_000;
    let (whole, part) = (units.unsigned_abs() / SCALE, units.unsigned_abs() % SCALE);
    let sign = if units < 0 { "-" } else { "" };
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let part = format!("{part:012}");
    format!("{sign}{whole}.{}", part.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_reason_keeps_where_and_why() {
        let short = "byte 12: missing value-date".to_owned();
        assert_eq!(super::concise(short.clone()), short);
        let long = format!("activity 3 ({}): missing code", "é".repeat(5000));
        let kept = super::concise(long.clone());
        assert!(kept.chars().count() < 700, "{}", kept.chars().count());
        assert!(kept.starts_with("activity 3 (é"));
        assert!(kept.ends_with("é): missing code"));
        assert!(kept.contains(" … "));
    }
    #[test]
    fn marks_that_reorder_or_break_a_line_are_shown() {
        for hidden in [
            '\u{9b}', '\u{202e}', '\u{200f}', '\u{061c}', '\u{2028}', '\u{2029}',
        ] {
            let shown = super::printable(&format!("a{hidden}b")).into_owned();
            assert_eq!(shown, format!("a\\u{{{:x}}}b", hidden as u32));
        }
        assert_eq!(
            super::printable("Côte d’Ivoire, 100 %"),
            "Côte d’Ivoire, 100 %"
        );
    }
    #[test]
    fn decimal_text_is_exact_and_minimal() {
        for (units, text) in [
            (0, "0"),
            (1, "0.000000000001"),
            (-1, "-0.000000000001"),
            (100_000_000_000_000, "100"),
            (-20_500_000_000_000, "-20.5"),
            (i128::from(u64::MAX) * 1_000_000, "18446744073709.551615"),
        ] {
            assert_eq!(super::decimal_text(units), text);
        }
    }
}
