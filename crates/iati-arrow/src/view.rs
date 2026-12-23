// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Flat analyst tables for SQL engines and dataframes.
//!
//! Each table is keyed by the source occurrence `(snapshot, dataset, activity_ordinal)`.
//! A repeated `iati-identifier` therefore stays two rows. [`Table::Transactions`]
//! holds one row for each transaction element. The share tables divide every
//! transaction once: the parts of one transaction always add up to its amount, and
//! an amount that cannot be attributed stays visible with an empty `code`.
//!
//! Read the publication with `iati_xml::Options { extended: true, .. }`. The default
//! projection omits sectors and recipients, which leaves every share undeclared.
use super::{Error, Occurrence, Pricing, Result, coefficient, days};
use arrow_array::{
    ArrayRef, RecordBatch,
    builder::{
        ArrayBuilder, BooleanBuilder, Date32Builder, Decimal128Builder, StringBuilder,
        UInt64Builder,
    },
};
use arrow_schema::{ArrowError, DataType, Field, Schema, SchemaRef};
use iati_fx::{Direction, FxError, Policy};
pub use iati_transform::Codes;
pub use iati_transform::shares::Basis;
use iati_transform::shares::{Dimension, Rules};
use iati_types::{Activity, Allocation, FieldError, NaiveDate, Transaction};
use rust_decimal::{Decimal, RoundingStrategy};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

/// Storage type of one documented column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Ordinal,
    Date,
    /// Signed money at twelve decimal places.
    Amount,
    /// A declared share between 0 and 100, held exactly.
    Percentage,
    Flag,
}
impl Kind {
    pub fn data_type(self) -> DataType {
        match self {
            Kind::Text => DataType::Utf8,
            Kind::Ordinal => DataType::UInt64,
            Kind::Date => DataType::Date32,
            Kind::Amount => DataType::Decimal128(38, 12),
            Kind::Percentage => DataType::Decimal128(31, 28),
            Kind::Flag => DataType::Boolean,
        }
    }
    /// Engine-neutral name for documentation.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Ordinal => "uint64",
            Kind::Date => "date",
            Kind::Amount => "decimal(38,12)",
            Kind::Percentage => "decimal(31,28)",
            Kind::Flag => "boolean",
        }
    }
}

/// One documented column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: &'static str,
    pub kind: Kind,
    pub nullable: bool,
    pub about: &'static str,
}

trait Cell: Default {
    fn finish(&mut self) -> ArrayRef;
}
#[derive(Default)]
struct Text(StringBuilder);
impl Text {
    fn set(&mut self, v: &str) {
        self.0.append_value(v)
    }
    fn opt(&mut self, v: Option<&str>) {
        self.0.append_option(v)
    }
}
impl Cell for Text {
    fn finish(&mut self) -> ArrayRef {
        Arc::new(self.0.finish())
    }
}
#[derive(Default)]
struct Ordinal(UInt64Builder);
impl Ordinal {
    fn set(&mut self, v: u64) {
        self.0.append_value(v)
    }
    fn opt(&mut self, v: Option<u64>) {
        self.0.append_option(v)
    }
}
impl Cell for Ordinal {
    fn finish(&mut self) -> ArrayRef {
        Arc::new(self.0.finish())
    }
}
#[derive(Default)]
struct Date(Date32Builder);
impl Date {
    fn set(&mut self, v: NaiveDate) {
        self.0.append_value(days(v))
    }
    fn opt(&mut self, v: Option<NaiveDate>) {
        self.0.append_option(v.map(days))
    }
}
impl Cell for Date {
    fn finish(&mut self) -> ArrayRef {
        Arc::new(self.0.finish())
    }
}
struct Amount(Decimal128Builder);
impl Default for Amount {
    fn default() -> Self {
        Self(Decimal128Builder::new().with_data_type(Kind::Amount.data_type()))
    }
}
impl Amount {
    fn set(&mut self, v: i128) {
        self.0.append_value(v)
    }
    fn opt(&mut self, v: Option<i128>) {
        self.0.append_option(v)
    }
}
impl Cell for Amount {
    fn finish(&mut self) -> ArrayRef {
        Arc::new(self.0.finish())
    }
}
struct Percentage(Decimal128Builder);
impl Default for Percentage {
    fn default() -> Self {
        Self(Decimal128Builder::new().with_data_type(Kind::Percentage.data_type()))
    }
}
impl Percentage {
    /// The caller has already checked the value is smaller than 1,000 in size.
    fn opt(&mut self, v: Option<Decimal>) {
        self.0
            .append_option(v.map(|p| p.mantissa() * 10i128.pow(28 - p.scale())))
    }
}
impl Cell for Percentage {
    fn finish(&mut self) -> ArrayRef {
        Arc::new(self.0.finish())
    }
}
#[derive(Default)]
struct Flag(BooleanBuilder);
impl Flag {
    fn opt(&mut self, v: Option<bool>) {
        self.0.append_option(v)
    }
}
impl Cell for Flag {
    fn finish(&mut self) -> ArrayRef {
        Arc::new(self.0.finish())
    }
}

fn schema(table: Table) -> SchemaRef {
    // Descriptions stay in `Table::columns`. Repeating them in every file would
    // cost more than the data of a small publication.
    let fields = table
        .columns()
        .iter()
        .map(|c| Field::new(c.name, c.kind.data_type(), c.nullable))
        .collect::<Vec<_>>();
    let mut meta = HashMap::from([
        ("iati.key".to_owned(), table.key().join(",")),
        ("iati.schema".to_owned(), table.id().to_owned()),
        ("iati.table".to_owned(), table.name().to_owned()),
    ]);
    if let Some(policy) = table.policy() {
        meta.insert("iati.policy".to_owned(), policy.to_owned());
    }
    Arc::new(Schema::new_with_metadata(fields, meta))
}

// One declaration yields the builders, the documented columns and the batch,
// so the published schema cannot drift from the rows that are written.
macro_rules! table {
    ($name:ident { $( $field:ident: $cell:ident, $nullable:literal, $about:literal; )+ }) => {
        #[derive(Default)]
        struct $name { $( $field: $cell, )+ }
        impl $name {
            const COLUMNS: &'static [Column] = &[ $( Column {
                name: stringify!($field),
                kind: Kind::$cell,
                nullable: $nullable,
                about: $about,
            }, )+ ];
            fn finish(&mut self, table: Table) -> Result<RecordBatch> {
                Ok(RecordBatch::try_new(schema(table), vec![ $( self.$field.finish(), )+ ])?)
            }
        }
    };
}

table!(Activities {
    snapshot: Text, false, "Identity of the exact source bytes. A changed publication has a new value.";
    dataset: Text, false, "Name of the publication within the snapshot.";
    activity_ordinal: Ordinal, false, "One-based position of the activity in its publication.";
    activity_id: Text, false, "The published iati-identifier. It can repeat. Join on the occurrence key.";
    reporting_org: Text, true, "Reference of the reporting organisation.";
    title: Text, true, "First title narrative.";
    default_currency: Text, true, "Currency inherited by amounts that declare none.";
    activity_start: Date, true, "Actual start date, or the planned start when no actual date is published.";
    activity_end: Date, true, "Actual end date, or the planned end when no actual date is published.";
    transactions: Ordinal, false, "Number of transaction elements in the activity.";
});

table!(Transactions {
    snapshot: Text, false, "Identity of the exact source bytes. A changed publication has a new value.";
    dataset: Text, false, "Name of the publication within the snapshot.";
    activity_ordinal: Ordinal, false, "One-based position of the activity in its publication.";
    transaction_ordinal: Ordinal, false, "One-based position of the transaction in its activity.";
    activity_id: Text, false, "The published iati-identifier. It can repeat. Join on the occurrence key.";
    reporting_org: Text, true, "Reference of the reporting organisation.";
    transaction_ref: Text, true, "Publisher reference for the transaction. It is optional and can repeat.";
    type_code: Text, false, "Transaction type code. 2 is a commitment, 3 a disbursement and 4 an expenditure. As published unless the dataset trims codes.";
    published_type_code: Text, true, "The type code as published, when trimming changed it. Empty otherwise.";
    transaction_date: Date, false, "Date the transaction took place. Report periods from this date.";
    value_date: Date, true, "Date for currency conversion. Price from this date.";
    amount: Amount, false, "Signed amount in the source currency. A negative value is a refund or correction.";
    exact_amount: Text, true, "The amount as published when it has more than twelve decimal places. The amount column is then rounded half to even.";
    currency: Text, true, "Explicit currency, else the activity default. Empty when neither is published.";
    currency_source: Text, false, "explicit, default-currency or missing.";
    provider_org: Text, true, "Reference of the organisation providing the funds.";
    receiver_org: Text, true, "Reference of the organisation receiving the funds.";
    humanitarian: Flag, true, "Humanitarian flag declared on the transaction.";
    converted_currency: Text, true, "Target currency when a rate snapshot was supplied.";
    converted_amount: Amount, true, "Amount in the target currency. Empty without rates or when no rate applies.";
});

table!(Allocations {
    snapshot: Text, false, "Identity of the exact source bytes. A changed publication has a new value.";
    dataset: Text, false, "Name of the publication within the snapshot.";
    activity_ordinal: Ordinal, false, "One-based position of the activity in its publication.";
    transaction_ordinal: Ordinal, true, "Position of the declaring transaction. Empty for an activity-level declaration.";
    allocation_ordinal: Ordinal, false, "One-based position among the declarations of that activity or transaction.";
    dimension: Text, false, "sector, recipient-country or recipient-region.";
    vocabulary: Text, true, "Published vocabulary. Empty means the default vocabulary.";
    code: Text, false, "Published code. Empty text when the publisher gave none.";
    percentage: Percentage, true, "Published percentage, also when it lies outside 0 to 100. Empty when none is given or when it is 1,000 or more in size.";
});

table!(Shares {
    snapshot: Text, false, "Identity of the exact source bytes. A changed publication has a new value.";
    dataset: Text, false, "Name of the publication within the snapshot.";
    activity_ordinal: Ordinal, false, "One-based position of the activity in its publication.";
    transaction_ordinal: Ordinal, false, "One-based position of the transaction in its activity.";
    share_ordinal: Ordinal, false, "One-based position of this part within the transaction.";
    activity_id: Text, false, "The published iati-identifier. It can repeat. Join on the occurrence key.";
    type_code: Text, false, "Transaction type code, as in the transactions table.";
    transaction_date: Date, false, "Date the transaction took place. Report periods from this date.";
    currency: Text, true, "Explicit currency, else the activity default. Empty when neither is published.";
    dimension: Text, true, "sector, recipient-country or recipient-region. Empty when nothing is attributed.";
    vocabulary: Text, true, "Vocabulary of the code. Empty means the default vocabulary.";
    code: Text, true, "Attributed code. Empty for an undeclared or unresolved amount.";
    basis: Text, false, "transaction, activity, activity-percentage, activity-normalised, undeclared or unresolved.";
    reason: Text, true, "Why an unresolved amount was left whole.";
    percentage: Percentage, true, "Share applied to the transaction. Empty when nothing is attributed.";
    amount: Amount, false, "Part of the transaction amount. The parts of one transaction add up to its amount.";
    converted_amount: Amount, true, "Part of the converted amount, divided by the same shares.";
});

table!(Valuations {
    snapshot: Text, false, "Identity of the exact source bytes. A changed publication has a new value.";
    dataset: Text, false, "Name of the publication within the snapshot.";
    activity_ordinal: Ordinal, false, "One-based position of the activity in its publication.";
    transaction_ordinal: Ordinal, false, "One-based position of the transaction in its activity.";
    target: Text, false, "Target currency.";
    status: Text, false, "converted, or the reason no amount could be priced.";
    converted_amount: Amount, true, "Converted amount rounded half-even to twelve places.";
    converted_28: Text, true, "Converted amount at the full twenty-eight places.";
    rate_snapshot: Text, false, "Digest of the rate snapshot.";
    valuation_id: Text, false, "Identity of the snapshot, target, policy, rounding and pricing code version.";
    series_from: Text, true, "Rate series for the source currency.";
    quote_from: Text, true, "Monthly quote for the source currency.";
    direction_from: Text, true, "Quotation direction for the source currency.";
    series_to: Text, true, "Rate series for the target currency.";
    quote_to: Text, true, "Monthly quote for the target currency.";
    direction_to: Text, true, "Quotation direction for the target currency.";
});

/// The tables of the analyst view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Table {
    Activities,
    Transactions,
    Allocations,
    Recipients,
    Sectors,
    Valuations,
}
impl Table {
    pub const ALL: [Table; 6] = [
        Table::Activities,
        Table::Transactions,
        Table::Allocations,
        Table::Recipients,
        Table::Sectors,
        Table::Valuations,
    ];
    /// Stable table and directory name.
    pub fn name(self) -> &'static str {
        match self {
            Table::Activities => "activities",
            Table::Transactions => "transactions",
            Table::Allocations => "allocations",
            Table::Recipients => "recipients",
            Table::Sectors => "sectors",
            Table::Valuations => "valuations",
        }
    }
    /// Versioned schema identifier stored as `iati.schema` metadata.
    pub fn id(self) -> &'static str {
        match self {
            Table::Activities => "activities/v1",
            Table::Transactions => "transactions/v3",
            Table::Allocations => "allocations/v1",
            Table::Recipients | Table::Sectors => "shares/v1",
            Table::Valuations => "valuations/v1",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Table::Activities => "One row for each activity occurrence.",
            Table::Transactions => {
                "One row for each transaction occurrence. Sum this table for totals by type, period and currency."
            }
            Table::Allocations => {
                "Sectors and recipients exactly as published, for existence filters and custom policies."
            }
            Table::Recipients => {
                "Each transaction divided once among its recipient countries and regions."
            }
            Table::Sectors => "Each transaction divided once among its sectors.",
            Table::Valuations => {
                "Conversion outcome and rate provenance for each transaction. Written only when rates are supplied."
            }
        }
    }
    /// Columns that identify one row.
    pub fn key(self) -> &'static [&'static str] {
        const ACTIVITY: &[&str] = &["snapshot", "dataset", "activity_ordinal"];
        const TRANSACTION: &[&str] = &[
            "snapshot",
            "dataset",
            "activity_ordinal",
            "transaction_ordinal",
        ];
        match self {
            Table::Activities => ACTIVITY,
            Table::Transactions | Table::Valuations => TRANSACTION,
            Table::Allocations => &[
                "snapshot",
                "dataset",
                "activity_ordinal",
                "transaction_ordinal",
                "allocation_ordinal",
            ],
            Table::Recipients | Table::Sectors => &[
                "snapshot",
                "dataset",
                "activity_ordinal",
                "transaction_ordinal",
                "share_ordinal",
            ],
        }
    }
    pub fn columns(self) -> &'static [Column] {
        match self {
            Table::Activities => Activities::COLUMNS,
            Table::Transactions => Transactions::COLUMNS,
            Table::Allocations => Allocations::COLUMNS,
            Table::Recipients | Table::Sectors => Shares::COLUMNS,
            Table::Valuations => Valuations::COLUMNS,
        }
    }
    /// The attribution policy for a share table.
    pub fn policy(self) -> Option<&'static str> {
        match self {
            Table::Recipients => Some("recipient-shares/v1"),
            Table::Sectors => Some("sector-shares/v1"),
            _ => None,
        }
    }
    pub fn schema(self) -> SchemaRef {
        schema(self)
    }
}

/// Weight one batch may reach before [`Builder::push`] refuses an activity.
///
/// Arrow addresses the text of a column with 32-bit offsets and panics beyond
/// them. A small record can ask for a great deal of output, because its identifier
/// and codes are repeated on every transaction and every share. The builder
/// therefore bounds the text any one column can hold, and the number of rows, well
/// before that point. An activity weighs its largest possible row count times the
/// widest text a row repeats plus 64 bytes, plus the texts it stores once. The
/// largest activity in a 12 GB snapshot of published data weighs 17 MiB.
pub const BATCH_WEIGHT: u64 = 1 << 30;
/// Bytes charged for one row besides the widest text it repeats.
const ROW_WEIGHT: u64 = 64;

/// Units of 10^-12 for a published amount, and whether it had to be rounded.
///
/// Publications carry binary floating point noise such as `41.04525792497902`.
/// Refusing them would lose real payments, so the stored amount is rounded half
/// to even and the caller keeps the published text.
fn stored(amount: Decimal) -> Result<(i128, bool)> {
    let exact = amount.normalize();
    if exact.scale() <= 12 {
        return Ok((coefficient(exact)?, false));
    }
    let rounded = exact.round_dp_with_strategy(12, RoundingStrategy::MidpointNearestEven);
    Ok((coefficient(rounded)?, true))
}

/// Counts for reconciliation. Every transaction is counted once in each map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub activities: u64,
    pub transactions: u64,
    /// Transactions with neither an explicit nor a default currency.
    pub missing_currency: u64,
    /// Transactions published with more than twelve decimal places. Their stored
    /// amount is rounded half to even and the published text is kept beside it.
    pub rounded: u64,
    /// Transactions whose type code is published with white space around it. The
    /// count is the same under either [`Codes`] policy.
    pub padded_type_codes: u64,
    /// Sector and recipient declarations whose code or vocabulary is published
    /// with white space around it.
    pub padded_classifications: u64,
    /// Transactions by recipient attribution.
    pub recipients: BTreeMap<Basis, u64>,
    /// Transactions by sector attribution.
    pub sectors: BTreeMap<Basis, u64>,
    /// Transactions by conversion status. Empty without rates.
    pub valuations: BTreeMap<&'static str, u64>,
    rows: BTreeMap<Table, u64>,
}
impl Summary {
    /// Rows produced so far for one table.
    pub fn rows(&self, table: Table) -> u64 {
        self.rows.get(&table).copied().unwrap_or(0)
    }
    /// Add the counts of another publication.
    pub fn merge(&mut self, other: &Summary) {
        self.activities += other.activities;
        self.transactions += other.transactions;
        self.missing_currency += other.missing_currency;
        self.rounded += other.rounded;
        self.padded_type_codes += other.padded_type_codes;
        self.padded_classifications += other.padded_classifications;
        for (k, n) in &other.recipients {
            *self.recipients.entry(*k).or_default() += n;
        }
        for (k, n) in &other.sectors {
            *self.sectors.entry(*k).or_default() += n;
        }
        for (k, n) in &other.valuations {
            *self.valuations.entry(k).or_default() += n;
        }
        for (k, n) in &other.rows {
            *self.rows.entry(*k).or_default() += n;
        }
    }
}

/// One drained set of batches. `valuations` is present only when rates were supplied.
pub struct Batches {
    pub activities: RecordBatch,
    pub transactions: RecordBatch,
    pub allocations: RecordBatch,
    pub recipients: RecordBatch,
    pub sectors: RecordBatch,
    pub valuations: Option<RecordBatch>,
}
impl Batches {
    pub fn get(&self, table: Table) -> Option<&RecordBatch> {
        match table {
            Table::Activities => Some(&self.activities),
            Table::Transactions => Some(&self.transactions),
            Table::Allocations => Some(&self.allocations),
            Table::Recipients => Some(&self.recipients),
            Table::Sectors => Some(&self.sectors),
            Table::Valuations => self.valuations.as_ref(),
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = (Table, &RecordBatch)> {
        Table::ALL
            .into_iter()
            .filter_map(|t| Some((t, self.get(t)?)))
    }
}

struct Priced<'a> {
    status: &'static str,
    units: Option<i128>,
    exact: Option<String>,
    from: Option<&'a iati_fx::Observation>,
    to: Option<&'a iati_fx::Observation>,
}

fn direction(d: Direction) -> &'static str {
    match d {
        Direction::UnitsPerUsd => "UnitsPerUsd",
        Direction::UsdPerUnit => "UsdPerUnit",
    }
}

/// Appends occurrences and drains bounded Arrow batches.
///
/// ```
/// use iati_arrow::{Occurrence, view};
/// let xml = "<iati-activities version='2.03'><iati-activity default-currency='USD'>\
///   <iati-identifier>XM-DEMO-1</iati-identifier><recipient-country code='KE'/>\
///   <transaction><transaction-type code='3'/><transaction-date iso-date='2024-02-29'/>\
///   <value value-date='2024-02-28'>-20</value></transaction></iati-activity></iati-activities>";
/// let options = iati_xml::Options { extended: true, ..Default::default() };
/// let mut view = view::Builder::new();
/// for (n, activity) in iati_xml::with_options(xml.as_bytes(), options).enumerate() {
///     view.push(Occurrence {
///         snapshot: "2024-03-01",
///         dataset: "demo",
///         activity_ordinal: n as u64 + 1,
///         activity: &activity?,
///     })?;
/// }
/// let batches = view.finish()?;
/// assert_eq!(batches.transactions.num_rows(), 1);
/// assert_eq!(view.summary().recipients[&view::Basis::Activity], 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct Builder<'p> {
    pricing: Option<Pricing<'p>>,
    valuation_id: Option<String>,
    tolerance: Decimal,
    codes: Codes,
    previous: Option<(String, String, u64)>,
    activities: Activities,
    transactions: Transactions,
    allocations: Allocations,
    recipients: Shares,
    sectors: Shares,
    valuations: Valuations,
    /// Which tables to build, in the order of [`Table::ALL`].
    wanted: [bool; 6],
    buffered: usize,
    /// An upper bound on the bytes buffered in any one column since the last drain.
    weight: u64,
    summary: Summary,
}
impl Default for Builder<'_> {
    fn default() -> Self {
        Self::new()
    }
}
impl<'p> Builder<'p> {
    pub fn new() -> Self {
        Self {
            pricing: None,
            valuation_id: None,
            tolerance: Decimal::ZERO,
            codes: Codes::AsPublished,
            previous: None,
            activities: Activities::default(),
            transactions: Transactions::default(),
            allocations: Allocations::default(),
            recipients: Shares::default(),
            sectors: Shares::default(),
            valuations: Valuations::default(),
            wanted: [true; 6],
            buffered: 0,
            weight: 0,
            summary: Summary::default(),
        }
    }
    /// Build only these tables. A query that reads one table then pays for one.
    ///
    /// A table left out stays empty in every batch and counts no rows. The summary
    /// tallies recipients and sectors only for a share table that is built. Keys,
    /// codes, currencies and amounts are checked as before, and the summary's
    /// transaction and conversion counts are complete either way.
    pub fn only(mut self, tables: &[Table]) -> Self {
        self.wanted = Table::ALL.map(|table| tables.contains(&table));
        self
    }
    /// Price every transaction at the monthly rate for its value date.
    /// A transaction that cannot be priced keeps an empty converted amount
    /// and a reason in the valuations table.
    pub fn pricing(mut self, pricing: Pricing<'p>) -> Self {
        self.valuation_id = Some(pricing.1.valuation_id(pricing.0, Policy::ValueDate));
        self.pricing = Some(pricing);
        self
    }
    /// Accept activity percentages whose total lies within this distance of 100
    /// and rescale them. The default of zero requires exactly 100, as the standard does.
    pub fn tolerance(mut self, tolerance: Decimal) -> Self {
        self.tolerance = tolerance.abs();
        self
    }
    /// Choose how a code published with white space around it is read.
    ///
    /// As published, `"3 "` stays its own type code. Trimmed, the type code, the
    /// codes and the vocabularies of the share tables lose surrounding white
    /// space, and `published_type_code` keeps the text of a type code that
    /// changed. The allocations table is as published under either policy, and
    /// the summary counts the affected rows either way.
    pub fn codes(mut self, codes: Codes) -> Self {
        self.codes = codes;
        self
    }
    pub fn summary(&self) -> &Summary {
        &self.summary
    }
    /// Rows buffered in the largest table since the last drain.
    pub fn buffered(&self) -> usize {
        self.buffered
    }

    /// Append one activity occurrence to every table. Keys must strictly increase.
    /// A rejected occurrence appends nothing, so the builder stays usable.
    ///
    /// Drain with [`Builder::finish`] once [`Builder::buffered`] reaches a batch
    /// size. An activity that would take a batch past [`BATCH_WEIGHT`] is refused.
    pub fn push(&mut self, o: Occurrence<'_>) -> Result<()> {
        let a = o.activity;
        if o.snapshot.trim().is_empty()
            || o.dataset.trim().is_empty()
            || a.iati_identifier.trim().is_empty()
            || o.activity_ordinal == 0
        {
            return Err(Error::Key);
        }
        if let Some((snapshot, dataset, ordinal)) = &self.previous
            && (snapshot.as_str(), dataset.as_str(), *ordinal)
                >= (o.snapshot, o.dataset, o.activity_ordinal)
        {
            return Err(Error::Key);
        }
        if let Some(c) = &a.default_currency {
            c.validate()?;
        }
        // Complete every fallible step before the first append.
        let mut checked = Vec::with_capacity(a.transactions.len());
        for t in &a.transactions {
            t.validate_code()?;
            if let Some(c) = &t.value.currency {
                c.validate()?;
            }
            let (units, rounded) = stored(t.value.amount)?;
            let priced = match self.pricing {
                Some(pricing) => Some(price(pricing, a, t)?),
                None => None,
            };
            checked.push((units, rounded, priced));
        }

        let id = a.iati_identifier.as_str();
        let reporting = a.reporting_org.as_ref().and_then(|r| r.ref_id.as_deref());
        let title = a
            .details
            .narratives
            .iter()
            .find(|n| n.field == "title" && !n.text.is_empty())
            .map(|n| n.text.as_str());
        // Bound what this activity appends before appending any of it. Each
        // transaction has one row, and at most one share row for each declaration
        // that could apply to it. A row repeats the keys, the identifier, the type
        // code and one classification. The other texts are stored once.
        let shared = a.details.allocations.len() as u64;
        let rows = a
            .transactions
            .iter()
            .map(|t| (shared + t.details.allocations.len() as u64).max(1))
            .fold(shared + 1, u64::saturating_add);
        let length = |text: Option<&str>| text.map_or(0, str::len) as u64;
        let repeated = a
            .details
            .allocations
            .iter()
            .chain(a.transactions.iter().flat_map(|t| &t.details.allocations))
            .flat_map(|item| {
                [
                    item.code.len(),
                    item.dimension.len(),
                    item.vocabulary.as_deref().map_or(0, str::len),
                ]
            })
            // A type code is a short number unless the publisher wrote other text.
            .chain(
                a.transactions
                    .iter()
                    .map(|t| t.details.raw_type.as_deref().map_or(10, str::len)),
            )
            .chain([o.snapshot.len(), o.dataset.len(), id.len()])
            .chain(reporting.map(str::len))
            .max()
            .unwrap_or(0) as u64;
        let once = a
            .transactions
            .iter()
            .map(|t| {
                length(t.details.reference.as_deref())
                    + length(t.provider_org.as_ref().and_then(|r| r.ref_id.as_deref()))
                    + length(t.receiver_org.as_ref().and_then(|r| r.ref_id.as_deref()))
            })
            .fold(length(title), u64::saturating_add);
        let weight = self
            .weight
            .saturating_add(rows.saturating_mul(repeated.saturating_add(ROW_WEIGHT)))
            .saturating_add(once);
        if weight > BATCH_WEIGHT {
            return Err(Error::Arrow(ArrowError::InvalidArgumentError(format!(
                "this activity can add {rows} rows that each repeat up to {repeated} bytes \
                 of text, which takes one batch past {} MiB. Drain the builder sooner. \
                 If it was empty, this is not a plausible activity",
                BATCH_WEIGHT >> 20
            ))));
        }
        self.weight = weight;
        let target = self.pricing.map(|(target, _)| target.as_str());
        let wanted = self.wanted;
        let builds = |table: Table| wanted[table as usize];
        let codes = self.codes;
        self.summary.activities += 1;
        self.summary.padded_classifications += a
            .details
            .allocations
            .iter()
            .chain(a.transactions.iter().flat_map(|t| &t.details.allocations))
            .filter(|item| {
                Codes::padded(&item.code) || item.vocabulary.as_deref().is_some_and(Codes::padded)
            })
            .count() as u64;
        if builds(Table::Activities) {
            let row = &mut self.activities;
            row.snapshot.set(o.snapshot);
            row.dataset.set(o.dataset);
            row.activity_ordinal.set(o.activity_ordinal);
            row.activity_id.set(id);
            row.reporting_org.opt(reporting);
            row.title.opt(title);
            row.default_currency
                .opt(a.default_currency.as_ref().map(|c| c.as_str()));
            row.activity_start.opt(a.activity_start);
            row.activity_end.opt(a.activity_end);
            row.transactions.set(a.transactions.len() as u64);
            *self.summary.rows.entry(Table::Activities).or_default() += 1;
        }

        let mut declare = |transaction: Option<u64>, items: &[Allocation]| {
            if !builds(Table::Allocations) {
                return;
            }
            let row = &mut self.allocations;
            for (i, item) in items.iter().enumerate() {
                row.snapshot.set(o.snapshot);
                row.dataset.set(o.dataset);
                row.activity_ordinal.set(o.activity_ordinal);
                row.transaction_ordinal.opt(transaction);
                row.allocation_ordinal.set(i as u64 + 1);
                row.dimension.set(&item.dimension);
                row.vocabulary.opt(item.vocabulary.as_deref());
                // A lenient reader keeps a declaration without a code as an empty text.
                row.code.set(&item.code);
                // Kept as published, also outside 0 to 100, so a reader can see why
                // the share tables left the amount whole. The column holds three
                // integer digits. Nothing larger can be stored.
                row.percentage
                    .opt(item.percentage.filter(|p| p.abs() < Decimal::ONE_THOUSAND));
            }
            *self.summary.rows.entry(Table::Allocations).or_default() += items.len() as u64;
        };
        declare(None, &a.details.allocations);
        for (i, t) in a.transactions.iter().enumerate() {
            declare(Some(i as u64 + 1), &t.details.allocations);
        }

        for (i, (t, (units, rounded, priced))) in a.transactions.iter().zip(&checked).enumerate() {
            let ordinal = i as u64 + 1;
            let (currency, source) = match (&t.value.currency, &a.default_currency) {
                (Some(c), _) => (Some(c.as_str()), "explicit"),
                (None, Some(c)) => (Some(c.as_str()), "default-currency"),
                (None, None) => (None, "missing"),
            };
            let published = t.code_text();
            let code = codes.read(&published);
            self.summary.padded_type_codes += u64::from(Codes::padded(&published));
            let converted = priced.as_ref().and_then(|p| p.units);
            if builds(Table::Transactions) {
                let row = &mut self.transactions;
                row.snapshot.set(o.snapshot);
                row.dataset.set(o.dataset);
                row.activity_ordinal.set(o.activity_ordinal);
                row.transaction_ordinal.set(ordinal);
                row.activity_id.set(id);
                row.reporting_org.opt(reporting);
                row.transaction_ref.opt(t.details.reference.as_deref());
                row.type_code.set(code);
                row.published_type_code
                    .opt((code != published).then_some(published.as_str()));
                row.transaction_date.set(t.date);
                row.value_date.opt(t.value.value_date);
                row.amount.set(*units);
                let published = rounded.then(|| t.value.amount.normalize().to_string());
                row.exact_amount.opt(published.as_deref());
                row.currency.opt(currency);
                row.currency_source.set(source);
                row.provider_org
                    .opt(t.provider_org.as_ref().and_then(|r| r.ref_id.as_deref()));
                row.receiver_org
                    .opt(t.receiver_org.as_ref().and_then(|r| r.ref_id.as_deref()));
                row.humanitarian.opt(t.details.humanitarian);
                row.converted_currency
                    .opt(target.filter(|_| converted.is_some()));
                row.converted_amount.opt(converted);
            }
            self.summary.transactions += 1;
            self.summary.missing_currency += u64::from(currency.is_none());
            self.summary.rounded += u64::from(*rounded);

            if let (Some(p), Some((target, rates)), Some(valuation)) =
                (priced, self.pricing, self.valuation_id.as_deref())
            {
                *self.summary.valuations.entry(p.status).or_default() += 1;
                if builds(Table::Valuations) {
                    let row = &mut self.valuations;
                    row.snapshot.set(o.snapshot);
                    row.dataset.set(o.dataset);
                    row.activity_ordinal.set(o.activity_ordinal);
                    row.transaction_ordinal.set(ordinal);
                    row.target.set(target.as_str());
                    row.status.set(p.status);
                    row.converted_amount.opt(p.units);
                    row.converted_28.opt(p.exact.as_deref());
                    row.rate_snapshot.set(rates.digest());
                    row.valuation_id.set(valuation);
                    row.series_from.opt(p.from.map(|q| q.series.as_str()));
                    row.quote_from.opt(p.from.map(|q| q.rate.as_str()));
                    row.direction_from
                        .opt(p.from.map(|q| direction(q.direction)));
                    row.series_to.opt(p.to.map(|q| q.series.as_str()));
                    row.quote_to.opt(p.to.map(|q| q.rate.as_str()));
                    row.direction_to.opt(p.to.map(|q| direction(q.direction)));
                    *self.summary.rows.entry(Table::Valuations).or_default() += 1;
                }
            }

            for (dimension, table) in [
                (Dimension::Recipient, Table::Recipients),
                (Dimension::Sector, Table::Sectors),
            ] {
                if !builds(table) {
                    continue;
                }
                let rules = Rules {
                    tolerance: self.tolerance,
                    codes,
                };
                let division = rules.divide(dimension, a, t);
                let (rows, tally) = match dimension {
                    Dimension::Recipient => (&mut self.recipients, &mut self.summary.recipients),
                    Dimension::Sector => (&mut self.sectors, &mut self.summary.sectors),
                };
                let native = division.units(*units);
                let priced = converted.map(|c| division.units(c));
                for (n, amount) in native.iter().enumerate() {
                    let part = division.parts.get(n);
                    let item = part.map(|p| p.allocation);
                    rows.snapshot.set(o.snapshot);
                    rows.dataset.set(o.dataset);
                    rows.activity_ordinal.set(o.activity_ordinal);
                    rows.transaction_ordinal.set(ordinal);
                    rows.share_ordinal.set(n as u64 + 1);
                    rows.activity_id.set(id);
                    rows.type_code.set(code);
                    rows.transaction_date.set(t.date);
                    rows.currency.opt(currency);
                    rows.dimension.opt(item.map(|a| a.dimension.as_str()));
                    rows.vocabulary
                        .opt(item.and_then(|a| a.vocabulary.as_deref().map(|v| codes.read(v))));
                    rows.code.opt(item.map(|a| codes.read(&a.code)));
                    rows.basis.set(division.basis.as_str());
                    rows.reason.opt(division.reason);
                    rows.percentage.opt(part.map(|p| p.percentage));
                    rows.amount.set(*amount);
                    rows.converted_amount.opt(priced.as_ref().map(|p| p[n]));
                }
                let (basis, parts) = (division.basis, native.len() as u64);
                *tally.entry(basis).or_default() += 1;
                *self.summary.rows.entry(table).or_default() += parts;
            }
        }
        if builds(Table::Transactions) {
            let n = a.transactions.len() as u64;
            *self.summary.rows.entry(Table::Transactions).or_default() += n;
        }
        self.buffered = self
            .buffered
            .saturating_add(a.transactions.len().max(1))
            .max(self.allocations.code.0.len())
            .max(self.recipients.code.0.len())
            .max(self.sectors.code.0.len());
        match &mut self.previous {
            Some((snapshot, dataset, ordinal))
                if snapshot == o.snapshot && dataset == o.dataset =>
            {
                *ordinal = o.activity_ordinal
            }
            previous => *previous = Some((o.snapshot.into(), o.dataset.into(), o.activity_ordinal)),
        }
        Ok(())
    }

    /// Build the buffered rows and reset the buffers. The key order and the
    /// summary carry over, so a long publication can be drained in bounded batches.
    pub fn finish(&mut self) -> Result<Batches> {
        self.buffered = 0;
        self.weight = 0;
        Ok(Batches {
            activities: self.activities.finish(Table::Activities)?,
            transactions: self.transactions.finish(Table::Transactions)?,
            allocations: self.allocations.finish(Table::Allocations)?,
            recipients: self.recipients.finish(Table::Recipients)?,
            sectors: self.sectors.finish(Table::Sectors)?,
            valuations: match self.pricing {
                Some(_) => Some(self.valuations.finish(Table::Valuations)?),
                None => None,
            },
        })
    }
}

/// Row-level conversion outcomes become a status. Only a failure of the rate
/// snapshot itself is an error.
fn price<'a>(
    (target, rates): Pricing<'a>,
    activity: &'a Activity,
    t: &'a Transaction,
) -> Result<Priced<'a>> {
    let unpriced = |status| Priced {
        status,
        units: None,
        exact: None,
        from: None,
        to: None,
    };
    let value = match rates.value(
        t,
        activity.default_currency.as_ref(),
        target,
        Policy::ValueDate,
    ) {
        Ok(value) => value,
        Err(FxError::MissingRate(..)) => return Ok(unpriced("missing-rate")),
        Err(FxError::Field(FieldError::MissingCurrency)) => {
            return Ok(unpriced("missing-currency"));
        }
        Err(FxError::MissingDate) => return Ok(unpriced("missing-value-date")),
        Err(FxError::Arithmetic) => return Ok(unpriced("out-of-range")),
        Err(FxError::Conflict) => return Ok(unpriced("conflicting-quotes")),
        Err(FxError::InvalidRate) => return Ok(unpriced("invalid-period")),
        Err(other) => return Err(other.into()),
    };
    let units = value
        .units
        .rounded(12)
        .ok()
        .and_then(|d| coefficient(d).ok());
    let Some(units) = units else {
        return Ok(unpriced("out-of-range"));
    };
    Ok(Priced {
        status: "converted",
        units: Some(units),
        exact: Some(value.units.text(28)?),
        from: value.from,
        to: value.to,
    })
}

/// Recommended Parquet settings: Snappy pages, bounded row groups and the
/// schema identifiers as plain file metadata for readers that ignore Arrow schemas.
#[cfg(feature = "parquet")]
pub fn properties(table: Table) -> parquet::file::properties::WriterProperties {
    use parquet::file::metadata::KeyValue;
    let schema = table.schema();
    let mut meta: Vec<_> = schema
        .metadata()
        .iter()
        .map(|(k, v)| KeyValue::new(k.clone(), v.clone()))
        .collect();
    meta.sort_by(|a, b| a.key.cmp(&b.key));
    parquet::file::properties::WriterProperties::builder()
        .set_compression(parquet::basic::Compression::SNAPPY)
        .set_max_row_group_size(ROW_GROUP)
        .set_created_by(concat!("iati-arrow ", env!("CARGO_PKG_VERSION")).to_owned())
        .set_key_value_metadata(Some(meta))
        .build()
}
/// Rows in one Parquet row group, and a sensible bound for one drained batch.
pub const ROW_GROUP: usize = 131_072;

/// One Parquet stream for each table. Stage the outputs and publish them
/// together only after the input has ended cleanly.
#[cfg(feature = "parquet")]
pub struct Writer<W: std::io::Write + Send> {
    outputs: Vec<(Table, parquet::arrow::ArrowWriter<W>)>,
}
#[cfg(feature = "parquet")]
impl<W: std::io::Write + Send> Writer<W> {
    /// Open one output for each table. The valuations table is opened only when priced.
    pub fn new(priced: bool, mut open: impl FnMut(Table) -> std::io::Result<W>) -> Result<Self> {
        let mut outputs = vec![];
        for table in Table::ALL {
            if table == Table::Valuations && !priced {
                continue;
            }
            let sink = open(table).map_err(parquet::errors::ParquetError::from)?;
            outputs.push((
                table,
                parquet::arrow::ArrowWriter::try_new(
                    sink,
                    table.schema(),
                    Some(properties(table)),
                )?,
            ));
        }
        Ok(Self { outputs })
    }
    pub fn write(&mut self, batches: &Batches) -> Result<()> {
        for (table, out) in &mut self.outputs {
            if let Some(batch) = batches.get(*table).filter(|b| b.num_rows() > 0) {
                out.write(batch)?;
            }
        }
        Ok(())
    }
    /// Write every footer and return the outputs for syncing and checksums.
    pub fn close(self) -> Result<Vec<(Table, W)>> {
        self.outputs
            .into_iter()
            .map(|(table, out)| Ok((table, out.into_inner()?)))
            .collect()
    }
}
