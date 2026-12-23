// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Answer a totals question straight from XML.
//!
//! The command builds the same analyst rows as the Parquet export and groups them
//! as they stream past, under the rules of [`iati::transform::request`]. A total
//! printed here therefore equals the statement that [`Request::sql`] writes for an
//! exported dataset. Nothing is held beyond one bounded batch and the groups.
use crate::{
    Error, Result, concise, decimal_text,
    input::{self, Input, Reading},
    manifest::Omission,
    printable,
};
pub use iati::transform::request::{By, Period};
use iati::{
    CurrencyCode, Decimal, NaiveDate,
    arrow::{
        Occurrence,
        arrow_array::{Array, Date32Array, Decimal128Array, RecordBatch, StringArray, UInt64Array},
        view::{self, Batches, Codes, Table},
    },
    fx::Snapshot,
    transform::request::{Part, Request, Share, Tally},
};
use serde::Serialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug)]
pub struct Query {
    /// Files, or directories searched for `.xml` files.
    pub inputs: Vec<PathBuf>,
    /// Keep one transaction type code, for example `3` for disbursements.
    pub only: Option<String>,
    pub period: Period,
    pub by: By,
    /// Target currency and rate snapshot file for value-date conversion.
    pub pricing: Option<(CurrencyCode, PathBuf)>,
    /// Largest accepted distance of a percentage total from 100.
    pub tolerance: Decimal,
    /// Refuse publications with unknown transaction types or unresolved currencies.
    pub strict: bool,
    /// How a code published with white space around it is read.
    pub codes: Codes,
    /// Leave out a record that cannot be accepted and count it. By default such a
    /// record refuses its whole publication.
    pub skip_invalid_records: bool,
    /// Total the accepted publications when others are refused.
    pub skip_refused: bool,
    pub jobs: usize,
}
impl Query {
    pub fn new(inputs: Vec<PathBuf>) -> Self {
        Self {
            inputs,
            only: None,
            period: Period::default(),
            by: By::default(),
            pricing: None,
            tolerance: Decimal::ZERO,
            strict: false,
            codes: Codes::default(),
            skip_invalid_records: false,
            skip_refused: false,
            jobs: input::default_jobs(),
        }
    }
    /// The question itself, apart from where the publications are and how they
    /// are read. The same request writes the SQL for an exported dataset.
    pub fn request(&self) -> Request {
        Request {
            only: self.only.clone(),
            period: self.period,
            by: self.by,
            target: self.pricing.as_ref().map(|(target, _)| target.to_string()),
        }
    }
}

/// One group. Field order is the sort order after the numeric type code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    pub type_code: String,
    /// `2020`, `2020-Q1` or `2020-01` from the transaction date. Absent for all time.
    pub period: Option<String>,
    /// Recipient or sector code. Absent without a classification or when unattributed.
    pub code: Option<String>,
    /// The code list the code belongs to: the published vocabulary of a sector or
    /// region, `1` when none is published. Absent for a country and without a code.
    pub vocabulary: Option<String>,
    /// `undeclared` or `unresolved` for an amount that carries no code.
    pub basis: Option<String>,
    /// Absent when neither the transaction nor its activity declares a currency.
    pub currency: Option<String>,
    /// Distinct transactions with a part in this group.
    pub transactions: u64,
    /// Exact signed decimal text.
    pub amount: String,
}

/// One record that was left out of the totals.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Omitted {
    /// The input it is in.
    pub publication: String,
    /// One-based position among the records of that input.
    pub ordinal: u64,
    /// The identifier, when it could be read.
    pub identifier: Option<String>,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Answer {
    pub rows: Vec<Row>,
    pub publications: u64,
    pub activities: u64,
    /// Transactions read, before the type filter.
    pub transactions: u64,
    /// Transactions of the requested type.
    pub selected: u64,
    /// Selected transactions that are in no row, by reason.
    pub excluded: BTreeMap<String, u64>,
    /// Selected transactions with no currency. Unconverted, they form their own rows.
    pub missing_currency: u64,
    /// Transactions read with more than twelve decimal places, rounded half to even.
    pub rounded_amounts: u64,
    /// How a code published with white space around it was read: `as-published` or `trimmed`.
    pub codes: String,
    /// Transactions read whose type code is published with white space around it.
    pub padded_type_codes: u64,
    /// Sector and recipient declarations read whose code or vocabulary is
    /// published with white space around it.
    pub padded_classifications: u64,
    /// Records left out because they could not be accepted. No row includes them.
    pub omitted_records: u64,
    /// The first of them in each publication, with the reason for each.
    pub omitted: Vec<Omitted>,
    /// The target currency when amounts were converted.
    pub converted_to: Option<String>,
    /// Refused inputs with the reason.
    pub refused: Vec<(String, String)>,
}

#[derive(Default)]
struct Partial {
    tally: Tally,
    activities: u64,
    transactions: u64,
    selected: u64,
    missing_currency: u64,
    rounded: u64,
    padded_type_codes: u64,
    padded_classifications: u64,
    excluded: BTreeMap<String, u64>,
    omitted_records: u64,
    omitted: Vec<Omission>,
}

fn text<'a>(batch: &'a RecordBatch, name: &str) -> &'a StringArray {
    batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref())
        .expect("documented text column")
}
fn amounts<'a>(batch: &'a RecordBatch, name: &str) -> &'a Decimal128Array {
    batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref())
        .expect("documented amount column")
}
fn optional(column: &StringArray, row: usize) -> Option<&str> {
    column.is_valid(row).then(|| column.value(row))
}
fn ordinals<'a>(batch: &'a RecordBatch, name: &str) -> &'a UInt64Array {
    batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref())
        .expect("documented ordinal column")
}

/// The calendar day of a stored date.
fn day(days: i32) -> Option<NaiveDate> {
    // Date32 counts days from 1970-01-01, which is day 719,163 of the common era.
    NaiveDate::from_num_days_from_ce_opt(days.checked_add(719_163)?)
}

impl Partial {
    fn fold(&mut self, request: &Request, batches: &Batches) -> std::result::Result<(), String> {
        // Coverage is counted once for each transaction, whatever the grouping.
        let t = &batches.transactions;
        let (codes, currencies) = (text(t, "type_code"), text(t, "currency"));
        let status = batches.valuations.as_ref().map(|v| text(v, "status"));
        for row in 0..t.num_rows() {
            self.transactions += 1;
            if !request.selects(codes.value(row)) {
                continue;
            }
            self.selected += 1;
            self.missing_currency += u64::from(currencies.is_null(row));
            if let Some(status) = status
                && status.value(row) != "converted"
            {
                *self
                    .excluded
                    .entry(status.value(row).to_owned())
                    .or_default() += 1;
            }
        }
        let rows = match request.by {
            By::Nothing => t,
            By::Recipient => &batches.recipients,
            By::Sector => &batches.sectors,
        };
        let (codes, currencies) = (text(rows, "type_code"), text(rows, "currency"));
        let dates = rows
            .column_by_name("transaction_date")
            .and_then(|c| c.as_any().downcast_ref::<Date32Array>())
            .expect("documented date column");
        let priced = request.target.is_some();
        let values = amounts(rows, if priced { "converted_amount" } else { "amount" });
        let shares = (request.by != By::Nothing).then(|| {
            (
                text(rows, "code"),
                text(rows, "basis"),
                text(rows, "dimension"),
                text(rows, "vocabulary"),
            )
        });
        let (activities, transactions) = (
            ordinals(rows, "activity_ordinal"),
            ordinals(rows, "transaction_ordinal"),
        );
        for row in 0..rows.num_rows() {
            // A transaction that could not be priced is reported as excluded above.
            if values.is_null(row) {
                continue;
            }
            let part = Part {
                type_code: codes.value(row),
                date: day(dates.value(row)).ok_or("a transaction date is outside the calendar")?,
                currency: optional(currencies, row),
                share: shares.map(|(code, basis, dimension, vocabulary)| Share {
                    dimension: optional(dimension, row),
                    vocabulary: optional(vocabulary, row),
                    code: optional(code, row),
                    basis: basis.value(row),
                }),
            };
            // The rows of one transaction are adjacent, so it is counted once in
            // a group even when several of its parts fall there.
            if let Some(group) = request.group(&part) {
                self.tally
                    .add(
                        group,
                        (activities.value(row), transactions.value(row)),
                        values.value(row),
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    fn merge(&mut self, other: Partial) -> std::result::Result<(), String> {
        // A publication is added whole or not at all.
        self.tally.merge(other.tally).map_err(|e| e.to_string())?;
        self.activities += other.activities;
        self.transactions += other.transactions;
        self.selected += other.selected;
        self.missing_currency += other.missing_currency;
        self.rounded += other.rounded;
        self.padded_type_codes += other.padded_type_codes;
        self.padded_classifications += other.padded_classifications;
        self.omitted_records += other.omitted_records;
        for (reason, n) in other.excluded {
            *self.excluded.entry(reason).or_default() += n;
        }
        Ok(())
    }
}

/// Why one publication contributed nothing.
enum Problem {
    /// The publication is not acceptable. The same bytes fail the same way.
    Refused(String),
    /// The file could not be read. Nothing is known about the publication.
    Unread(String),
}

fn one(
    query: &Query,
    request: &Request,
    rates: Option<(&CurrencyCode, &Snapshot)>,
    input: &Input,
) -> std::result::Result<Partial, Problem> {
    // Build only what the question reads. The other tables cost time and answer nothing here.
    let mut tables = vec![Table::Transactions];
    match query.by {
        By::Nothing => {}
        By::Recipient => tables.push(Table::Recipients),
        By::Sector => tables.push(Table::Sectors),
    }
    if rates.is_some() {
        tables.push(Table::Valuations);
    }
    let mut builder = view::Builder::new()
        .tolerance(query.tolerance)
        .codes(query.codes)
        .only(&tables);
    if let Some(pricing) = rates {
        builder = builder.pricing(pricing);
    }
    let mut partial = Partial::default();
    let source = input::Opened::open(&input.path).map_err(|e| Problem::Unread(e.to_string()))?;
    let reading = Reading {
        strict: query.strict,
        recover: query.skip_invalid_records,
    };
    let read = input::read(&source, reading, |ordinal, activity| {
        let rejected = |e: &dyn std::fmt::Display| {
            format!("activity {ordinal} ({}): {e}", activity.iati_identifier)
        };
        builder
            .push(Occurrence {
                snapshot: "-",
                dataset: &input.dataset,
                activity_ordinal: ordinal,
                activity,
            })
            .map_err(|e| rejected(&e))?;
        if builder.buffered() >= 16_384 {
            let batches = builder.finish().map_err(|e| rejected(&e))?;
            partial.fold(request, &batches)?;
        }
        Ok(())
    });
    // A parser reports a failed read as a fault in the document. Ask the file first.
    if source.failed() {
        let error = read
            .err()
            .unwrap_or_else(|| "the file system failed".into());
        return Err(Problem::Unread(error));
    }
    let document = read.map_err(Problem::Refused)?;
    let batches = builder
        .finish()
        .map_err(|e| Problem::Refused(e.to_string()))?;
    partial.fold(request, &batches).map_err(Problem::Refused)?;
    let summary = builder.summary();
    partial.activities = document.activities;
    partial.rounded = summary.rounded;
    partial.padded_type_codes = summary.padded_type_codes;
    partial.padded_classifications = summary.padded_classifications;
    partial.omitted_records = document.omitted.len() as u64;
    partial.omitted = document.reasons;
    Ok(partial)
}

/// Total the inputs. A refused input returns `Err(Error::Rejected)` unless
/// `skip_refused` is set: then inspect [`Answer::refused`].
pub fn totals(query: &Query) -> Result<Answer> {
    let inputs = input::resolve(&query.inputs, None)?;
    let rates = match &query.pricing {
        Some((target, path)) => {
            target
                .validate()
                .map_err(|e| Error::Usage(format!("--to: {e}")))?;
            let rates = Snapshot::open(path)
                .map_err(|e| Error::Usage(format!("cannot read rates {}: {e}", path.display())))?;
            Some((target, rates))
        }
        None => None,
    };
    let pricing = rates.as_ref().map(|(target, rates)| (*target, rates));
    let request = query.request();
    let mut total = Partial::default();
    let mut answer = Answer {
        codes: query.codes.as_str().to_owned(),
        converted_to: request.target.clone(),
        ..Default::default()
    };
    let mut unread = vec![];
    // Fold each publication in as it finishes, in input order, so memory follows
    // the number of groups and not the number of publications.
    input::parallel_each(
        &inputs,
        query.jobs,
        |input| one(query, &request, pricing, input),
        |position, partial| {
            let label = &inputs[position].label;
            let merged = partial.map(|mut p| {
                let omitted = std::mem::take(&mut p.omitted);
                total.merge(p).map(|()| omitted)
            });
            match merged {
                Ok(Ok(omitted)) => {
                    answer.publications += 1;
                    answer.omitted.extend(omitted.into_iter().map(|o| Omitted {
                        publication: label.clone(),
                        ordinal: o.ordinal,
                        identifier: o.identifier,
                        error: o.error,
                    }));
                }
                Ok(Err(error)) | Err(Problem::Refused(error)) => {
                    answer.refused.push((label.clone(), concise(error)));
                }
                Err(Problem::Unread(error)) => unread.push(format!("{label}: {error}")),
            }
        },
    );
    // A total is never made from inputs that could not be read, whatever was asked.
    if !unread.is_empty() {
        return Err(Error::Io {
            context: format!(
                "{} of {} inputs could not be read. No totals were produced",
                unread.len(),
                inputs.len()
            ),
            source: std::io::Error::other(unread.join("\n")),
        });
    }
    if !answer.refused.is_empty() && !query.skip_refused {
        let lines: Vec<_> = answer
            .refused
            .iter()
            .map(|(label, error)| format!("{}: {}", printable(label), printable(error)))
            .collect();
        return Err(Error::Rejected(format!(
            "{} of {} inputs refused. No totals were produced. Pass --skip-refused to total the others\n{}",
            lines.len(),
            inputs.len(),
            lines.join("\n")
        )));
    }
    answer.activities = total.activities;
    answer.transactions = total.transactions;
    answer.selected = total.selected;
    answer.missing_currency = total.missing_currency;
    answer.rounded_amounts = total.rounded;
    answer.padded_type_codes = total.padded_type_codes;
    answer.padded_classifications = total.padded_classifications;
    answer.omitted_records = total.omitted_records;
    answer.excluded = total.excluded;
    // Type codes in numeric order, 2 before 11, as the request defines it.
    answer.rows = total
        .tally
        .into_rows()
        .into_iter()
        .map(|(group, transactions, units)| Row {
            type_code: group.type_code,
            period: group.period,
            code: group.code,
            vocabulary: group.vocabulary,
            basis: group.basis,
            currency: group.currency,
            transactions,
            amount: decimal_text(units),
        })
        .collect();
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iati::transform::request::Group;

    fn group(currency: &str) -> Group {
        Group {
            type_code: "3".into(),
            period: Some("2020".into()),
            code: None,
            vocabulary: None,
            basis: None,
            currency: Some(currency.into()),
        }
    }
    fn partial(groups: &[(&str, i128)]) -> Partial {
        let mut tally = Tally::default();
        for (currency, units) in groups {
            tally.add(group(currency), (1, 1), *units).unwrap();
        }
        Partial {
            tally,
            transactions: groups.len() as u64,
            ..Default::default()
        }
    }
    fn held(total: &Partial) -> Vec<(String, u64, i128)> {
        total
            .tally
            .clone()
            .into_rows()
            .into_iter()
            .map(|(group, n, units)| (group.currency.unwrap(), n, units))
            .collect()
    }

    #[test]
    fn a_publication_that_would_overflow_a_total_is_left_out_whole() {
        let mut total = Partial::default();
        total
            .merge(partial(&[("GBP", 5), ("USD", i128::MAX - 1)]))
            .unwrap();
        // The first group fits and the second does not. Neither may be added.
        let error = total.merge(partial(&[("GBP", 7), ("USD", 2)])).unwrap_err();
        assert_eq!(error, "a total exceeds 38 digits");
        assert_eq!(
            held(&total),
            [("GBP".into(), 1, 5), ("USD".into(), 1, i128::MAX - 1)]
        );
        assert_eq!(total.transactions, 2);
        // A later publication still merges, and a refund brings the sum back down.
        total.merge(partial(&[("GBP", 7), ("USD", -10)])).unwrap();
        assert_eq!(
            held(&total),
            [("GBP".into(), 2, 12), ("USD".into(), 2, i128::MAX - 11)]
        );
        assert_eq!(total.transactions, 4);
    }
}
