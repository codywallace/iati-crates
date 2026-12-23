// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

mod accumulator;
mod codes;
pub mod request;
pub mod shares;
pub use accumulator::Accumulator;
use chrono::Datelike;
pub use codes::Codes;
#[cfg(feature = "fx")]
use iati_fx::{Policy, Snapshot, Units};
use iati_types::{Activity, CurrencyCode, FieldError, Transaction, TxType};
use rust_decimal::Decimal;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Problem {
    #[error(transparent)]
    Field(#[from] FieldError),
    #[error("missing value-date")]
    MissingDate,
    #[error("unknown code {0:?}")]
    Unknown(String),
    #[cfg(feature = "fx")]
    #[error(transparent)]
    Fx(#[from] iati_fx::FxError),
}
#[derive(Debug, Error)]
pub enum TransformError {
    #[error("{id}, transaction {ordinal}: {problem}")]
    Row {
        id: String,
        ordinal: usize,
        #[source]
        problem: Problem,
    },
    #[error("overflow or inexact native total")]
    Overflow,
    #[error("incomplete coverage")]
    Incomplete,
    #[error("no matching transactions")]
    NoMatches,
    #[error("invalid group configuration")]
    InvalidGroup,
}
type Result<T> = std::result::Result<T, TransformError>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Coverage {
    pub seen: usize,
    pub out_of_scope: usize,
    pub unclassifiable: usize,
    pub selected: usize,
    pub identity: usize,
    pub converted: usize,
    pub excluded: usize,
    pub repaired: usize,
}
impl Coverage {
    pub fn complete(&self) -> bool {
        self.unclassifiable == 0
            && self.excluded == 0
            && self.seen == self.out_of_scope + self.selected + self.unclassifiable
            && self.selected == self.identity + self.converted + self.excluded
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Ord, PartialOrd)]
pub struct Key {
    pub period: Option<(i32, u32)>,
    pub kind: TxType,
    pub currency: CurrencyCode,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Amount {
    Native(Decimal),
    #[cfg(feature = "fx")]
    Converted(Units),
}
impl Amount {
    pub fn text(&self) -> String {
        match self {
            Self::Native(v) => v.to_string(),
            #[cfg(feature = "fx")]
            Self::Converted(v) => v.text(28).expect("fixed working scale"),
        }
    }
}
#[derive(Debug)]
pub struct Issue {
    pub activity: String,
    pub transaction: usize,
    pub reference: Option<String>,
    pub amount: Decimal,
    pub currency: Option<CurrencyCode>,
    pub reason: Problem,
}
#[derive(Debug, Default)]
pub struct Report {
    pub activity: String,
    pub groups: BTreeMap<Key, Amount>,
    pub issues: Vec<Issue>,
    pub uncovered: BTreeMap<Option<CurrencyCode>, Decimal>,
    pub counts: BTreeMap<&'static str, usize>,
    pub rate_snapshot: Option<String>,
    pub valuation_id: Option<String>,
    /// One-based ordinals in the input stream, including out-of-scope rows.
    pub repaired_rows: Vec<usize>,
    /// Transactions seen whose type code is published with white space around it.
    /// [`Totals::codes`] decides how they are read. The count is the same either way.
    pub padded_codes: usize,
    coverage: Coverage,
    tally: BTreeMap<Key, usize>,
}
impl Report {
    pub fn coverage(&self) -> Coverage {
        self.coverage
    }
    /// Transactions that contributed to one group. Excluded and out-of-scope rows never count.
    pub fn count(&self, key: &Key) -> usize {
        self.tally.get(key).copied().unwrap_or(0)
    }
    /// Contributing transactions for a native or converted group, zero when the group is absent.
    pub fn count_at(&self, period: Option<(i32, u32)>, kind: TxType, c: &CurrencyCode) -> usize {
        self.count(&Key {
            period,
            kind,
            currency: c.clone(),
        })
    }
    pub fn require_complete(self) -> Result<Self> {
        if self.coverage.complete() {
            Ok(self)
        } else {
            Err(TransformError::Incomplete)
        }
    }
    #[cfg(feature = "fx")]
    fn add_converted(&mut self, key: Key, amount: Amount) -> Result<()> {
        use std::collections::btree_map::Entry;
        match self.groups.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(amount);
            }
            Entry::Occupied(mut slot) => match (slot.get_mut(), amount) {
                (Amount::Converted(a), Amount::Converted(b)) => a.add(&b),
                _ => return Err(TransformError::InvalidGroup),
            },
        }
        Ok(())
    }
    /// Look up either native or converted totals without losing working precision.
    pub fn amount_at(
        &self,
        period: Option<(i32, u32)>,
        kind: TxType,
        c: &CurrencyCode,
    ) -> Option<&Amount> {
        self.groups.get(&Key {
            period,
            kind,
            currency: c.clone(),
        })
    }
    /// Native totals only. Use amount_at to access converted amounts.
    pub fn total_for(&self, kind: TxType, c: &CurrencyCode) -> Option<Decimal> {
        self.total_at(None, kind, c)
    }
    pub fn year_total(&self, year: i32, kind: TxType, c: &CurrencyCode) -> Option<Decimal> {
        self.total_at(Some((year, 0)), kind, c)
    }
    fn total_at(
        &self,
        period: Option<(i32, u32)>,
        kind: TxType,
        c: &CurrencyCode,
    ) -> Option<Decimal> {
        match self.amount_at(period, kind, c)? {
            Amount::Native(a) => Some(*a),
            #[cfg(feature = "fx")]
            Amount::Converted(_) => None,
        }
    }
    pub fn rows(&self) -> impl Iterator<Item = TotalRow> + '_ {
        self.groups.iter().map(|(k, v)| TotalRow {
            period: k.period,
            type_code: k.kind.to_string(),
            currency: k.currency.to_string(),
            amount: v.text(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TotalRow {
    pub period: Option<(i32, u32)>,
    pub type_code: String,
    pub currency: String,
    pub amount: String,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Period {
    #[default]
    All,
    Year,
    Month,
    Quarter,
    Fiscal(u32),
}
#[derive(Default)]
pub struct Totals<'a> {
    only: Option<TxType>,
    period: Period,
    limit: Option<usize>,
    codes: Codes,
    #[cfg(feature = "fx")]
    conversion: Option<(&'a CurrencyCode, &'a Snapshot)>,
    #[cfg(feature = "fx")]
    policy: Policy,
    _marker: std::marker::PhantomData<&'a ()>,
}
impl<'a> Totals<'a> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn only(mut self, kind: TxType) -> Self {
        self.only = Some(kind);
        self
    }
    pub fn by_transaction_year(mut self) -> Self {
        self.period = Period::Year;
        self
    }
    pub fn by_month(mut self) -> Self {
        self.period = Period::Month;
        self
    }
    pub fn by_quarter(mut self) -> Self {
        self.period = Period::Quarter;
        self
    }
    pub fn by_fiscal_year(mut self, start_month: u32) -> Result<Self> {
        if !(1..=12).contains(&start_month) {
            return Err(TransformError::InvalidGroup);
        }
        self.period = Period::Fiscal(start_month);
        Ok(self)
    }
    /// Choose how a type code published with white space around it is read.
    ///
    /// As published, `"3 "` is not a known type and the transaction is
    /// unclassifiable. Trimmed, it is a disbursement and joins the other
    /// disbursements. [`Report::padded_codes`] counts such transactions under
    /// either policy.
    pub fn codes(mut self, codes: Codes) -> Self {
        self.codes = codes;
        self
    }
    pub fn collect_issues(self) -> Self {
        self.issue_limit(100)
    }
    pub fn issue_limit(mut self, count: usize) -> Self {
        self.limit = Some(count);
        self
    }
    #[cfg(feature = "fx")]
    pub fn in_currency(mut self, target: &'a CurrencyCode, rates: &'a Snapshot) -> Self {
        self.conversion = Some((target, rates));
        self
    }
    #[cfg(feature = "fx")]
    pub fn policy(mut self, p: Policy) -> Self {
        self.policy = p;
        self
    }
    fn amount(
        &self,
        t: &Transaction,
        default: Option<&CurrencyCode>,
    ) -> std::result::Result<(CurrencyCode, Amount, bool, bool), Problem> {
        let source = t.value.effective_currency(default)?;
        #[cfg(feature = "fx")]
        if let Some((target, snapshot)) = self.conversion {
            let v = snapshot.value(t, default, target, self.policy)?;
            return Ok((
                target.clone(),
                Amount::Converted(v.units),
                source != target,
                v.repaired,
            ));
        }
        if t.value.value_date.is_none() {
            return Err(Problem::MissingDate);
        }
        Ok((source.clone(), Amount::Native(t.value.amount), false, false))
    }
    pub fn for_activity(&self, a: &Activity) -> Result<Report> {
        let mut acc = self.accumulator()?;
        acc.report.activity = a.iati_identifier.clone();
        acc.push(a)?;
        acc.finish()
    }

    pub fn for_activities<'b>(
        &self,
        activities: impl IntoIterator<Item = &'b Activity>,
    ) -> Result<Report> {
        let mut acc = self.accumulator()?;
        for a in activities {
            acc.push(a)?;
        }
        acc.finish()
    }

    pub fn accumulator(&self) -> Result<Accumulator<'_, 'a>> {
        #[cfg(feature = "fx")]
        let mut r = Report::default();
        #[cfg(not(feature = "fx"))]
        let r = Report::default();
        #[cfg(feature = "fx")]
        if let Some((target, rates)) = self.conversion {
            if target.validate().is_err() {
                return Err(TransformError::InvalidGroup);
            }
            r.rate_snapshot = Some(rates.digest().to_owned());
            r.valuation_id = Some(rates.valuation_id(target, self.policy));
        }
        Ok(Accumulator {
            query: self,
            report: r,
            groups: BTreeMap::new(),
            uncovered: BTreeMap::new(),
            failed: false,
        })
    }

    fn append(&self, acc: &mut Accumulator<'_, '_>, a: &Activity) -> Result<()> {
        let r = &mut acc.report;
        for (i, t) in a.transactions.iter().enumerate() {
            r.coverage.seen += 1;
            r.padded_codes += usize::from(t.details.raw_type.as_deref().is_some_and(Codes::padded));
            // The type under the chosen reading of the published code.
            let kind = self.codes.kind(t);
            let value = match kind {
                None => {
                    r.coverage.unclassifiable += 1;
                    Err(Problem::Unknown(t.code_text()))
                }
                Some(kind) if self.only.is_some_and(|k| k != kind) => {
                    r.coverage.out_of_scope += 1;
                    continue;
                }
                Some(_) => {
                    r.coverage.selected += 1;
                    self.amount(t, a.default_currency.as_ref())
                }
            };
            match value {
                Ok((currency, amount, converted, repaired)) => {
                    if converted {
                        r.coverage.converted += 1
                    } else {
                        r.coverage.identity += 1
                    }
                    if repaired {
                        r.coverage.repaired += 1;
                        r.repaired_rows.push(r.coverage.seen)
                    }
                    let (y, m) = (t.date.year(), t.date.month());
                    let period = match self.period {
                        Period::All => None,
                        Period::Year => Some((y, 0)),
                        Period::Quarter => Some((y, m.div_ceil(3))),
                        Period::Month => Some((y, m)),
                        Period::Fiscal(start) => Some((y - i32::from(m < start), 0)),
                    };
                    let key = Key {
                        period,
                        kind: kind.unwrap_or(t.tx_type),
                        currency,
                    };
                    // Clone the key only when a group first appears.
                    if let Some(n) = r.tally.get_mut(&key) {
                        *n += 1;
                    } else {
                        r.tally.insert(key.clone(), 1);
                    }
                    match amount {
                        Amount::Native(v) => acc.groups.entry(key).or_default().add(v),
                        #[cfg(feature = "fx")]
                        Amount::Converted(_) => r.add_converted(key, amount)?,
                    }
                }
                Err(problem) => {
                    let Some(limit) = self.limit else {
                        return Err(TransformError::Row {
                            id: a.iati_identifier.clone(),
                            ordinal: i + 1,
                            problem,
                        });
                    };
                    if !matches!(problem, Problem::Unknown(_)) {
                        r.coverage.excluded += 1;
                    }
                    let code = match &problem {
                        Problem::Unknown(_) => "UnknownType",
                        Problem::Field(FieldError::MissingCurrency) => "MissingCurrency",
                        Problem::Field(_) => "InvalidCurrency",
                        Problem::MissingDate => "MissingDate",
                        #[cfg(feature = "fx")]
                        Problem::Fx(iati_fx::FxError::MissingDate) => "MissingDate",
                        #[cfg(feature = "fx")]
                        Problem::Fx(iati_fx::FxError::MissingRate(..)) => "MissingRate",
                        #[cfg(feature = "fx")]
                        Problem::Fx(_) => "InvalidRate",
                    };
                    *r.counts.entry(code).or_default() += 1;
                    let currency = t
                        .value
                        .currency
                        .as_ref()
                        .or(a.default_currency.as_ref())
                        .cloned();
                    acc.uncovered
                        .entry(currency.clone())
                        .or_default()
                        .add(t.value.amount);
                    if r.issues.len() < limit {
                        r.issues.push(Issue {
                            activity: a.iati_identifier.clone(),
                            transaction: i + 1,
                            reference: t.details.reference.clone(),
                            amount: t.value.amount,
                            currency,
                            reason: problem,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}
pub fn native_totals(a: &Activity) -> Result<Report> {
    Totals::new().for_activity(a)
}

#[cfg(feature = "fx")]
pub fn disbursements_in(a: &Activity, target: &CurrencyCode, rates: &Snapshot) -> Result<Units> {
    let report = Totals::new()
        .only(TxType::Disbursement)
        .in_currency(target, rates)
        .for_activity(a)?;
    if let Some(Amount::Converted(v)) = report.groups.into_values().next() {
        Ok(v)
    } else {
        Err(TransformError::NoMatches)
    }
}
/// The misleading 0.1 `Fixed` placeholder is removed.
#[derive(Debug, Clone, Copy)]
pub enum FxCurrency {
    Native,
}
pub fn aggregate_by_type(a: &[Activity], _: FxCurrency) -> Result<Report> {
    Totals::new().for_activities(a)
}
pub fn aggregate_by_year_and_type(a: &[Activity], _: FxCurrency) -> Result<Report> {
    Totals::new().by_transaction_year().for_activities(a)
}
