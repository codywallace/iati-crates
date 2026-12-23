// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! One totals question and the rules that group its answer.
//!
//! The `iati` command groups rows through [`Request::group`] as it reads XML.
//! [`Request::sql`] writes the same question for DuckDB or PostgreSQL over an
//! exported dataset. Both follow the rules stated here, so a question has one
//! answer whichever route computes it:
//!
//! 1. A transaction is selected by its type code, compared as text.
//! 2. The period is taken from the transaction date, never from the value date.
//! 3. A code is grouped with the code list it belongs to. An absent vocabulary
//!    means list `1`. Countries have no list.
//! 4. Only an amount without a code is split by the reason it has none.
//! 5. Amounts are summed exactly and a transaction is counted once in each
//!    group, however many parts it has there.
//!
//! How white space around a published code is read is decided earlier, where the
//! rows are built. See [`crate::Codes`].
use chrono::{Datelike, NaiveDate};
use std::collections::BTreeMap;

/// The reporting period, always taken from the transaction date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Period {
    All,
    #[default]
    Year,
    Quarter,
    Month,
}
impl Period {
    pub const ALL: [Period; 4] = [Period::All, Period::Year, Period::Quarter, Period::Month];
    pub fn as_str(self) -> &'static str {
        match self {
            Period::All => "all",
            Period::Year => "year",
            Period::Quarter => "quarter",
            Period::Month => "month",
        }
    }
    /// `2020`, `2020-Q1` or `2020-01`. `None` for all time.
    pub fn label(self, date: NaiveDate) -> Option<String> {
        match self {
            Period::All => None,
            Period::Year => Some(format!("{:04}", date.year())),
            Period::Quarter => Some(format!("{:04}-Q{}", date.year(), date.month().div_ceil(3))),
            Period::Month => Some(format!("{:04}-{:02}", date.year(), date.month())),
        }
    }
}

/// An optional classification to divide each transaction by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum By {
    #[default]
    Nothing,
    Recipient,
    Sector,
}
impl By {
    pub const ALL: [By; 3] = [By::Nothing, By::Recipient, By::Sector];
    pub fn as_str(self) -> &'static str {
        match self {
            By::Nothing => "nothing",
            By::Recipient => "recipient",
            By::Sector => "sector",
        }
    }
    /// The analyst table that holds one row for each part to add up.
    pub fn table(self) -> &'static str {
        match self {
            By::Nothing => "transactions",
            By::Recipient => "recipients",
            By::Sector => "sectors",
        }
    }
    /// The shares policy dimension, when the question divides transactions.
    pub fn dimension(self) -> Option<crate::shares::Dimension> {
        match self {
            By::Nothing => None,
            By::Recipient => Some(crate::shares::Dimension::Recipient),
            By::Sector => Some(crate::shares::Dimension::Sector),
        }
    }
}

/// A totals question.
///
/// ```
/// use iati_transform::request::{By, Part, Period, Request, Share, Tally};
/// let request = Request {
///     only: Some("3".into()),
///     by: By::Recipient,
///     ..Request::default()
/// };
/// let day = "2020-05-17".parse()?;
/// let mut tally = Tally::default();
/// // One disbursement of 100.00, divided 60:40 between two countries.
/// for (code, units) in [("KE", 6000), ("TZ", 4000)] {
///     let part = Part {
///         type_code: "3",
///         date: day,
///         currency: Some("USD"),
///         share: Some(Share {
///             dimension: Some("recipient-country"),
///             vocabulary: None,
///             code: Some(code),
///             basis: "activity-percentage",
///         }),
///     };
///     let group = request.group(&part).expect("a disbursement is selected");
///     tally.add(group, (1, 1), units)?;
/// }
/// let rows = tally.into_rows();
/// assert_eq!(rows.len(), 2);
/// assert_eq!(rows[0].0.code.as_deref(), Some("KE"));
/// assert_eq!((rows[0].1, rows[0].2), (1, 6000));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// Keep one transaction type code, for example `3` for disbursements.
    pub only: Option<String>,
    pub period: Period,
    pub by: By,
    /// Add up converted amounts and report them under this currency. Rows that
    /// could not be converted are left out and must be counted by the caller.
    pub target: Option<String>,
}

/// The classification of one part of a transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share<'a> {
    /// `sector`, `recipient-country` or `recipient-region`. Absent when nothing is attributed.
    pub dimension: Option<&'a str>,
    pub vocabulary: Option<&'a str>,
    /// Absent for an undeclared or unresolved amount.
    pub code: Option<&'a str>,
    /// The shares policy basis, for example `activity-percentage` or `undeclared`.
    pub basis: &'a str,
}

/// One row to add up: a transaction, or one part of a divided transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    pub type_code: &'a str,
    /// The transaction date.
    pub date: NaiveDate,
    /// Explicit currency, else the activity default. Absent when neither is published.
    pub currency: Option<&'a str>,
    /// Present exactly when the request divides by a classification.
    pub share: Option<Share<'a>>,
}

/// The identity of one answer row. Fields are in sort order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Group {
    pub type_code: String,
    /// From the transaction date. Absent for all time.
    pub period: Option<String>,
    /// Recipient or sector code. Absent without a classification or when unattributed.
    pub code: Option<String>,
    /// The code list the code belongs to. Absent for a country and without a code.
    pub vocabulary: Option<String>,
    /// `undeclared` or `unresolved` for an amount that carries no code.
    pub basis: Option<String>,
    /// The target currency of a converted answer, else the source currency.
    pub currency: Option<String>,
}

impl Request {
    /// Whether a transaction of this type code is asked for.
    pub fn selects(&self, type_code: &str) -> bool {
        self.only.as_deref().is_none_or(|only| only == type_code)
    }

    /// The group a part belongs to, or `None` when its type is not asked for.
    pub fn group(&self, part: &Part<'_>) -> Option<Group> {
        if !self.selects(part.type_code) {
            return None;
        }
        let share = part.share.filter(|_| self.by != By::Nothing);
        let code = share.and_then(|s| s.code);
        // The same text means different things in different code lists, so a code
        // is grouped with its list. The shares policy reads an absent vocabulary
        // as list 1, and so does this. Countries have no list.
        let vocabulary = match (code, share) {
            (Some(_), Some(s)) if s.dimension != Some("recipient-country") => {
                Some(s.vocabulary.filter(|v| !v.is_empty()).unwrap_or("1"))
            }
            _ => None,
        };
        // Only an unattributed amount is split by its reason.
        let basis = match (code, share) {
            (None, Some(s)) => Some(s.basis),
            _ => None,
        };
        Some(Group {
            type_code: part.type_code.to_owned(),
            period: self.period.label(part.date),
            code: code.map(str::to_owned),
            vocabulary: vocabulary.map(str::to_owned),
            basis: basis.map(str::to_owned),
            currency: self
                .target
                .clone()
                .or_else(|| part.currency.map(str::to_owned)),
        })
    }
}

/// A sum would not fit 38 digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow;
impl std::fmt::Display for Overflow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a total exceeds 38 digits")
    }
}
impl std::error::Error for Overflow {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sum {
    transactions: u64,
    units: i128,
    /// The transaction last counted, so one with two parts in a group is counted
    /// once. It has no meaning across publications.
    last: Option<(u64, u64)>,
}

/// Exact sums for each group, in integer units of the caller's scale.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    groups: BTreeMap<Group, Sum>,
}
impl Tally {
    /// Add one part. `transaction` identifies the transaction within its
    /// publication, for example by activity and transaction ordinal. Present the
    /// parts of one transaction together: it is then counted once in a group even
    /// when several of its parts fall there.
    pub fn add(
        &mut self,
        group: Group,
        transaction: (u64, u64),
        units: i128,
    ) -> Result<(), Overflow> {
        let slot = self.groups.entry(group).or_default();
        let total = slot.units.checked_add(units).ok_or(Overflow)?;
        if slot.last != Some(transaction) {
            slot.last = Some(transaction);
            slot.transactions += 1;
        }
        slot.units = total;
        Ok(())
    }

    /// Add the groups of another publication. On overflow nothing is added: a
    /// publication counts whole or not at all.
    pub fn merge(&mut self, other: Tally) -> Result<(), Overflow> {
        for (group, sum) in &other.groups {
            if let Some(held) = self.groups.get(group) {
                held.units.checked_add(sum.units).ok_or(Overflow)?;
            }
        }
        for (group, sum) in other.groups {
            let slot = self.groups.entry(group).or_default();
            slot.transactions += sum.transactions;
            slot.units += sum.units;
            // Transaction identities restart in every publication.
            slot.last = None;
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Each group with its distinct transactions and its sum. Type codes written
    /// in one to nine digits are in numeric order, so `2` precedes `11`. Any other
    /// text comes last. Within a type the fields of [`Group`] decide the order.
    pub fn into_rows(self) -> Vec<(Group, u64, i128)> {
        let mut rows: Vec<_> = self
            .groups
            .into_iter()
            .map(|(group, sum)| (group, sum.transactions, sum.units))
            .collect();
        rows.sort_by_key(|(group, ..)| numeric(&group.type_code));
        rows
    }
}

/// The number a type code is ordered by. Only plain digits count: `3 ` and `+3`
/// are text. The SQL written by [`Request::sql`] applies the same rule.
fn numeric(type_code: &str) -> u32 {
    if (1..=9).contains(&type_code.len()) && type_code.bytes().all(|b| b.is_ascii_digit()) {
        type_code.parse().unwrap_or(u32::MAX)
    } else {
        u32::MAX
    }
}

/// A SQL engine that [`Request::sql`] can write for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dialect {
    DuckDb,
    Postgres,
}
impl Dialect {
    pub const ALL: [Dialect; 2] = [Dialect::DuckDb, Dialect::Postgres];
    pub fn as_str(self) -> &'static str {
        match self {
            Dialect::DuckDb => "duckdb",
            Dialect::Postgres => "postgres",
        }
    }
}

/// A text literal. Both engines read a doubled quote as one quote and treat a
/// backslash as an ordinary character under their default settings.
fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

impl Request {
    /// The question as one `SELECT` over the analyst tables `transactions`,
    /// `recipients` and `sectors`.
    ///
    /// The statement groups the codes as the dataset stores them, so export with
    /// the codes policy the answer should follow. Its columns are `type_code`,
    /// `period`, `code`, `vocabulary`, `basis`, `currency`, `transactions` and
    /// `amount`, in the row order of [`Tally::into_rows`]. `period` is omitted for
    /// all time, and `code`, `vocabulary` and `basis` without a classification.
    ///
    /// A converted answer needs a dataset exported with rates. Rows that could
    /// not be converted are left out, as they are by the command.
    pub fn sql(&self, dialect: Dialect) -> String {
        // The amount and the currency it is reported under.
        let (amount, currency) = match &self.target {
            Some(target) => ("converted_amount", literal(target)),
            None => ("amount", "currency".to_owned()),
        };
        let part = |field: &str, width: usize| {
            format!(
                "lpad(CAST(CAST(EXTRACT({field} FROM transaction_date) AS INTEGER) AS VARCHAR), \
                 {width}, '0')"
            )
        };
        let period = match self.period {
            Period::All => None,
            Period::Year => Some(part("year", 4)),
            Period::Quarter => Some(format!(
                "{} || '-Q' || {}",
                part("year", 4),
                part("quarter", 1)
            )),
            Period::Month => Some(format!(
                "{} || '-' || {}",
                part("year", 4),
                part("month", 2)
            )),
        };
        let mut columns = vec![("type_code", "type_code".to_owned())];
        if let Some(period) = period {
            columns.push(("period", period));
        }
        if self.by != By::Nothing {
            columns.push(("code", "code".to_owned()));
            columns.push((
                "vocabulary",
                "CASE WHEN code IS NULL OR dimension = 'recipient-country' THEN NULL \
                 ELSE COALESCE(NULLIF(vocabulary, ''), '1') END"
                    .to_owned(),
            ));
            columns.push(("basis", "CASE WHEN code IS NULL THEN basis END".to_owned()));
        }
        columns.push(("currency", currency));

        let mut sql = String::from("SELECT * FROM (\n  SELECT\n");
        for (name, expression) in &columns {
            if expression == name {
                sql.push_str(&format!("    {name},\n"));
            } else {
                sql.push_str(&format!("    {expression} AS {name},\n"));
            }
        }
        // A transaction with several parts in one group is counted once.
        sql.push_str(
            "    COUNT(DISTINCT (snapshot, dataset, activity_ordinal, transaction_ordinal)) \
             AS transactions,\n",
        );
        sql.push_str(&format!("    SUM({amount}) AS amount\n"));
        sql.push_str(&format!("  FROM {}\n", self.by.table()));
        let mut conditions = vec![];
        if let Some(only) = &self.only {
            conditions.push(format!("type_code = {}", literal(only)));
        }
        if self.target.is_some() {
            conditions.push("converted_amount IS NOT NULL".to_owned());
        }
        if !conditions.is_empty() {
            sql.push_str(&format!("  WHERE {}\n", conditions.join(" AND ")));
        }
        let positions: Vec<String> = (1..=columns.len()).map(|n| n.to_string()).collect();
        sql.push_str(&format!(
            "  GROUP BY {}\n) AS answer\n",
            positions.join(", ")
        ));
        // The order of `Tally::into_rows`: plain digits as numbers, other text
        // last, then the group fields. An absent value sorts first, as `None`
        // does, and text compares by code point.
        let (digits, collation) = match dialect {
            Dialect::DuckDb => ("regexp_full_match(type_code, '[0-9]{1,9}')", ""),
            Dialect::Postgres => ("type_code ~ '^[0-9]{1,9}$'", " COLLATE \"C\""),
        };
        let mut order = vec![format!(
            "CASE WHEN {digits} THEN CAST(type_code AS BIGINT) END NULLS LAST"
        )];
        for (name, _) in &columns {
            order.push(format!("{name}{collation} NULLS FIRST"));
        }
        sql.push_str(&format!("ORDER BY {};\n", order.join(", ")));
        sql
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }
    fn plain<'a>(type_code: &'a str, date: &str, currency: Option<&'a str>) -> Part<'a> {
        Part {
            type_code,
            date: day(date),
            currency,
            share: None,
        }
    }

    #[test]
    fn periods_come_from_the_date_given() {
        let leap = day("2024-02-29");
        assert_eq!(Period::All.label(leap), None);
        assert_eq!(Period::Year.label(leap).as_deref(), Some("2024"));
        assert_eq!(Period::Quarter.label(leap).as_deref(), Some("2024-Q1"));
        assert_eq!(Period::Month.label(leap).as_deref(), Some("2024-02"));
        for (date, quarter) in [
            ("2020-03-31", "2020-Q1"),
            ("2020-04-01", "2020-Q2"),
            ("2020-09-30", "2020-Q3"),
            ("2020-10-01", "2020-Q4"),
            ("2020-12-31", "2020-Q4"),
        ] {
            assert_eq!(Period::Quarter.label(day(date)).as_deref(), Some(quarter));
        }
        // Years before 1000 keep four digits so labels sort as text.
        assert_eq!(
            Period::Year.label(day("0987-01-01")).as_deref(),
            Some("0987")
        );
    }

    #[test]
    fn selection_compares_the_code_as_text() {
        let request = Request {
            only: Some("3".into()),
            ..Request::default()
        };
        assert!(request.selects("3"));
        for other in ["3 ", " 3", "03", "30", "", "4"] {
            assert!(!request.selects(other), "{other:?}");
            assert_eq!(
                request.group(&plain(other, "2020-01-01", Some("USD"))),
                None
            );
        }
        assert!(Request::default().selects("3 "));
    }

    #[test]
    fn a_plain_question_ignores_classifications() {
        let request = Request::default();
        let mut part = plain("3", "2020-06-30", Some("USD"));
        part.share = Some(Share {
            dimension: Some("sector"),
            vocabulary: Some("1"),
            code: Some("11110"),
            basis: "activity",
        });
        let group = request.group(&part).unwrap();
        assert_eq!(
            group,
            Group {
                type_code: "3".into(),
                period: Some("2020".into()),
                code: None,
                vocabulary: None,
                basis: None,
                currency: Some("USD".into()),
            }
        );
    }

    #[test]
    fn a_code_is_grouped_with_its_list_and_only_gaps_are_split_by_reason() {
        let request = Request {
            by: By::Sector,
            period: Period::All,
            ..Request::default()
        };
        let part = |share: Share<'static>| Part {
            share: Some(share),
            ..plain("3", "2020-01-01", None)
        };
        let key = |share| {
            let g = request.group(&part(share)).unwrap();
            (g.code, g.vocabulary, g.basis)
        };
        let text = |s: &str| Some(s.to_owned());
        // An absent or empty vocabulary is list 1.
        for vocabulary in [None, Some(""), Some("1")] {
            let share = Share {
                dimension: Some("sector"),
                vocabulary,
                code: Some("111"),
                basis: "activity",
            };
            assert_eq!(key(share), (text("111"), text("1"), None));
        }
        // The same code in another list is another group.
        let other = Share {
            dimension: Some("sector"),
            vocabulary: Some("2"),
            code: Some("111"),
            basis: "transaction",
        };
        assert_eq!(key(other), (text("111"), text("2"), None));
        // A country has no list. A region has one.
        let country = Share {
            dimension: Some("recipient-country"),
            vocabulary: Some("ignored"),
            code: Some("KE"),
            basis: "activity",
        };
        assert_eq!(key(country), (text("KE"), None, None));
        let region = Share {
            dimension: Some("recipient-region"),
            vocabulary: None,
            code: Some("298"),
            basis: "activity",
        };
        assert_eq!(key(region), (text("298"), text("1"), None));
        // Without a code the reason is the group. With one it never is.
        for basis in ["undeclared", "unresolved"] {
            let gap = Share {
                dimension: None,
                vocabulary: None,
                code: None,
                basis,
            };
            assert_eq!(key(gap), (None, None, text(basis)));
        }
    }

    #[test]
    fn a_converted_answer_is_reported_under_the_target() {
        let request = Request {
            target: Some("EUR".into()),
            ..Request::default()
        };
        for currency in [Some("USD"), Some("GBP"), None] {
            let group = request.group(&plain("3", "2020-01-01", currency)).unwrap();
            assert_eq!(group.currency.as_deref(), Some("EUR"));
        }
        let native = Request::default();
        assert_eq!(
            native
                .group(&plain("3", "2020-01-01", None))
                .unwrap()
                .currency,
            None
        );
    }

    fn group(type_code: &str, currency: &str) -> Group {
        Group {
            type_code: type_code.into(),
            period: Some("2020".into()),
            code: None,
            vocabulary: None,
            basis: None,
            currency: Some(currency.into()),
        }
    }

    #[test]
    fn a_transaction_counts_once_in_a_group_and_signs_are_kept() {
        let mut tally = Tally::default();
        // Two parts of one transaction fall in the same group.
        tally.add(group("3", "USD"), (1, 1), 600).unwrap();
        tally.add(group("3", "USD"), (1, 1), 400).unwrap();
        // A refund from another transaction of the same activity.
        tally.add(group("3", "USD"), (1, 2), -250).unwrap();
        // The same ordinals in another group count there too.
        tally.add(group("3", "GBP"), (1, 2), 5).unwrap();
        let rows = tally.clone().into_rows();
        assert_eq!(
            rows,
            [(group("3", "GBP"), 1, 5), (group("3", "USD"), 2, 750)]
        );
        // Another publication reuses the ordinals. They are different transactions.
        let mut other = Tally::default();
        other.add(group("3", "USD"), (1, 2), 10).unwrap();
        tally.merge(other).unwrap();
        tally.add(group("3", "USD"), (1, 2), 1).unwrap();
        assert_eq!(tally.into_rows()[1], (group("3", "USD"), 4, 761));
    }

    #[test]
    fn a_publication_that_would_overflow_a_total_is_left_out_whole() {
        let partial = |groups: &[(&str, i128)]| {
            let mut tally = Tally::default();
            for (n, (currency, units)) in groups.iter().enumerate() {
                tally
                    .add(group("3", currency), (1, n as u64 + 1), *units)
                    .unwrap();
            }
            tally
        };
        let mut total = Tally::default();
        total
            .merge(partial(&[("GBP", 5), ("USD", i128::MAX - 1)]))
            .unwrap();
        // The first group fits and the second does not. Neither may be added.
        assert_eq!(
            total.merge(partial(&[("GBP", 7), ("USD", 2)])),
            Err(Overflow)
        );
        assert_eq!(
            total.clone().into_rows(),
            [
                (group("3", "GBP"), 1, 5),
                (group("3", "USD"), 1, i128::MAX - 1)
            ]
        );
        // A later publication still merges, and a refund brings the sum back down.
        total.merge(partial(&[("GBP", 7), ("USD", -10)])).unwrap();
        assert_eq!(
            total.clone().into_rows(),
            [
                (group("3", "GBP"), 2, 12),
                (group("3", "USD"), 2, i128::MAX - 11)
            ]
        );
        // One more unit than fits is refused and changes nothing.
        let mut full = Tally::default();
        full.add(group("3", "USD"), (1, 1), i128::MAX).unwrap();
        assert_eq!(full.add(group("3", "USD"), (1, 2), 1), Err(Overflow));
        assert_eq!(full.into_rows(), [(group("3", "USD"), 1, i128::MAX)]);
        assert_eq!(Overflow.to_string(), "a total exceeds 38 digits");
    }

    #[test]
    fn rows_put_type_codes_in_numeric_order_and_other_text_last() {
        let mut tally = Tally::default();
        for (n, code) in ["11", "3 ", "2", "X", "3", "10"].into_iter().enumerate() {
            tally.add(group(code, "USD"), (1, n as u64), 1).unwrap();
        }
        let order: Vec<String> = tally
            .into_rows()
            .into_iter()
            .map(|r| r.0.type_code)
            .collect();
        assert_eq!(order, ["2", "3", "10", "11", "3 ", "X"]);
    }

    #[test]
    fn the_statement_is_stable_and_quotes_what_it_is_given() {
        let plain = Request {
            only: Some("3".into()),
            ..Request::default()
        };
        assert_eq!(
            plain.sql(Dialect::DuckDb),
            "SELECT * FROM (\n  SELECT\n    type_code,\n    \
             lpad(CAST(CAST(EXTRACT(year FROM transaction_date) AS INTEGER) AS VARCHAR), 4, '0') \
             AS period,\n    \
             currency,\n    \
             COUNT(DISTINCT (snapshot, dataset, activity_ordinal, transaction_ordinal)) \
             AS transactions,\n    \
             SUM(amount) AS amount\n  \
             FROM transactions\n  \
             WHERE type_code = '3'\n  \
             GROUP BY 1, 2, 3\n\
             ) AS answer\n\
             ORDER BY CASE WHEN regexp_full_match(type_code, '[0-9]{1,9}') \
             THEN CAST(type_code AS BIGINT) END NULLS LAST, type_code NULLS FIRST, \
             period NULLS FIRST, currency NULLS FIRST;\n"
        );
        // Text from the caller only ever appears as a quoted literal.
        let hostile = Request {
            only: Some("3'; DROP TABLE transactions; --".into()),
            target: Some("E'UR".into()),
            period: Period::All,
            by: By::Sector,
        };
        for dialect in Dialect::ALL {
            let sql = hostile.sql(dialect);
            assert!(
                sql.contains("type_code = '3''; DROP TABLE transactions; --'"),
                "{sql}"
            );
            assert!(sql.contains("'E''UR' AS currency"), "{sql}");
            assert!(sql.contains("FROM sectors\n"), "{sql}");
            assert!(sql.contains("converted_amount IS NOT NULL"), "{sql}");
            assert!(sql.contains("SUM(converted_amount) AS amount"), "{sql}");
            // Every quote in the statement is paired, so no literal is left open.
            assert_eq!(sql.matches('\'').count() % 2, 0, "{sql}");
            assert!(sql.ends_with(";\n"), "{sql}");
        }
        assert!(
            Request::default()
                .sql(Dialect::Postgres)
                .contains("COLLATE \"C\"")
        );
        for by in By::ALL {
            for period in Period::ALL {
                for dialect in Dialect::ALL {
                    let request = Request {
                        by,
                        period,
                        ..Request::default()
                    };
                    let sql = request.sql(dialect);
                    assert!(sql.contains(&format!("FROM {}\n", by.table())), "{sql}");
                    assert_eq!(sql.contains(" AS period"), period != Period::All, "{sql}");
                    assert_eq!(sql.contains(" AS basis"), by != By::Nothing, "{sql}");
                    assert!(!sql.contains("WHERE"), "{sql}");
                }
            }
        }
    }

    #[test]
    fn only_plain_digits_order_as_numbers() {
        for (code, expected) in [
            ("3", 3),
            ("13", 13),
            ("003", 3),
            ("999999999", 999_999_999),
            ("1000000000", u32::MAX),
            ("+3", u32::MAX),
            ("3 ", u32::MAX),
            (" 3", u32::MAX),
            ("-3", u32::MAX),
            ("", u32::MAX),
            ("X", u32::MAX),
            ("\u{663}", u32::MAX),
        ] {
            assert_eq!(numeric(code), expected, "{code:?}");
        }
    }
}
