// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! How a published code is read before it is compared or grouped.
use iati_types::{Transaction, TxType};
use std::borrow::Cow;

/// White space as XML defines it. Nothing else is ever removed from a code.
const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// The reading of a published code.
///
/// A publisher sometimes writes a code with white space around it, such as
/// `code="3 "`. The standard types these attributes as strings, so `"3 "` is not
/// the code `3`. Both readings are defensible and they give different totals, so
/// the choice is explicit. The default changes nothing.
///
/// ```
/// use iati_transform::Codes;
/// assert_eq!(Codes::AsPublished.read("3 "), "3 ");
/// assert_eq!(Codes::Trimmed.read("3 "), "3");
/// assert!(Codes::padded("3 ") && !Codes::padded("3"));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Codes {
    /// Exactly as published. `"3 "` and `"3"` are different codes.
    #[default]
    AsPublished,
    /// Without surrounding XML white space. `"3 "` is read as `"3"`.
    Trimmed,
}

impl Codes {
    pub const ALL: [Codes; 2] = [Codes::AsPublished, Codes::Trimmed];

    /// Stable name for settings, manifests and command lines.
    pub fn as_str(self) -> &'static str {
        match self {
            Codes::AsPublished => "as-published",
            Codes::Trimmed => "trimmed",
        }
    }

    /// The code this policy compares and groups.
    pub fn read(self, published: &str) -> &str {
        match self {
            Codes::AsPublished => published,
            Codes::Trimmed => published.trim_matches(SPACE),
        }
    }

    /// True when the two policies read this code differently.
    pub fn padded(published: &str) -> bool {
        published.trim_matches(SPACE).len() != published.len()
    }

    /// The transaction type under this policy, or `None` when the code is not one
    /// of the standard's types. A known type always stays what it is.
    pub fn kind(self, transaction: &Transaction) -> Option<TxType> {
        if transaction.validate_code().is_err() {
            return None;
        }
        match (transaction.tx_type, &transaction.details.raw_type) {
            (TxType::Unknown(_), Some(raw)) if self == Codes::Trimmed && Codes::padded(raw) => {
                match self.read(raw).parse() {
                    Ok(TxType::Unknown(_)) | Err(_) => None,
                    Ok(kind) => Some(kind),
                }
            }
            (TxType::Unknown(_), _) => None,
            (kind, _) => Some(kind),
        }
    }

    /// The transaction type code under this policy, as text.
    pub fn type_code(self, transaction: &Transaction) -> Cow<'_, str> {
        match (transaction.tx_type, &transaction.details.raw_type) {
            (TxType::Unknown(_), Some(raw)) => Cow::Borrowed(self.read(raw)),
            (kind, _) => Cow::Owned(kind.to_string()),
        }
    }
}

impl std::fmt::Display for Codes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Codes {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Codes::ALL
            .into_iter()
            .find(|policy| policy.as_str() == text)
            .ok_or_else(|| format!("unknown codes policy {text:?}: use as-published or trimmed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iati_types::{Money, NaiveDate};
    use rust_decimal::Decimal;

    fn transaction(code: &str) -> Transaction {
        let day = NaiveDate::from_ymd_opt(2020, 1, 2).unwrap();
        let mut t = Transaction::new(TxType::Unknown(0), day, Money::new(Decimal::ONE));
        t.set_code(code).unwrap();
        t
    }

    #[test]
    fn only_xml_white_space_at_the_ends_is_removed() {
        for (published, trimmed) in [
            ("3", "3"),
            ("3 ", "3"),
            (" 3", "3"),
            ("\t3\r\n", "3"),
            ("1 1", "1 1"),
            // A no-break space is not XML white space and stays visible.
            ("3\u{a0}", "3\u{a0}"),
            ("", ""),
        ] {
            assert_eq!(Codes::AsPublished.read(published), published);
            assert_eq!(Codes::Trimmed.read(published), trimmed);
            assert_eq!(
                Codes::padded(published),
                published != trimmed,
                "{published:?}"
            );
        }
    }

    #[test]
    fn a_padded_type_is_unknown_as_published_and_known_when_trimmed() {
        let padded = transaction("3 ");
        assert_eq!(padded.tx_type, TxType::Unknown(0));
        assert_eq!(Codes::AsPublished.kind(&padded), None);
        assert_eq!(Codes::Trimmed.kind(&padded), Some(TxType::Disbursement));
        assert_eq!(Codes::AsPublished.type_code(&padded), "3 ");
        assert_eq!(Codes::Trimmed.type_code(&padded), "3");

        // A clean code reads the same under both policies.
        let clean = transaction("11");
        for policy in Codes::ALL {
            assert_eq!(policy.kind(&clean), Some(TxType::IncomingCommitment));
            assert_eq!(policy.type_code(&clean), "11");
        }
        // Trimming never invents a type: other text and other numbers stay unknown.
        for code in ["X", " X ", "99", " 99", "03", "3\u{a0}", "0 "] {
            let other = transaction(code);
            for policy in Codes::ALL {
                assert_eq!(policy.kind(&other), None, "{code:?}");
            }
            assert_eq!(Codes::AsPublished.type_code(&other), code);
        }
        assert_eq!(Codes::Trimmed.type_code(&transaction(" 99")), "99");
    }

    #[test]
    fn names_round_trip() {
        for policy in Codes::ALL {
            assert_eq!(policy.as_str().parse::<Codes>(), Ok(policy));
            assert_eq!(policy.to_string(), policy.as_str());
        }
        assert!("trim".parse::<Codes>().is_err());
        assert_eq!(Codes::default(), Codes::AsPublished);
    }
}
