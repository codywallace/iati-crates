// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod datastore;
pub mod gateway;
#[cfg(feature = "full")]
pub use iati_schema::json as full;
mod de;
use de::ActivitySeed;
use serde::de::DeserializeSeed;

use iati_types::{Activity, CurrencyCode, Money, Transaction, TxType, civil, decimal};
use serde::de::{Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::BTreeSet, fmt, io::Read};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("JSON v1: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Field(#[from] iati_types::FieldError),
    #[error("invalid input: {0}")]
    Invalid(&'static str),
}
type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Object,
    Array,
    ByIdentifier,
}
#[derive(Clone, Copy)]
pub struct Limits {
    pub keys: usize,
    pub key_bytes: usize,
    pub max_transactions: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            keys: 100_000,
            key_bytes: 16 << 20,
            max_transactions: 250_000,
        }
    }
}
#[derive(Serialize)]
struct V1 {
    iati_identifier: String,
    default_currency: Option<CurrencyCode>,
    #[serde(default)]
    transactions: Vec<Tx>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tx {
    type_code: String,
    date: String,
    #[serde(deserialize_with = "de::object")]
    value: Value,
    #[serde(rename = "ref")]
    reference: Option<String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Value {
    amount: String,
    currency: Option<CurrencyCode>,
    value_date: Option<String>,
}
impl V1 {
    fn build(self, max: usize) -> Result<Activity> {
        let id = self.iati_identifier.trim();
        if id.is_empty() {
            return Err(Error::Invalid("empty identifier"));
        }
        if self.transactions.len() > max {
            return Err(Error::Invalid("transaction limit"));
        }
        let mut a = Activity::new(id);
        a.default_currency = self.default_currency;
        a.transactions = self
            .transactions
            .into_iter()
            .map(Tx::build)
            .collect::<Result<_>>()?;
        Ok(a)
    }
}
impl Tx {
    fn build(self) -> Result<Transaction> {
        let tx = self;
        let (day, offset) = civil(&tx.date)?;
        let dated = tx.value.value_date.as_deref().map(civil).transpose()?;
        let mut t = Transaction::new(
            TxType::Unknown(0),
            day,
            Money {
                amount: decimal(&tx.value.amount)?,
                currency: tx.value.currency,
                value_date: dated.map(|d| d.0),
            },
        );
        t.set_code(&tx.type_code)?;
        t.details.date_offset = offset;
        t.details.value_offset = dated.and_then(|d| d.1);
        t.details.reference = tx.reference;
        Ok(t)
    }
}
fn date(d: iati_types::NaiveDate, offset: Option<i16>) -> String {
    match offset {
        None => d.to_string(),
        Some(0) => format!("{d}Z"),
        Some(v) => format!(
            "{d}{}{:02}:{:02}",
            if v < 0 { '-' } else { '+' },
            v.unsigned_abs() / 60,
            v.unsigned_abs() % 60
        ),
    }
}
/// v1 projects identifiers, defaults, codes, refs and values. For the full
/// in-memory model use its Serde representation instead.
pub fn financial_json(a: &Activity) -> Result<String> {
    check_model(a)?;
    let wire = V1 {
        iati_identifier: a.iati_identifier.clone(),
        default_currency: a.default_currency.clone(),
        transactions: a
            .transactions
            .iter()
            .map(|t| Tx {
                type_code: t.code_text(),
                date: date(t.date, t.details.date_offset),
                reference: t.details.reference.clone(),
                value: Value {
                    amount: t.value.amount.to_string(),
                    currency: t.value.currency.clone(),
                    value_date: t.value.value_date.map(|v| date(v, t.details.value_offset)),
                },
            })
            .collect(),
    };
    Ok(serde_json::to_string(&wire)?)
}
pub fn activity(input: &str) -> Result<Activity> {
    let mut d = serde_json::Deserializer::from_str(input);
    let a = ActivitySeed(Limits::default().max_transactions).deserialize(&mut d)?;
    d.end()?;
    Ok(a)
}
pub fn legacy(input: &str) -> Result<Activity> {
    let mut d = serde_json::Deserializer::from_str(input);
    let a: Activity = de::object(&mut d)?;
    d.end()?;
    check_model(&a)?;
    Ok(a)
}
fn check_model(a: &Activity) -> Result<()> {
    if a.iati_identifier.trim().is_empty() {
        return Err(Error::Invalid("empty identifier"));
    }
    if let Some(default) = &a.default_currency {
        default.validate()?;
    }
    for t in &a.transactions {
        t.validate_code()?;
        if let Some(c) = &t.value.currency {
            c.validate()?;
        }
        civil(&date(t.date, t.details.date_offset))?;
        if let Some(day) = t.value.value_date {
            civil(&date(day, t.details.value_offset))?;
        } else if t.details.value_offset.is_some() {
            return Err(Error::Invalid("offset without value date"));
        }
    }
    Ok(())
}
pub fn collect(input: &str, shape: Shape) -> Result<Vec<Activity>> {
    let mut v = Vec::new();
    visit(input.as_bytes(), shape, |a| {
        v.push(a);
        Ok(())
    })?;
    Ok(v)
}
pub fn visit(
    input: impl Read,
    shape: Shape,
    apply: impl FnMut(Activity) -> Result<()>,
) -> Result<()> {
    visit_with(input, shape, Limits::default(), apply)
}
struct Rows<'a, F> {
    apply: &'a mut F,
    limits: Limits,
}
impl<'de, F: FnMut(Activity) -> Result<()>> Visitor<'de> for Rows<'_, F> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an array or a map of v1 activities")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
        while let Some(a) = seq.next_element_seed(ActivitySeed(self.limits.max_transactions))? {
            (self.apply)(a).map_err(A::Error::custom)?;
        }
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<(), A::Error> {
        let mut seen = BTreeSet::new();
        let mut bytes: usize = 0;
        while let Some(id) = map.next_key::<String>()? {
            bytes = bytes.saturating_add(id.len());
            if seen.len() >= self.limits.keys || bytes > self.limits.key_bytes {
                return Err(A::Error::custom("key tracking limit"));
            }
            if !seen.insert(id.clone()) {
                return Err(A::Error::custom("duplicate identifier"));
            }
            let row = map.next_value_seed(ActivitySeed(self.limits.max_transactions))?;
            if id != row.iati_identifier || id.trim() != id {
                return Err(A::Error::custom("map key differs from identifier"));
            }
            (self.apply)(row).map_err(A::Error::custom)?;
        }
        Ok(())
    }
}
pub fn visit_with(
    input: impl Read,
    shape: Shape,
    limits: Limits,
    mut apply: impl FnMut(Activity) -> Result<()>,
) -> Result<()> {
    let mut d = serde_json::Deserializer::from_reader(std::io::BufReader::new(input));
    let rows = Rows {
        apply: &mut apply,
        limits,
    };
    match shape {
        Shape::Object => apply(ActivitySeed(limits.max_transactions).deserialize(&mut d)?)?,
        Shape::Array => d.deserialize_seq(rows)?,
        Shape::ByIdentifier => d.deserialize_map(rows)?,
    }
    d.end()?;
    Ok(())
}
