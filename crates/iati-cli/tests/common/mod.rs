// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Helpers shared by the tests of the `iati` command.
// Each test file uses its own part of these.
#![allow(dead_code, unused_imports)]
pub use iati::arrow::{
    arrow_array::{Array, Decimal128Array, RecordBatch, StringArray, UInt64Array},
    parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder,
};
pub use iati_cli::{
    dataset,
    manifest::{Manifest, Status},
    sample,
};
pub use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub struct Run {
    pub code: i32,
    pub out: String,
    pub err: String,
}

pub fn iati<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_iati"))
        .args(args)
        .output()
        .expect("the command starts");
    Run {
        code: output.status.code().expect("an exit code"),
        out: String::from_utf8(output.stdout).expect("UTF-8 output"),
        err: String::from_utf8(output.stderr).expect("UTF-8 diagnostics"),
    }
}

pub fn text(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 test path")
}

pub fn sample_dir(root: &Path) -> PathBuf {
    let dir = root.join("sample");
    sample::write(&dir, false).expect("sample files");
    dir
}

pub fn manifest(out: &Path) -> Manifest {
    dataset::read_manifest(out)
        .expect("a readable manifest")
        .expect("a manifest")
}

/// Every stored byte below a dataset directory, keyed by relative path.
pub fn tree(out: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("a readable directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(root, &path, found);
            } else if path.file_name().is_some_and(|n| n != ".lock") {
                let name = path
                    .strip_prefix(root)
                    .expect("a path below the root")
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                found.insert(name, fs::read(&path).expect("a readable file"));
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(out, out, &mut found);
    found
}

pub fn batches(path: &Path) -> Vec<RecordBatch> {
    ParquetRecordBatchReaderBuilder::try_new(fs::File::open(path).expect("a stored table"))
        .expect("Parquet metadata")
        .build()
        .expect("a Parquet reader")
        .map(|batch| batch.expect("a decoded batch"))
        .collect()
}

pub fn strings(batch: &RecordBatch, name: &str) -> Vec<Option<String>> {
    let column: &StringArray = batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref())
        .expect("a text column");
    column.iter().map(|v| v.map(str::to_owned)).collect()
}

pub fn numbers(batch: &RecordBatch, name: &str) -> Vec<u64> {
    let column: &UInt64Array = batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref())
        .expect("an ordinal column");
    column.values().to_vec()
}

pub fn amounts(batch: &RecordBatch, name: &str) -> Vec<i128> {
    let column: &Decimal128Array = batch
        .column_by_name(name)
        .and_then(|c| c.as_any().downcast_ref())
        .expect("an amount column");
    assert_eq!(column.scale(), 12, "amounts carry twelve decimal places");
    column.values().to_vec()
}

pub const UNIT: i128 = 1_000_000_000_000;

pub fn payment(date: &str, value_date: &str, currency: Option<&str>, amount: &str) -> String {
    let currency = currency.map_or(String::new(), |c| format!(r#" currency="{c}""#));
    format!(
        r#"<transaction><transaction-type code="3"/><transaction-date iso-date="{date}"/><value{currency} value-date="{value_date}">{amount}</value></transaction>"#
    )
}

pub fn activity(id: &str, default_currency: Option<&str>, body: &str) -> String {
    let currency =
        default_currency.map_or(String::new(), |c| format!(r#" default-currency="{c}""#));
    format!(
        r#"<iati-activity{currency} xml:lang="en"><iati-identifier>{id}</iati-identifier><reporting-org ref="XM-DEMO" type="21"><narrative>Example</narrative></reporting-org><title><narrative>Example</narrative></title><description><narrative>Example</narrative></description><participating-org ref="XM-DEMO" role="1"><narrative>Example</narrative></participating-org><activity-status code="2"/><activity-date type="1" iso-date="2019-09-01"/>{body}</iati-activity>"#
    )
}

pub fn publication(activities: &[String]) -> String {
    format!(
        r#"<iati-activities version="2.03">{}</iati-activities>"#,
        activities.concat()
    )
}

pub fn two_publications(dir: &Path) -> (PathBuf, PathBuf) {
    fs::create_dir_all(dir).expect("an input directory");
    let (a, b) = (dir.join("a.xml"), dir.join("b.xml"));
    let one = payment("2020-02-01", "2020-02-01", None, "10.50");
    fs::write(&a, publication(&[activity("XM-DEMO-A", Some("USD"), &one)])).expect("a.xml");
    let two = payment("2021-03-01", "2021-03-01", Some("EUR"), "7");
    fs::write(&b, publication(&[activity("XM-DEMO-B", Some("USD"), &two)])).expect("b.xml");
    (a, b)
}

/// The stored file of one table for one publication, as the manifest names it.
pub fn file_of(out: &Path, table: &str, dataset: &str) -> PathBuf {
    let manifest = manifest(out);
    let publication = manifest
        .publications
        .iter()
        .find(|p| p.dataset == dataset)
        .unwrap_or_else(|| panic!("{dataset} is not in the manifest"));
    let file = publication
        .files
        .get(table)
        .unwrap_or_else(|| panic!("{dataset} has no {table} file"));
    out.join(&file.path)
}

/// The path below the dataset directory that the manifest gives a stored file.
pub fn listed(out: &Path, table: &str, dataset: &str) -> String {
    let manifest = manifest(out);
    let publication = manifest
        .publications
        .iter()
        .find(|p| p.dataset == dataset)
        .unwrap_or_else(|| panic!("{dataset} is not in the manifest"));
    publication.files[table].path.clone()
}

/// What a reader that follows the manifest can reach: the manifest and the
/// files it lists, keyed by path below the dataset directory.
pub fn active(out: &Path) -> BTreeMap<String, Vec<u8>> {
    let manifest = manifest(out);
    let mut found = BTreeMap::new();
    found.insert(
        "manifest.json".to_owned(),
        fs::read(out.join("manifest.json")).expect("a manifest"),
    );
    for listing in manifest.tables.values() {
        for path in &listing.files {
            found.insert(
                path.clone(),
                fs::read(out.join(path)).expect("a listed file"),
            );
        }
    }
    found
}

/// Export with no retention, so the directory holds exactly one export.
pub fn export(inputs: &Path, out: &Path, extra: &[&str]) -> Run {
    let mut arguments = vec!["export", text(inputs), "--out", text(out), "--retain", "0"];
    arguments.extend(extra);
    iati(&arguments)
}

/// Signed amounts of every transaction in the files a manifest lists, added up
/// by type and currency. This is what any engine that follows the manifest sums.
pub fn summed(out: &Path) -> BTreeMap<(String, Option<String>), (u64, i128)> {
    let active = dataset::Active::open(out, None).expect("a dataset");
    let mut totals = BTreeMap::new();
    for path in active.files("transactions").expect("a transactions table") {
        for batch in batches(&path) {
            let (codes, currencies) = (strings(&batch, "type_code"), strings(&batch, "currency"));
            for ((code, currency), amount) in codes
                .into_iter()
                .zip(currencies)
                .zip(amounts(&batch, "amount"))
            {
                let slot: &mut (u64, i128) = totals
                    .entry((code.expect("a type code"), currency))
                    .or_default();
                slot.0 += 1;
                slot.1 += amount;
            }
        }
    }
    totals
}

/// The same totals as the manifest records them.
pub fn recorded(manifest: &Manifest) -> BTreeMap<(String, Option<String>), (u64, i128)> {
    manifest
        .totals
        .iter()
        .map(|t| {
            let amount: iati::Decimal = t.amount.parse().expect("a decimal total");
            let units = (amount * iati::Decimal::from(UNIT as i64)).normalize();
            let units: i128 = units.to_string().parse().expect("whole units");
            (
                (t.type_code.clone(), t.currency.clone()),
                (t.transactions, units),
            )
        })
        .collect()
}

/// Parse CSV as PostgreSQL reads it: an empty field without quotes is an absent
/// value and `""` is an empty text.
pub fn csv(text: &str) -> Vec<Vec<Option<String>>> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let (mut quoted, mut was_quoted) = (false, false);
    let mut characters = text.chars().peekable();
    while let Some(c) = characters.next() {
        match c {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() && !was_quoted => (quoted, was_quoted) = (true, true),
            ',' | '\n' if !quoted => {
                let value = std::mem::take(&mut field);
                row.push((was_quoted || !value.is_empty()).then_some(value));
                was_quoted = false;
                if c == '\n' {
                    rows.push(std::mem::take(&mut row));
                }
            }
            other => field.push(other),
        }
    }
    assert!(
        !quoted && field.is_empty() && row.is_empty(),
        "a whole number of lines"
    );
    rows
}

/// Seconds since 1970-01-01T00:00:00Z.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock after 1970")
        .as_secs()
}

/// The retirement journal of a dataset: each path and the time it was retired.
pub fn journal(out: &Path) -> Option<Vec<(String, u64)>> {
    let bytes = fs::read(out.join(".retired.json")).ok()?;
    let journal: serde_json::Value = serde_json::from_slice(&bytes).expect("a JSON journal");
    assert_eq!(journal["format"], "iati-retired/v1");
    Some(
        journal["files"]
            .as_array()
            .expect("a list of files")
            .iter()
            .map(|file| {
                (
                    file["path"].as_str().expect("a path").to_owned(),
                    file["retired"].as_u64().expect("a time"),
                )
            })
            .collect(),
    )
}

/// Write a retirement journal, as a later run would find it.
pub fn set_journal(out: &Path, files: &[(String, u64)]) {
    let files: Vec<_> = files
        .iter()
        .map(|(path, retired)| serde_json::json!({ "path": path, "retired": retired }))
        .collect();
    let journal = serde_json::json!({ "format": "iati-retired/v1", "files": files });
    fs::write(
        out.join(".retired.json"),
        serde_json::to_vec_pretty(&journal).expect("JSON"),
    )
    .expect("a journal");
}
