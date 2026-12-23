// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! The machine-readable description of an exported dataset.
//!
//! The manifest is the only pointer to the files of a dataset. It is written
//! last and replaced in one step, so a reader that takes its file lists from one
//! reading of the manifest sees one consistent generation. It holds no clock
//! time, so exporting the same bytes with the same settings and the same build
//! reproduces it exactly.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The layout and manifest this version reads and writes. The identifier changes
/// whenever a reader written for the previous one could misread a dataset.
pub const FORMAT: &str = "iati-dataset/v2";
/// The layout of development builds before the first release. It is not read.
pub const PROTOTYPE: &str = "iati-dataset/v1";
pub const FILE: &str = "manifest.json";
/// The directory below the dataset that holds every table.
pub const DATA: &str = "data";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: String,
    pub generator: Generator,
    /// False when any publication is stale or rejected, or when records were left
    /// out of one. Totals then omit refused input.
    pub complete: bool,
    pub settings: Settings,
    pub summary: Summary,
    /// Signed sums for every transaction type and currency across the dataset.
    pub totals: Vec<Total>,
    /// The active files of each table. Read a table from exactly these paths.
    pub tables: BTreeMap<String, Listing>,
    pub publications: Vec<Publication>,
}

/// The program that wrote a dataset. Two datasets with equal generators and
/// settings hold the same rows for the same input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Generator {
    pub name: String,
    pub version: String,
    /// `commit:` and the source revision of a release build, or `source:` and a
    /// digest of the source files of any other build.
    pub build: String,
    /// The version of each library the rows depend on.
    pub crates: BTreeMap<String, String>,
}

/// The active files of one table, in publication order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// The schema identifier, as in the settings.
    pub schema: String,
    pub rows: u64,
    /// Paths below the dataset directory, with forward slashes.
    pub files: Vec<String>,
}

/// Everything that changes the rows written for unchanged input.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Table name to schema identifier.
    pub tables: BTreeMap<String, String>,
    /// Largest accepted distance of a percentage total from 100.
    pub tolerance: String,
    pub strict: bool,
    /// How a code published with white space around it is read: `as-published` or `trimmed`.
    pub codes: String,
    /// True when a record that cannot be accepted is left out and counted. False
    /// when it refuses its whole publication.
    pub omit_invalid_records: bool,
    /// A caller-supplied snapshot label. Absent means each publication's SHA-256.
    pub snapshot: Option<String>,
    pub valuation: Option<Valuation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Valuation {
    pub target: String,
    pub rate_snapshot: String,
    pub valuation_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    pub publications: u64,
    pub current: u64,
    pub stale: u64,
    pub rejected: u64,
    pub activities: u64,
    pub organisations: u64,
    pub transactions: u64,
    pub missing_currency: u64,
    /// Transactions published with more than twelve decimal places.
    pub rounded_amounts: u64,
    /// Transactions whose type code is published with white space around it.
    pub padded_type_codes: u64,
    /// Sector and recipient declarations whose code or vocabulary is published
    /// with white space around it.
    pub padded_classifications: u64,
    /// Records left out because they could not be accepted. Always zero unless
    /// the settings omit invalid records.
    pub omitted_records: u64,
    /// Publications with at least one such record.
    pub incomplete: u64,
    /// Transactions by recipient attribution.
    pub recipients: BTreeMap<String, u64>,
    /// Transactions by sector attribution.
    pub sectors: BTreeMap<String, u64>,
    /// Transactions by conversion status. Empty without rates.
    pub valuations: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Total {
    pub type_code: String,
    /// Absent when neither the transaction nor its activity declares a currency.
    pub currency: Option<String>,
    pub transactions: u64,
    /// Exact signed decimal text.
    pub amount: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// The files hold the latest input.
    Current,
    /// The latest input was refused. The files hold the last accepted input.
    Stale,
    /// The input was refused and there are no files.
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stored {
    /// Path below the dataset directory, with forward slashes.
    pub path: String,
    pub rows: u64,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub dataset: String,
    pub status: Status,
    /// The input that produced the files. For a rejected publication, the refused input.
    pub source: Source,
    /// Why the latest input was refused, and its identity when files are kept.
    pub refused: Option<Refused>,
    /// The `snapshot` value on every row.
    pub snapshot: Option<String>,
    pub version: Option<String>,
    pub activities: u64,
    pub organisations: u64,
    pub transactions: u64,
    pub missing_currency: u64,
    pub rounded_amounts: u64,
    pub padded_type_codes: u64,
    pub padded_classifications: u64,
    /// Records of this publication that were left out. Its rows are then incomplete.
    pub omitted_records: u64,
    /// The first of them, with the reason for each. At most [`OMISSIONS`] are kept.
    pub omitted: Vec<Omission>,
    pub recipients: BTreeMap<String, u64>,
    pub sectors: BTreeMap<String, u64>,
    pub valuations: BTreeMap<String, u64>,
    pub totals: Vec<Total>,
    /// Table name to stored file.
    pub files: BTreeMap<String, Stored>,
}

/// Reasons kept for one publication. The count is always complete.
pub const OMISSIONS: usize = 50;

/// One record that was left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Omission {
    /// One-based position among the records of the publication.
    pub ordinal: u64,
    /// The identifier, when it could be read.
    pub identifier: Option<String>,
    pub error: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    pub error: String,
    pub source: Source,
}

impl Manifest {
    /// Recompute the summary and dataset totals from the publications.
    pub fn summarise(&mut self) {
        let mut summary = Summary {
            publications: self.publications.len() as u64,
            ..Default::default()
        };
        let mut totals = BTreeMap::<(String, Option<String>), (u64, Vec<&str>)>::new();
        for p in &self.publications {
            match p.status {
                Status::Current => summary.current += 1,
                Status::Stale => summary.stale += 1,
                Status::Rejected => summary.rejected += 1,
            }
            summary.activities += p.activities;
            summary.organisations += p.organisations;
            summary.transactions += p.transactions;
            summary.missing_currency += p.missing_currency;
            summary.rounded_amounts += p.rounded_amounts;
            summary.padded_type_codes += p.padded_type_codes;
            summary.padded_classifications += p.padded_classifications;
            summary.omitted_records += p.omitted_records;
            summary.incomplete += u64::from(p.omitted_records > 0);
            for (from, to) in [
                (&p.recipients, &mut summary.recipients),
                (&p.sectors, &mut summary.sectors),
                (&p.valuations, &mut summary.valuations),
            ] {
                for (k, n) in from {
                    *to.entry(k.clone()).or_default() += n;
                }
            }
            for t in &p.totals {
                let slot = totals
                    .entry((t.type_code.clone(), t.currency.clone()))
                    .or_default();
                slot.0 += t.transactions;
                slot.1.push(&t.amount);
            }
        }
        self.totals = totals
            .into_iter()
            .map(|((type_code, currency), (transactions, amounts))| Total {
                type_code,
                currency,
                transactions,
                amount: add(&amounts),
            })
            .collect();
        self.complete = summary.stale == 0 && summary.rejected == 0 && summary.incomplete == 0;
        self.summary = summary;
        self.tables = self.listings();
    }

    /// The active files of every table in the settings, derived from the
    /// publications. A table without rows is listed with no files.
    pub fn listings(&self) -> BTreeMap<String, Listing> {
        let mut tables: BTreeMap<String, Listing> = self
            .settings
            .tables
            .iter()
            .map(|(name, schema)| {
                let listing = Listing {
                    schema: schema.clone(),
                    ..Default::default()
                };
                (name.clone(), listing)
            })
            .collect();
        for publication in &self.publications {
            for (table, stored) in &publication.files {
                let listing = tables.entry(table.clone()).or_default();
                listing.rows += stored.rows;
                listing.files.push(stored.path.clone());
            }
        }
        tables
    }
}

/// Add exact decimal texts of up to twelve places without a fixed-width limit.
fn add(amounts: &[&str]) -> String {
    // Every text was produced from units of 10^-12 that fit 38 digits. Sum the
    // whole and fractional parts apart so the result cannot overflow a decimal.
    let (mut whole, mut part) = (0i128, 0i128);
    for text in amounts {
        let negative = text.starts_with('-');
        let unsigned = text.trim_start_matches('-');
        let (w, f) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let w: i128 = w.parse().unwrap_or(0);
        let f: i128 = format!("{f:0<12}").parse().unwrap_or(0);
        if negative {
            whole -= w;
            part -= f;
        } else {
            whole += w;
            part += f;
        }
    }
    const SCALE: i128 = 1_000_000_000_000;
    whole += part / SCALE;
    part %= SCALE;
    if whole > 0 && part < 0 {
        whole -= 1;
        part += SCALE;
    } else if whole < 0 && part > 0 {
        whole += 1;
        part -= SCALE;
    }
    let sign = if whole < 0 || part < 0 { "-" } else { "" };
    let (whole, part) = (whole.unsigned_abs(), part.unsigned_abs());
    if part == 0 {
        format!("{sign}{whole}")
    } else {
        let part = format!("{part:012}");
        format!("{sign}{whole}.{}", part.trim_end_matches('0'))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exact_decimal_texts_add_across_signs() {
        for (parts, sum) in [
            (vec!["100", "-20"], "80"),
            (vec!["0.000000000001", "-0.000000000002"], "-0.000000000001"),
            (vec!["1.5", "-0.75"], "0.75"),
            (vec!["-1.5", "0.75"], "-0.75"),
            (vec!["-1.5", "2.25"], "0.75"),
            (vec!["0.5", "0.5"], "1"),
            (vec!["-0.5", "-0.5"], "-1"),
            (
                vec!["99999999999999999999999999.999999999999", "0.000000000001"],
                "100000000000000000000000000",
            ),
            (vec![], "0"),
        ] {
            assert_eq!(super::add(&parts), sum, "{parts:?}");
        }
    }
}
