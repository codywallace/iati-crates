// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use chrono::NaiveDate;
use rust_decimal::Decimal;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum FieldError {
    #[error("invalid currency {0:?}")]
    Currency(String),
    #[error("missing currency")]
    MissingCurrency,
    #[error("invalid or unrepresentable decimal {0:?}")]
    Decimal(String),
    #[error("invalid ISO civil date {0:?}")]
    Date(String),
    #[error("invalid or empty identifier")]
    Identifier,
    #[error("unsupported transaction type {0:?}")]
    TxType(String),
}

/// Normalised ISO code. Use `parse` for checked input. Legacy `From` values
/// are checked again at the financial boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(Serialize))]
pub struct CurrencyCode(String);
impl CurrencyCode {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn validate(&self) -> Result<(), FieldError> {
        if self.0.len() == 3
            && self.0.bytes().all(|b| b.is_ascii_uppercase())
            && CODES.binary_search(&self.as_str()).is_ok()
        {
            Ok(())
        } else {
            Err(FieldError::Currency(self.0.clone()))
        }
    }
}
impl From<&str> for CurrencyCode {
    fn from(s: &str) -> Self {
        Self(s.to_ascii_uppercase())
    }
}
impl From<String> for CurrencyCode {
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}
impl FromStr for CurrencyCode {
    type Err = FieldError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let c = Self::from(s);
        c.validate()?;
        Ok(c)
    }
}
impl std::fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
#[cfg(feature = "serde")]
impl<'de> Deserialize<'de> for CurrencyCode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

// IATI Currency non-embedded list, including historic entries. See README.
const CODES: &[&str] = include!("codes.in");

/// Parse an XML Schema decimal without exponents, separators or rescaling.
pub fn decimal(s: &str) -> Result<Decimal, FieldError> {
    let s = s.trim_matches([' ', '\t', '\n', '\r']);
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(s);
    let err = || FieldError::Decimal(s.chars().take(96).collect());
    if !unsigned.bytes().any(|b| b.is_ascii_digit())
        || !unsigned.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || unsigned.matches('.').count() > 1
        || unsigned
            .split_once('.')
            .is_some_and(|(_, frac)| frac.len() > 28)
    {
        return Err(err());
    }
    Decimal::from_str_exact(s).map_err(|_| err())
}

/// Return the declared civil day and optional offset in minutes. No UTC shift.
pub fn civil(s: &str) -> Result<(NaiveDate, Option<i16>), FieldError> {
    let err = || FieldError::Date(s.chars().take(96).collect());
    if !s.is_ascii()
        || s.len() < 10
        || s.as_bytes()[4] != b'-'
        || s.as_bytes()[7] != b'-'
        || s.starts_with("0000")
        || !s
            .bytes()
            .enumerate()
            .take(10)
            .all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit())
    {
        return Err(err());
    }
    let d = NaiveDate::from_ymd_opt(
        s[..4].parse().map_err(|_| err())?,
        s[5..7].parse().map_err(|_| err())?,
        s[8..10].parse().map_err(|_| err())?,
    )
    .ok_or_else(err)?;
    let rest = &s[10..];
    let offset = match rest {
        "" => None,
        "Z" => Some(0),
        _ if rest.len() == 6
            && rest.starts_with(['+', '-'])
            && rest.as_bytes()[3] == b':'
            && rest
                .bytes()
                .enumerate()
                .all(|(i, c)| matches!(i, 0 | 3) || c.is_ascii_digit()) =>
        {
            let h: i16 = rest[1..3].parse().map_err(|_| err())?;
            let m: i16 = rest[4..].parse().map_err(|_| err())?;
            if h > 14 || m >= 60 || (h == 14 && m != 0) {
                return Err(err());
            }
            Some((60 * h + m) * if rest.starts_with('-') { -1 } else { 1 })
        }
        _ => return Err(err()),
    };
    Ok((d, offset))
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, PartialEq)]
pub struct Money {
    #[cfg_attr(feature = "serde", serde(with = "exact"))]
    pub amount: Decimal,
    pub currency: Option<CurrencyCode>,
    pub value_date: Option<NaiveDate>,
}
impl Money {
    pub fn new(amount: Decimal) -> Self {
        Self {
            amount,
            currency: None,
            value_date: None,
        }
    }
    /// An invalid explicit currency can never fall through to the default.
    pub fn effective_currency<'a>(
        &'a self,
        default: Option<&'a CurrencyCode>,
    ) -> Result<&'a CurrencyCode, FieldError> {
        let c = self
            .currency
            .as_ref()
            .or(default)
            .ok_or(FieldError::MissingCurrency)?;
        c.validate()?;
        Ok(c)
    }
}

// Do not inherit rust_decimal's handling of floats, or a downstream
// dependency's choice of Serde features, for persisted monetary amounts.
#[cfg(feature = "serde")]
mod exact {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        value: &Decimal,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(value)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Decimal, D::Error> {
        decimal(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
