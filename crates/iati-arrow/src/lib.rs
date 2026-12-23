// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Arrow and Parquet crates these batches are built with. Use the re-exports
/// to read columns without matching version numbers by hand.
pub use arrow_array;
pub use arrow_schema;
#[cfg(feature = "parquet")]
pub use parquet;

use arrow_array::{
    BooleanArray, Date32Array, Decimal128Array, RecordBatch, StringArray, UInt64Array,
};
use arrow_schema::{ArrowError, DataType, Field, Schema};
use chrono::NaiveDate;
use iati_fx::{Direction, Policy, Snapshot};
use iati_types::{Activity, CurrencyCode, Transaction, TxType};
use rust_decimal::Decimal;
use std::{collections::HashMap, sync::Arc};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("amount outside Decimal128(38,12) or invalid weights")]
    Range,
    #[error(transparent)]
    Field(#[from] iati_types::FieldError),
    #[error(transparent)]
    Conversion(#[from] iati_fx::FxError),
    #[error(transparent)]
    Arrow(#[from] ArrowError),
    #[cfg(feature = "parquet")]
    #[error(transparent)]
    Parquet(#[from] parquet::errors::ParquetError),
    #[error("invalid, duplicate or unordered occurrence key or zero batch size")]
    Key,
    #[cfg(feature = "quality")]
    #[error("validation policy aborted on unknown evidence")]
    Unresolved,
    #[cfg(feature = "quality")]
    #[error("validation output limit exceeded")]
    QualityLimit,
}
type Result<T> = std::result::Result<T, Error>;
pub fn coefficient(v: Decimal) -> Result<i128> {
    let n = v.normalize();
    let scale = n.scale();
    if scale > 12 {
        return Err(Error::Range);
    }
    let i = n
        .mantissa()
        .checked_mul(10i128.pow(12 - scale))
        .ok_or(Error::Range)?;
    if i.unsigned_abs() >= 10u128.pow(38) {
        return Err(Error::Range);
    }
    Ok(i)
}
/// Allocate in 10^-12 units, assigning the exact residual to the final positive share.
/// The caller supplies a stable ordering and one set of percentage shares.
pub fn allocate(v: Decimal, weights: &[Decimal]) -> Result<Vec<i128>> {
    let mut remaining = coefficient(v)?;
    let mut total = 0i128;
    let mut parts = vec![];
    let unit = 100_000_000_000_000_i128;
    let n = remaining;
    let last = weights
        .iter()
        .rposition(|w| *w > Decimal::ZERO)
        .ok_or(Error::Range)?;
    for (i, w) in weights.iter().enumerate() {
        let w = coefficient(*w)?;
        if !(0..=unit).contains(&w) {
            return Err(Error::Range);
        }
        total += w;
        if total > unit {
            return Err(Error::Range);
        }
        let part = if i == last {
            remaining
        } else {
            (n / unit) * w + (n % unit) * w / unit
        };
        remaining -= part;
        parts.push(part)
    }
    if total != unit {
        return Err(Error::Range);
    }
    Ok(parts)
}
#[derive(Clone, Copy)]
pub struct Occurrence<'a> {
    pub snapshot: &'a str,
    pub dataset: &'a str,
    pub activity_ordinal: u64,
    pub activity: &'a Activity,
}
/// A transaction selected from its own parent by one-based position.
///
/// ```compile_fail,E0451
/// use iati_arrow::{Occurrence, Row};
/// fn forged<'a>(parent: Occurrence<'a>, foreign: Occurrence<'a>) -> Row<'a> {
///     Row { parent, transaction_ordinal: 1, transaction: &foreign.activity.transactions[0] }
/// }
/// ```
pub struct Row<'a> {
    parent: Occurrence<'a>,
    transaction_ordinal: u64,
    transaction: &'a Transaction,
}
impl<'a> Row<'a> {
    pub fn parent(&self) -> Occurrence<'a> {
        self.parent
    }
    pub fn transaction(&self) -> &'a Transaction {
        self.transaction
    }
    pub fn transaction_ordinal(&self) -> u64 {
        self.transaction_ordinal
    }
    fn key(&self) -> (&'a str, &'a str, u64, u64) {
        (
            self.parent.snapshot,
            self.parent.dataset,
            self.parent.activity_ordinal,
            self.transaction_ordinal,
        )
    }
}
impl<'a> Occurrence<'a> {
    pub fn row(self, ordinal: u64) -> Result<Row<'a>> {
        let index = ordinal
            .checked_sub(1)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(Error::Key)?;
        let transaction = self.activity.transactions.get(index).ok_or(Error::Key)?;
        Ok(Row {
            parent: self,
            transaction_ordinal: ordinal,
            transaction,
        })
    }
    pub fn rows(self) -> impl Iterator<Item = Row<'a>> {
        self.activity
            .transactions
            .iter()
            .enumerate()
            .map(move |(i, t)| Row {
                parent: self,
                transaction_ordinal: i as u64 + 1,
                transaction: t,
            })
    }
}
fn days(d: NaiveDate) -> i32 {
    (d - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days() as i32
}
pub type Pricing<'a> = (&'a CurrencyCode, &'a Snapshot);
/// Transaction-grain rows with optional separate valuation columns for type 3.
/// No join against repeated dimensions occurs here.
pub fn batch(rows: &[Row<'_>], pricing: Option<Pricing<'_>>) -> Result<RecordBatch> {
    let mut fields = vec![];
    let mut cols: Vec<arrow_array::ArrayRef> = vec![];
    macro_rules! col {
        ($name:literal,$nullable:literal,$type:expr,$data:expr) => {{
            fields.push(Field::new($name, $type, $nullable));
            cols.push(Arc::new($data));
        }};
    }
    macro_rules! strings {
        ($name:literal,$nullable:literal,$f:expr) => {
            col!(
                $name,
                $nullable,
                DataType::Utf8,
                StringArray::from_iter(rows.iter().map($f))
            )
        };
    }
    let valuation_id = pricing.map(|(t, s)| s.valuation_id(t, Policy::ValueDate));
    let mut source = vec![];
    let mut amounts = vec![];
    let mut converted = vec![];
    let mut from = vec![];
    let mut to = vec![];
    let mut rate_from = vec![];
    let mut rate_to = vec![];
    let mut direction_from = vec![];
    let mut direction_to = vec![];
    let direction = |d| match d {
        Direction::UnitsPerUsd => "UnitsPerUsd",
        Direction::UsdPerUnit => "UsdPerUnit",
    };
    let mut keys = std::collections::HashSet::new();
    for r in rows {
        let p = r.parent;
        if p.snapshot.trim().is_empty()
            || p.dataset.trim().is_empty()
            || p.activity.iati_identifier.trim().is_empty()
            || p.activity_ordinal == 0
            || !keys.insert(r.key())
        {
            return Err(Error::Key);
        }
        let t = r.transaction;
        t.validate_code()?;
        let cur = t
            .value
            .effective_currency(p.activity.default_currency.as_ref())?;
        source.push(cur.as_str());
        amounts.push(coefficient(t.value.amount)?);
        let value = match pricing {
            Some((target, snapshot)) if t.tx_type == TxType::Disbursement => Some(snapshot.value(
                t,
                p.activity.default_currency.as_ref(),
                target,
                Policy::ValueDate,
            )?),
            _ => None,
        };
        converted.push(value.as_ref().map(|v| v.units.text(28)).transpose()?);
        direction_from.push(
            value
                .as_ref()
                .and_then(|v| v.from.map(|o| direction(o.direction))),
        );
        direction_to.push(
            value
                .as_ref()
                .and_then(|v| v.to.map(|o| direction(o.direction))),
        );
        from.push(
            value
                .as_ref()
                .and_then(|v| v.from.map(|o| o.series.as_str())),
        );
        to.push(value.as_ref().and_then(|v| v.to.map(|o| o.series.as_str())));
        rate_from.push(value.as_ref().and_then(|v| v.from.map(|o| o.rate.as_str())));
        rate_to.push(value.as_ref().and_then(|v| v.to.map(|o| o.rate.as_str())));
    }
    strings!("snapshot", false, |r| Some(r.parent.snapshot));
    strings!("dataset", false, |r| Some(r.parent.dataset));
    col!(
        "activity_ordinal",
        false,
        DataType::UInt64,
        UInt64Array::from_iter_values(rows.iter().map(|r| r.parent.activity_ordinal))
    );
    col!(
        "transaction_ordinal",
        false,
        DataType::UInt64,
        UInt64Array::from_iter_values(rows.iter().map(|r| r.transaction_ordinal))
    );
    strings!("activity_id", false, |r| Some(
        r.parent.activity.iati_identifier.as_str()
    ));
    strings!("ref", true, |r| r.transaction.details.reference.as_deref());
    strings!("type_code", false, |r| Some(r.transaction.code_text()));
    col!(
        "transaction_date",
        false,
        DataType::Date32,
        Date32Array::from_iter_values(rows.iter().map(|r| days(r.transaction.date)))
    );
    col!(
        "value_date",
        true,
        DataType::Date32,
        Date32Array::from_iter(
            rows.iter()
                .map(|r| r.transaction.value.value_date.map(days))
        )
    );
    col!(
        "amount",
        false,
        DataType::Decimal128(38, 12),
        Decimal128Array::from(amounts).with_precision_and_scale(38, 12)?
    );
    strings!("raw_currency", true, |r| r
        .transaction
        .value
        .currency
        .as_ref()
        .map(CurrencyCode::as_str));
    col!("currency", false, DataType::Utf8, StringArray::from(source));
    col!(
        "inherited",
        false,
        DataType::Boolean,
        BooleanArray::from_iter(
            rows.iter()
                .map(|r| Some(r.transaction.value.currency.is_none()))
        )
    );
    strings!("provider_ref", true, |r| r
        .transaction
        .provider_org
        .as_ref()
        .and_then(|o| o.ref_id.as_deref()));
    strings!("receiver_ref", true, |r| r
        .transaction
        .receiver_org
        .as_ref()
        .and_then(|o| o.ref_id.as_deref()));
    strings!("reporting_org", true, |r| r
        .parent
        .activity
        .reporting_org
        .as_ref()
        .and_then(|o| o.ref_id.as_deref()));
    strings!("target", true, |r| pricing
        .filter(|_| r.transaction.tx_type == TxType::Disbursement)
        .map(|(t, _)| t.as_str()));
    strings!("rate_snapshot", true, |r| pricing
        .filter(|_| r.transaction.tx_type == TxType::Disbursement)
        .map(|(_, s)| s.digest()));
    col!(
        "converted_28",
        true,
        DataType::Utf8,
        StringArray::from_iter(converted)
    );
    col!("series_from", true, DataType::Utf8, StringArray::from(from));
    col!("series_to", true, DataType::Utf8, StringArray::from(to));
    col!(
        "quote_from",
        true,
        DataType::Utf8,
        StringArray::from(rate_from)
    );
    col!("quote_to", true, DataType::Utf8, StringArray::from(rate_to));
    strings!("valuation_id", true, |r| valuation_id
        .as_deref()
        .filter(|_| r.transaction.tx_type == TxType::Disbursement));
    col!(
        "direction_from",
        true,
        DataType::Utf8,
        StringArray::from(direction_from)
    );
    col!(
        "direction_to",
        true,
        DataType::Utf8,
        StringArray::from(direction_to)
    );
    let meta = HashMap::from([
        ("iati.schema".into(), "transactions/v1".into()),
        (
            "iati.valuation".into(),
            "type 3 / value-date monthly average / half-even 28".into(),
        ),
    ]);
    Ok(RecordBatch::try_new(
        Arc::new(Schema::new_with_metadata(fields, meta)),
        cols,
    )?)
}
#[cfg(feature = "parquet")]
/// Supply strictly increasing (snapshot, dataset, activity, transaction) keys.
/// The writer retains only the previous key across chunks. Discard output on error.
pub fn write_parquet<'a>(
    output: impl std::io::Write + Send,
    rows: impl IntoIterator<Item = Row<'a>>,
    size: usize,
    pricing: Option<Pricing<'_>>,
) -> Result<usize> {
    if size == 0 {
        return Err(Error::Key);
    }
    let mut out =
        parquet::arrow::ArrowWriter::try_new(output, batch(&[], pricing)?.schema(), None)?;
    let mut rows = rows.into_iter();
    let mut n = 0;
    let mut previous = None;
    loop {
        let chunk: Vec<_> = rows.by_ref().take(size).collect();
        if chunk.is_empty() {
            break;
        }
        for row in &chunk {
            if previous.is_some_and(|prev| prev >= row.key()) {
                return Err(Error::Key);
            }
            previous = Some(row.key());
        }
        let b = batch(&chunk, pricing)?;
        n += b.num_rows();
        out.write(&b)?;
        out.flush()?;
    }
    out.close()?;
    Ok(n)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_and_shares() {
        assert_eq!(
            coefficient("-12.123456789123".parse().unwrap()).unwrap(),
            -12123456789123
        );
        assert!(coefficient("0.0000000000001".parse().unwrap()).is_err());
        assert!(coefficient(Decimal::MAX).is_err());
        let d = Decimal::new(-1, 12);
        let w = [
            Decimal::new(3333, 2),
            Decimal::new(3333, 2),
            Decimal::new(3334, 2),
        ];
        assert_eq!(allocate(d, &w).unwrap().iter().sum::<i128>(), -1);
        assert!(allocate(d, &w[..2]).is_err());
        let half = Decimal::from(50);
        assert_eq!(
            allocate(d, &[half, half, Decimal::ZERO]).unwrap(),
            [0, -1, 0]
        );
    }
}

#[cfg(feature = "full")]
pub mod relational;

pub mod view;

#[cfg(feature = "quality")]
pub mod quality;
