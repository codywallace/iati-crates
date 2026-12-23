// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Export publications to a Parquet dataset and keep it consistent across runs.
//!
//! Layout, format `iati-dataset/v2`:
//!
//! ```text
//! manifest.json                              the only pointer to the active files
//! data/<table>/<dataset>.<digest>.parquet    one publication's rows for one table
//! .staging/                                  the unfinished work of a run
//! .retired.json                              files no longer listed, and since when
//! .lock                                      held by the one writer
//! ```
//!
//! A table file is never changed once it is in place. Its name carries the first
//! sixteen hexadecimal digits of the SHA-256 of its content, so new content always
//! arrives under a new name. An export stages its files, moves them into `data`
//! and then replaces the manifest in one step. Until that step every reader sees
//! the previous export, and after it the new one. A reader takes its file list
//! from one reading of the manifest and never from a directory listing.
//!
//! Files that the new manifest no longer lists are not deleted at once: a reader
//! that took its list from the previous manifest may still be opening them. They
//! are recorded in `.retired.json` and removed by the first export that runs
//! after the retention time has passed.
//!
//! A refused publication keeps its last accepted files, is marked stale and makes
//! the manifest incomplete. Rows written under other settings or by another build
//! never stay beside new ones. Such a run reads every publication again, and with
//! them every publication that was refused before.
use crate::{
    BUILD, Error, Result, concise, decimal_text,
    input::{self, Hashing, Input, Opened, Reading},
    manifest::{
        DATA, FILE, FORMAT, Generator, Manifest, PROTOTYPE, Publication, Refused, Settings, Source,
        Status, Stored, Total, Valuation,
    },
};
use iati::{
    CurrencyCode, Decimal,
    arrow::{
        Occurrence,
        arrow_array::{Array, Decimal128Array, RecordBatch, StringArray},
        relational::{self, Tables},
        view::{self, Codes, Table},
    },
    fx::{Policy, Snapshot},
    schema,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const STAGING: &str = ".staging";
const LOCK: &str = ".lock";
const RETIRED: &str = ".retired.json";
const RETIRED_FORMAT: &str = "iati-retired/v1";
const RELATIONAL: [&str; 3] = ["nodes", "fields", "money"];
const CHANGED: &str = "the file changed while it was being read. Run the export again";
/// How long a file stays after an export stops listing it, unless the caller says otherwise.
pub const RETAIN: Duration = Duration::from_secs(3600);
/// How long to keep trying when another program holds a file that must be replaced.
const PATIENCE: Duration = Duration::from_secs(5);

/// The program that writes datasets in this build.
pub fn generator() -> Generator {
    Generator {
        name: "iati".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        build: BUILD.to_owned(),
        crates: iati::versions()
            .into_iter()
            .map(|(name, version)| (name.to_owned(), version.to_owned()))
            .collect(),
    }
}

/// Every table a dataset can hold, whatever its settings.
fn table_names() -> impl Iterator<Item = &'static str> {
    Table::ALL.into_iter().map(Table::name).chain(RELATIONAL)
}
/// Where the rows of one publication for one table are stored. The name carries
/// the start of the checksum of the content, so one path never names two files.
fn stored_path(table: &str, dataset: &str, sha256: &str) -> String {
    format!("{DATA}/{table}/{dataset}.{}.parquet", &sha256[..16])
}
/// A path from the manifest, below the dataset directory.
fn below(out: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(out.to_path_buf(), |at, part| at.join(part))
}
fn staged_path(out: &Path, table: &str, dataset: &str) -> PathBuf {
    out.join(STAGING)
        .join(table)
        .join(format!("{dataset}.parquet"))
}
/// Rows buffered before a batch is handed to the Parquet writers.
const BATCH: usize = 16_384;

/// What to export and where.
#[derive(Clone, Debug)]
pub struct Export {
    /// Files, or directories searched for `.xml` files.
    pub inputs: Vec<PathBuf>,
    pub out: PathBuf,
    /// Name for a single input. The default is the file name without its extension.
    pub dataset: Option<String>,
    /// Label stored on every row. The default is the SHA-256 of each publication.
    pub snapshot: Option<String>,
    /// Also write the full-model nodes, fields and money tables.
    pub relational: bool,
    /// Target currency and rate snapshot file for value-date conversion.
    pub pricing: Option<(CurrencyCode, PathBuf)>,
    /// Largest accepted distance of a percentage total from 100.
    pub tolerance: Decimal,
    /// Refuse publications with unknown transaction types or unresolved currencies.
    pub strict: bool,
    /// How a code published with white space around it is read.
    pub codes: Codes,
    /// Leave out a record that cannot be accepted, count it and mark the dataset
    /// incomplete. By default such a record refuses its whole publication.
    pub skip_invalid_records: bool,
    pub jobs: usize,
    /// Remove publications that are in the dataset and absent from the inputs.
    pub prune: bool,
    /// Read every named publication again and store its rows afresh, whatever
    /// the manifest says about it. A stored file that is damaged is replaced.
    pub rebuild: bool,
    /// Publish the accepted publications when others are refused. By default a
    /// refused input fails the run and the destination is left untouched.
    pub skip_refused: bool,
    /// Flush every file to stable storage before it is renamed into place.
    pub sync: bool,
    /// How long a file stays after an export stops listing it. A reader that took
    /// its file list from an earlier manifest has this long to finish.
    pub retain: Duration,
}
impl Export {
    pub fn new(inputs: Vec<PathBuf>, out: impl Into<PathBuf>) -> Self {
        Self {
            inputs,
            out: out.into(),
            dataset: None,
            snapshot: None,
            relational: false,
            pricing: None,
            tolerance: Decimal::ZERO,
            strict: false,
            codes: Codes::default(),
            skip_invalid_records: false,
            jobs: input::default_jobs(),
            prune: false,
            rebuild: false,
            skip_refused: false,
            sync: false,
            retain: RETAIN,
        }
    }
}

/// What one run did.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub manifest: Manifest,
    /// Publications whose files were written or replaced.
    pub written: Vec<String>,
    /// Publications whose input and settings were unchanged.
    pub unchanged: Vec<String>,
    /// Refused inputs with the reason.
    pub refused: Vec<(String, String)>,
    /// Publications removed by pruning.
    pub removed: Vec<String>,
    /// Files no longer listed that stay for readers of an earlier manifest.
    pub retained: u64,
    /// Files no longer listed that this run deleted.
    pub deleted: u64,
    /// What the run could not tidy. The dataset itself is complete and consistent.
    pub notes: Vec<String>,
}

fn table_ids(relational: bool, priced: bool) -> BTreeMap<String, String> {
    let mut tables: BTreeMap<_, _> = Table::ALL
        .into_iter()
        .filter(|t| priced || *t != Table::Valuations)
        .map(|t| (t.name().to_owned(), t.id().to_owned()))
        .collect();
    if relational {
        for name in RELATIONAL {
            tables.insert(name.to_owned(), format!("v3/{name}"));
        }
    }
    tables
}

fn destination(out: &Path) -> Result<(Option<Manifest>, bool)> {
    match fs::metadata(out) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(out).map_err(Error::io(out.display()))?;
            return Ok((None, true));
        }
        Err(e) => return Err(Error::io(out.display())(e)),
        Ok(meta) if !meta.is_dir() => {
            return Err(Error::Destination(format!(
                "{} is a file. Choose a directory for the dataset",
                out.display()
            )));
        }
        Ok(_) => {}
    }
    if let Some(manifest) = read_manifest(out)? {
        return Ok((Some(manifest), false));
    }
    let entries: Vec<_> = fs::read_dir(out)
        .map_err(Error::io(out.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .filter(|name| name != LOCK)
        .collect();
    // A first export that was interrupted leaves its staging directory, perhaps
    // some stored files, and no manifest. The next run starts again there.
    let unfinished = entries.iter().any(|name| name == STAGING)
        && entries
            .iter()
            .all(|name| name == STAGING || name == DATA || name == RETIRED);
    if !entries.is_empty() && !unfinished {
        return Err(Error::Destination(format!(
            "{} is not empty and holds no {FILE}. Choose an empty or new directory",
            out.display()
        )));
    }
    Ok((None, false))
}

/// Read the manifest of a dataset directory, if it has one.
pub fn read_manifest(out: &Path) -> Result<Option<Manifest>> {
    Ok(read_pinned(out)?.map(|(manifest, _)| manifest))
}

/// The manifest and the SHA-256 of the bytes it was read from.
fn read_pinned(out: &Path) -> Result<Option<(Manifest, String)>> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
    }
    let path = out.join(FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(path.display())(e)),
    };
    let unreadable = |e: serde_json::Error| {
        Error::Destination(format!(
            "{} is not a manifest this version can read: {e}",
            path.display()
        ))
    };
    // The format decides how the rest is read, so it is asked for first.
    let head: Head = serde_json::from_slice(&bytes).map_err(unreadable)?;
    if head.format == PROTOTYPE {
        return Err(Error::Destination(format!(
            "{} is a prototype dataset in {PROTOTYPE}, the layout of development builds. This \
             version reads and writes {FORMAT}. Export into a new directory, then remove the \
             old one",
            out.display()
        )));
    }
    if head.format != FORMAT {
        return Err(Error::Destination(format!(
            "{} has format {:?}. This version reads {FORMAT:?}",
            path.display(),
            head.format
        )));
    }
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(unreadable)?;
    well_formed(&manifest).map_err(|fault| {
        Error::Destination(format!(
            "{} is not a manifest this version wrote: {fault}",
            path.display()
        ))
    })?;
    use sha2::Digest;
    let sha256 = format!("{:x}", sha2::Sha256::digest(&bytes));
    Ok(Some((manifest, sha256)))
}

/// A dataset can arrive from another machine. The paths in its manifest are read
/// and deleted, so each must be exactly the file this version writes for that
/// table, publication and content. Anything else could point outside the dataset.
fn well_formed(manifest: &Manifest) -> std::result::Result<(), String> {
    let mut seen = BTreeSet::new();
    for publication in &manifest.publications {
        let dataset = publication.dataset.as_str();
        if input::dataset_name(dataset).as_deref() != Some(dataset) {
            return Err(format!("{dataset:?} is not a dataset name"));
        }
        // Names become file names, and some file systems ignore letter case.
        if !seen.insert(dataset.to_ascii_lowercase()) {
            return Err(format!("dataset {dataset:?} is listed twice"));
        }
        for (table, stored) in &publication.files {
            let digest = stored.sha256.as_str();
            let named = digest.len() == 64
                && digest
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
            if !named
                || !manifest.settings.tables.contains_key(table)
                || !table_names().any(|name| name == table)
                || stored.path != stored_path(table, dataset, digest)
            {
                return Err(format!(
                    "dataset {dataset:?} lists {:?} as its {table:?} file",
                    stored.path
                ));
            }
        }
    }
    // Everything else in a manifest follows from its publications. A reader takes
    // its file lists from the table listings, so they above all must agree.
    let mut derived = manifest.clone();
    derived.summarise();
    if derived != *manifest {
        return Err("its totals or file lists do not follow from its publications".into());
    }
    Ok(())
}

/// Hold the destination for one writer. The lock is released when the file closes,
/// including when the process is killed.
fn lock(out: &Path) -> Result<File> {
    let path = out.join(LOCK);
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(Error::io(path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(Error::Destination(format!(
            "another export is writing to {}. Wait for it to finish",
            out.display()
        ))),
        Err(fs::TryLockError::Error(e)) => Err(Error::io(path.display())(e)),
    }
}

/// True when every stored file is present with its recorded length. A file is
/// never changed once it is in place, so the length is all there is to ask.
/// `iati verify` reads every checksum.
fn intact(out: &Path, publication: &Publication) -> bool {
    publication.files.values().all(|stored| {
        fs::metadata(below(out, &stored.path)).is_ok_and(|meta| meta.len() == stored.bytes)
    })
}

struct Plan<'a> {
    out: &'a Path,
    settings: &'a Settings,
    relational: bool,
    reading: Reading,
    codes: Codes,
    sync: bool,
    tolerance: Decimal,
    pricing: Option<(&'a CurrencyCode, &'a Snapshot)>,
}

enum Step {
    Unchanged(Box<Publication>),
    Written(Box<Publication>),
    /// The publication itself is not acceptable. The same bytes fail the same way.
    Refused {
        source: Source,
        error: String,
    },
    /// The run could not do its work. Nothing is known about the publication.
    Failed(String),
}

/// Why one publication produced no files.
enum Failure {
    /// The publication cannot be read as the settings require.
    Input(String),
    /// The destination or the file system failed.
    Output(String),
}
impl Failure {
    fn output(context: &str) -> impl Fn(&dyn std::fmt::Display) -> Failure + '_ {
        move |error| Failure::Output(format!("{context}: {error}"))
    }
}

fn staged(
    plan: &Plan<'_>,
    table: &str,
    dataset: &str,
) -> std::io::Result<Hashing<BufWriter<File>>> {
    let path = staged_path(plan.out, table, dataset);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let file = File::create(path)?;
    Ok(Hashing::new(BufWriter::with_capacity(1 << 16, file)))
}

/// Finish one staged file. A table with no rows for this publication is not
/// stored, so an organisation file adds no empty partitions.
fn keep(
    plan: &Plan<'_>,
    files: &mut BTreeMap<String, Stored>,
    table: &str,
    dataset: &str,
    rows: u64,
    output: Hashing<BufWriter<File>>,
) -> std::result::Result<(), Failure> {
    let (writer, sha256, bytes) = output.finish();
    let file = writer
        .into_inner()
        .map_err(|e| Failure::Output(format!("cannot write {table}: {e}")))?;
    if rows == 0 {
        drop(file);
        let _ = fs::remove_file(staged_path(plan.out, table, dataset));
        return Ok(());
    }
    if plan.sync {
        file.sync_all()
            .map_err(|e| Failure::Output(format!("cannot flush {table}: {e}")))?;
    }
    files.insert(
        table.to_owned(),
        Stored {
            path: stored_path(table, dataset, &sha256),
            rows,
            bytes,
            sha256,
        },
    );
    Ok(())
}

fn discard(plan: &Plan<'_>, dataset: &str) {
    for table in plan.settings.tables.keys() {
        let _ = fs::remove_file(staged_path(plan.out, table, dataset));
    }
}

type Totals = BTreeMap<(String, Option<String>), (u64, i128)>;

/// Add the stored amounts of one batch, so the manifest totals are exactly what
/// a `GROUP BY type_code, currency` over the files returns.
fn total(totals: &mut Totals, transactions: &RecordBatch) -> std::result::Result<(), String> {
    let text = |name: &str| -> &StringArray {
        transactions
            .column_by_name(name)
            .and_then(|c| c.as_any().downcast_ref())
            .expect("documented text column")
    };
    let amounts: &Decimal128Array = transactions
        .column_by_name("amount")
        .and_then(|c| c.as_any().downcast_ref())
        .expect("documented amount column");
    let (codes, currencies) = (text("type_code"), text("currency"));
    for row in 0..transactions.num_rows() {
        let currency = currencies
            .is_valid(row)
            .then(|| currencies.value(row).to_owned());
        let slot = totals
            .entry((codes.value(row).to_owned(), currency))
            .or_default();
        slot.0 += 1;
        slot.1 = slot
            .1
            .checked_add(amounts.value(row))
            .ok_or("a total exceeds 38 digits")?;
    }
    Ok(())
}

/// Stage every table of one publication. An error leaves nothing to publish.
fn write(
    plan: &Plan<'_>,
    input: &Input,
    opened: &Opened,
    source: &Source,
    snapshot: &str,
) -> std::result::Result<Publication, Failure> {
    let dataset = input.dataset.as_str();
    let mut builder = view::Builder::new()
        .tolerance(plan.tolerance)
        .codes(plan.codes);
    if let Some(pricing) = plan.pricing {
        builder = builder.pricing(pricing);
    }
    let mut out = view::Writer::new(plan.pricing.is_some(), |table| {
        staged(plan, table.name(), dataset)
    })
    .map_err(|e| Failure::output("cannot stage output")(&e))?;
    let mut totals = Totals::new();
    // The reader stops on any error from the visitor. A failed write is not the
    // publication's fault, so it is kept apart from what the reader reports.
    let mut fault = None;
    let read = input::read(opened, plan.reading, |ordinal, activity| {
        let rejected = |e: &dyn std::fmt::Display| {
            format!("activity {ordinal} ({}): {e}", activity.iati_identifier)
        };
        builder
            .push(Occurrence {
                snapshot,
                dataset,
                activity_ordinal: ordinal,
                activity,
            })
            .map_err(|e| rejected(&e))?;
        if builder.buffered() >= BATCH {
            let batches = builder.finish().map_err(|e| rejected(&e))?;
            total(&mut totals, &batches.transactions)?;
            out.write(&batches).map_err(|e| {
                fault = Some(format!("cannot write: {e}"));
                String::new()
            })?;
        }
        Ok(())
    });
    if let Some(fault) = fault {
        return Err(Failure::Output(fault));
    }
    let document = read.map_err(Failure::Input)?;
    let batches = builder
        .finish()
        .map_err(|e| Failure::Input(e.to_string()))?;
    total(&mut totals, &batches.transactions).map_err(Failure::Input)?;
    out.write(&batches)
        .map_err(|e| Failure::output("cannot write")(&e))?;
    let summary = builder.summary().clone();
    let mut files = BTreeMap::new();
    for (table, output) in out
        .close()
        .map_err(|e| Failure::output("cannot write")(&e))?
    {
        keep(
            plan,
            &mut files,
            table.name(),
            dataset,
            summary.rows(table),
            output,
        )?;
    }
    if plan.relational {
        full_model(plan, input, opened, snapshot, &document, &mut files)?;
    }
    let named =
        |map: &BTreeMap<view::Basis, u64>| map.iter().map(|(k, n)| (k.to_string(), *n)).collect();
    Ok(Publication {
        dataset: dataset.to_owned(),
        status: Status::Current,
        source: source.clone(),
        refused: None,
        snapshot: Some(snapshot.to_owned()),
        version: Some(document.version),
        activities: document.activities,
        organisations: document.organisations,
        transactions: summary.transactions,
        missing_currency: summary.missing_currency,
        rounded_amounts: summary.rounded,
        padded_type_codes: summary.padded_type_codes,
        padded_classifications: summary.padded_classifications,
        omitted_records: document.omitted.len() as u64,
        omitted: document.reasons,
        recipients: named(&summary.recipients),
        sectors: named(&summary.sectors),
        valuations: summary
            .valuations
            .iter()
            .map(|(k, n)| ((*k).to_owned(), *n))
            .collect(),
        totals: totals
            .into_iter()
            .map(|((type_code, currency), (transactions, units))| Total {
                type_code,
                currency,
                transactions,
                amount: decimal_text(units),
            })
            .collect(),
        files,
    })
}

/// Second pass with the full-model reader. It checks every element against the
/// schema, so it can refuse a publication that the financial reader accepts.
fn full_model(
    plan: &Plan<'_>,
    input: &Input,
    opened: &Opened,
    snapshot: &str,
    document: &input::Document,
    files: &mut BTreeMap<String, Stored>,
) -> std::result::Result<(), Failure> {
    let dataset = input.dataset.as_str();
    let open = |table| {
        staged(plan, table, dataset)
            .map_err(|e| Failure::Output(format!("cannot stage {table}: {e}")))
    };
    let mut out = relational::Writer::new([open("nodes")?, open("fields")?, open("money")?])
        .map_err(|e| Failure::output("cannot stage the full model")(&e))?;
    let mut rows = [0u64; 3];
    let mut ordinal = 0;
    let mut fault = None;
    let file = opened
        .rewound()
        .map_err(|e| Failure::output("cannot read")(&e))?;
    let visited = schema::visit(
        BufReader::with_capacity(1 << 18, file),
        Default::default(),
        |_, node| {
            // Elements from other namespaces are delivered too. They are not records.
            if node.rule().is_none() {
                return Ok(());
            }
            ordinal += 1;
            // A record the financial reader left out has no rows in any table.
            if document.omitted.binary_search(&ordinal).is_ok() {
                return Ok(());
            }
            let source = relational::Source {
                snapshot,
                dataset,
                ordinal,
            };
            let tables: Tables = source
                .tables(&node, "en")
                .map_err(|e| schema::Error::new(format!("record {ordinal}: {e}")))?;
            for (n, batch) in rows
                .iter_mut()
                .zip([&tables.nodes, &tables.fields, &tables.money])
            {
                *n += batch.num_rows() as u64;
            }
            out.write(&tables).map_err(|e| {
                // Only a repeated or reordered record is the publication's own doing.
                if !matches!(e, iati::arrow::Error::Key) {
                    fault = Some(format!("cannot write the full model: {e}"));
                }
                schema::Error::new(format!("record {ordinal}: {e}"))
            })
        },
    );
    if let Some(fault) = fault {
        return Err(Failure::Output(fault));
    }
    visited.map_err(|e| Failure::Input(format!("full model: {e}")))?;
    let records = document.activities + document.organisations + document.omitted.len() as u64;
    if ordinal != records {
        return Err(Failure::Input(format!(
            "the two readers disagree: {ordinal} full-model records, {records} financial records"
        )));
    }
    let outputs = out
        .close()
        .map_err(|e| Failure::output("cannot write the full model")(&e))?;
    for ((table, output), n) in RELATIONAL.into_iter().zip(outputs).zip(rows) {
        keep(plan, files, table, dataset, n, output)?;
    }
    Ok(())
}

fn step(plan: &Plan<'_>, input: &Input, previous: Option<&Publication>, reuse: bool) -> Step {
    // A file that cannot be read says nothing about the publication.
    let unread = |e: std::io::Error| Step::Failed(format!("cannot read: {e}"));
    // One handle serves the checksum and every pass, so they describe the same bytes.
    let opened = match Opened::open(&input.path) {
        Ok(opened) => opened,
        Err(e) => return unread(e),
    };
    let (sha256, bytes) = match opened.fingerprint() {
        Ok(found) => found,
        Err(e) => return unread(e),
    };
    let source = Source {
        path: input.label.clone(),
        bytes,
        sha256,
    };
    let snapshot = plan
        .settings
        .snapshot
        .clone()
        .unwrap_or_else(|| source.sha256.clone());
    // What an earlier run concluded holds for the same bytes, the same settings
    // and the same build, and for nothing else.
    if let (Some(p), true) = (previous, reuse) {
        // Ask about a refusal first: files kept from an earlier input do not make
        // these bytes acceptable.
        if let Some(refused) = &p.refused
            && refused.source.sha256 == source.sha256
        {
            return Step::Refused {
                source,
                error: refused.error.clone(),
            };
        }
        // The files already hold exactly these bytes.
        if p.status != Status::Rejected
            && p.source.sha256 == source.sha256
            && p.snapshot.as_deref() == Some(&snapshot)
            && intact(plan.out, p)
        {
            let mut kept = p.clone();
            kept.status = Status::Current;
            kept.refused = None;
            kept.source.path = source.path;
            return Step::Unchanged(Box::new(kept));
        }
    }
    let step = settle(
        write(plan, input, &opened, &source, &snapshot),
        &opened,
        source,
    );
    if !matches!(step, Step::Written(_)) {
        discard(plan, &input.dataset);
    }
    step
}

/// Decide what one attempt means. A verdict is stored against the checksum, so it
/// must be about those bytes: a failed read or a changed file settles nothing.
fn settle(
    written: std::result::Result<Publication, Failure>,
    opened: &Opened,
    source: Source,
) -> Step {
    match written {
        Err(Failure::Output(error)) => Step::Failed(error),
        Err(Failure::Input(error)) if opened.failed() => {
            Step::Failed(format!("cannot read: {error}"))
        }
        Ok(_) if opened.failed() => Step::Failed("cannot read: the file system failed".into()),
        _ if !opened.unchanged() => Step::Failed(CHANGED.into()),
        Ok(publication) => Step::Written(Box::new(publication)),
        Err(Failure::Input(error)) => Step::Refused {
            source,
            error: concise(error),
        },
    }
}

/// A publication whose input was refused and that has no files.
fn rejected(dataset: &str, source: Source, refused: Option<Refused>) -> Publication {
    Publication {
        dataset: dataset.to_owned(),
        status: Status::Rejected,
        source,
        refused,
        snapshot: None,
        version: None,
        activities: 0,
        organisations: 0,
        transactions: 0,
        missing_currency: 0,
        rounded_amounts: 0,
        padded_type_codes: 0,
        padded_classifications: 0,
        omitted_records: 0,
        omitted: vec![],
        recipients: BTreeMap::new(),
        sectors: BTreeMap::new(),
        valuations: BTreeMap::new(),
        totals: vec![],
        files: BTreeMap::new(),
    }
}

/// Remove everything inside a directory and keep the directory.
fn empty(dir: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn sync_dir(path: &Path) {
    // Directory handles cannot be flushed on every platform. Best effort.
    if let Ok(dir) = File::open(path) {
        let _ = dir.sync_all();
    }
}

/// True when another program holds the file open in a way that forbids the
/// operation. Only Windows refuses a rename or a deletion for that reason.
fn held(error: &std::io::Error) -> bool {
    // Access denied, sharing violation and lock violation.
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Rename a finished file over its destination in one step. A reader that has
/// the destination open for a moment can make Windows refuse, so the rename is
/// tried again for a short while. Elsewhere the first attempt is the only one.
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let started = Instant::now();
    let mut wait = Duration::from_millis(10);
    loop {
        match fs::rename(from, to) {
            Err(e) if held(&e) && started.elapsed() < PATIENCE => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_millis(200));
            }
            result => return result,
        }
    }
}

/// Move one staged file to the name its content gives it.
fn promote(out: &Path, table: &str, dataset: &str, stored: &Stored, sync: bool) -> Result<()> {
    let from = staged_path(out, table, dataset);
    let to = below(out, &stored.path);
    let dir = to.parent().unwrap_or(out);
    fs::create_dir_all(dir).map_err(Error::io(dir.display()))?;
    match input::fingerprint(&to) {
        // Exactly these bytes are in place already, perhaps open in a reader.
        // They are what this run would have written, so they stay.
        Ok((held, _)) if held == stored.sha256 => {
            return fs::remove_file(&from).map_err(Error::io(from.display()));
        }
        // The name is true of other content: two files agree in 64 bits of SHA-256.
        Ok((held, _)) if held[..16] == stored.sha256[..16] => {
            return Err(Error::Destination(format!(
                "{} already holds other rows under the name this run needs. Export \
                 {dataset} under another name with --dataset, or choose a new directory",
                to.display()
            )));
        }
        // The content is not what the name says, so the file is damaged. No
        // reader could have used it. The rename below replaces it.
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Error::io(to.display())(e)),
    }
    replace(&from, &to).map_err(Error::io(to.display()))?;
    if sync {
        sync_dir(dir);
    }
    Ok(())
}

/// When each file stopped being listed, by its path below the dataset directory.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    format: String,
    files: Vec<Retired>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Retired {
    path: String,
    /// Seconds since 1970-01-01T00:00:00Z.
    retired: u64,
}

/// The journal of a dataset. One that is missing or unreadable is an empty one:
/// its files are then counted as retired now, which only keeps them longer.
fn journal(out: &Path) -> BTreeMap<String, u64> {
    fs::read(out.join(RETIRED))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Journal>(&bytes).ok())
        .filter(|journal| journal.format == RETIRED_FORMAT)
        .map(|journal| {
            journal
                .files
                .into_iter()
                .map(|file| (file.path, file.retired))
                .collect()
        })
        .unwrap_or_default()
}

/// The table files in a dataset directory that a manifest does not list, as
/// paths below the directory. Only files this command could have written count.
fn unlisted(out: &Path, manifest: &Manifest) -> Vec<String> {
    let listed: BTreeSet<&str> = manifest
        .tables
        .values()
        .flat_map(|listing| listing.files.iter().map(String::as_str))
        .collect();
    let mut found = vec![];
    for table in table_names() {
        let Ok(entries) = fs::read_dir(out.join(DATA).join(table)) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let path = format!("{DATA}/{table}/{name}");
            if name.ends_with(".parquet")
                && !listed.contains(path.as_str())
                && entry.file_type().is_ok_and(|kind| kind.is_file())
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Deal with the files the manifest in place does not list. One that has been
/// unlisted for the retention time is deleted. The others are recorded with the
/// time they were first seen unlisted. Returns how many stay and how many went.
///
/// Nothing here can harm the dataset: the manifest is already in place and lists
/// none of these files. A failure is therefore reported and never fatal.
fn retire(
    out: &Path,
    manifest: &Manifest,
    retain: Duration,
    notes: &mut Vec<String>,
) -> (u64, u64) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let known = journal(out);
    let mut kept = vec![];
    let mut deleted = 0;
    for path in unlisted(out, manifest) {
        // A clock that went backwards must not make a file look old.
        let retired = known.get(&path).copied().unwrap_or(now).min(now);
        if now - retired >= retain.as_secs() {
            match fs::remove_file(below(out, &path)) {
                Ok(()) => {
                    deleted += 1;
                    continue;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                // A reader has it open. The next export tries again.
                Err(e) if held(&e) => {}
                Err(e) => notes.push(format!("cannot remove {path}: {e}")),
            }
        }
        kept.push(Retired { path, retired });
    }
    // A table that lost its last file needs no directory.
    for table in table_names() {
        let _ = fs::remove_dir(out.join(DATA).join(table));
    }
    let target = out.join(RETIRED);
    let written = if kept.is_empty() {
        match fs::remove_file(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        let journal = Journal {
            format: RETIRED_FORMAT.to_owned(),
            files: kept
                .iter()
                .map(|file| Retired {
                    path: file.path.clone(),
                    retired: file.retired,
                })
                .collect(),
        };
        let draft = out.join(STAGING).join(RETIRED);
        serde_json::to_vec_pretty(&journal)
            .map_err(std::io::Error::other)
            .and_then(|mut text| {
                text.push(b'\n');
                fs::write(&draft, text)
            })
            .and_then(|()| replace(&draft, &target))
    };
    if let Err(e) = written {
        notes.push(format!(
            "cannot record the retired files in {RETIRED}: {e}. They stay until an export can"
        ));
    }
    (kept.len() as u64, deleted)
}

/// Leave the destination as a failed run should. With a manifest, or with
/// nothing else in the directory, the staging directory goes. A first export
/// that has already stored files keeps it, emptied: it is the mark that lets the
/// next run continue there.
fn give_up(out: &Path, created: bool) {
    let staging = out.join(STAGING);
    let _ = empty(&staging);
    let others = fs::read_dir(out).map_or(1, |entries| {
        entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name() != STAGING && e.file_name() != LOCK)
            .count()
    });
    if out.join(FILE).is_file() || others == 0 {
        let _ = fs::remove_dir_all(&staging);
    }
    if created && others == 0 {
        let _ = fs::remove_file(out.join(LOCK));
        let _ = fs::remove_dir(out);
    }
}

/// Export the inputs into the destination. See the module documentation for the
/// guarantees. A refused input returns `Err(Error::Rejected)` and changes nothing,
/// unless `skip_refused` is set: then inspect [`Outcome::refused`].
pub fn export(options: &Export) -> Result<Outcome> {
    let inputs = input::resolve(&options.inputs, options.dataset.as_deref())?;
    if options
        .snapshot
        .as_deref()
        .is_some_and(|s| s.trim().is_empty())
    {
        return Err(Error::Usage("--snapshot cannot be empty".into()));
    }
    let rates = match &options.pricing {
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
    let settings = Settings {
        tables: table_ids(options.relational, rates.is_some()),
        tolerance: options.tolerance.abs().normalize().to_string(),
        strict: options.strict,
        codes: options.codes.as_str().to_owned(),
        omit_invalid_records: options.skip_invalid_records,
        snapshot: options.snapshot.clone(),
        valuation: rates.as_ref().map(|(target, rates)| Valuation {
            target: target.to_string(),
            rate_snapshot: rates.digest().to_owned(),
            valuation_id: rates.valuation_id(target, Policy::ValueDate),
        }),
    };
    let out = options.out.as_path();
    let (existing, created) = destination(out)?;
    let _lock = lock(out)?;
    // Another writer may have finished between the first read and the lock.
    let existing = match existing {
        Some(_) => read_manifest(out)?,
        None => None,
    };
    let generator = generator();
    // What an earlier run stored is believed only under the same settings and
    // from the same build. Otherwise every row is written again, and a
    // publication that was refused before is read again too.
    let trusted = existing
        .as_ref()
        .is_some_and(|m| m.settings == settings && m.generator == generator);
    let previous: BTreeMap<String, Publication> = existing
        .map(|m| m.publications)
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.dataset.clone(), p))
        .collect();

    // Two questions are settled before anything is written.
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let some = |names: &[&str]| {
        let shown = names.iter().take(5).copied().collect::<Vec<_>>().join(", ");
        match names.len() {
            0..=5 => shown,
            more => format!("{shown} and {} more", more - 5),
        }
    };
    // Names become file names, and some file systems ignore letter case.
    let folded: BTreeMap<String, &str> = previous
        .keys()
        .map(|name| (name.to_ascii_lowercase(), name.as_str()))
        .collect();
    for input in &inputs {
        if let Some(stored) = folded.get(&input.dataset.to_ascii_lowercase())
            && *stored != input.dataset
        {
            return Err(Error::Destination(format!(
                "{} would be dataset {:?}, and {} already holds {stored:?}. Names that differ \
                 only in letter case would share files. Rename the input, or pass --dataset \
                 {stored} for a single file",
                input.label,
                input.dataset,
                out.display()
            )));
        }
    }
    let named: BTreeSet<&str> = inputs.iter().map(|i| i.dataset.as_str()).collect();
    // Publications of earlier runs that this one does not name. One without files
    // counts too: other settings can give it rows, as the full model does for an
    // organisation file.
    let carried: Vec<&str> = previous
        .keys()
        .map(String::as_str)
        .filter(|name| !named.contains(name))
        .collect();
    if !options.prune && !trusted && !carried.is_empty() {
        // Rows written under other settings or by another build cannot stay beside
        // the new ones, and removing them unasked would lose publications the
        // caller did not name.
        return Err(Error::Destination(format!(
            "{} was written with other settings or by another build of this command, and \
             this run does not name {} of its publication{}: {}. Every row in a dataset \
             follows one setting and one build. Export them all again, pass --prune to \
             remove the ones you leave out, or choose a new directory",
            out.display(),
            carried.len(),
            plural(carried.len()),
            some(&carried)
        )));
    }

    // Whatever an interrupted run left in staging belongs to no manifest.
    let staging = out.join(STAGING);
    if staging.exists() {
        empty(&staging).map_err(Error::io(staging.display()))?;
    } else {
        fs::create_dir_all(&staging).map_err(Error::io(staging.display()))?;
    }
    let plan = Plan {
        out,
        settings: &settings,
        relational: options.relational,
        reading: Reading {
            strict: options.strict,
            recover: options.skip_invalid_records,
        },
        codes: options.codes,
        sync: options.sync,
        tolerance: options.tolerance.abs(),
        pricing: rates.as_ref().map(|(target, rates)| (*target, rates)),
    };
    // A rebuild believes the manifest about nothing it was asked to read.
    let reuse = trusted && !options.rebuild;
    let steps = input::parallel(&inputs, options.jobs, |input| {
        step(&plan, input, previous.get(&input.dataset), reuse)
    });

    let failed: Vec<_> = inputs
        .iter()
        .zip(&steps)
        .filter_map(|(input, step)| match step {
            Step::Failed(error) => Some(format!("{}: {error}", input.label)),
            _ => None,
        })
        .collect();
    if !failed.is_empty() {
        give_up(out, created);
        return Err(Error::Io {
            context: format!(
                "{} of {} publications could not be exported. Nothing was published",
                failed.len(),
                inputs.len()
            ),
            source: std::io::Error::other(failed.join("\n")),
        });
    }
    if !options.skip_refused {
        let refused: Vec<_> = inputs
            .iter()
            .zip(&steps)
            .filter_map(|(input, step)| match step {
                Step::Refused { error, .. } => Some(format!(
                    "{}: {}",
                    crate::printable(&input.label),
                    crate::printable(error)
                )),
                _ => None,
            })
            .collect();
        if !refused.is_empty() {
            give_up(out, created);
            return Err(Error::Rejected(format!(
                "{} of {} inputs refused. Nothing was published. Pass --skip-refused to publish the others\n{}",
                refused.len(),
                inputs.len(),
                refused.join("\n")
            )));
        }
    }

    let mut outcome = Outcome {
        manifest: Manifest {
            format: FORMAT.to_owned(),
            generator,
            complete: true,
            settings: settings.clone(),
            summary: Default::default(),
            totals: vec![],
            tables: BTreeMap::new(),
            publications: vec![],
        },
        written: vec![],
        unchanged: vec![],
        refused: vec![],
        removed: vec![],
        retained: 0,
        deleted: 0,
        notes: vec![],
    };
    // From here the run stores files. Until the manifest is replaced it still
    // lists the previous export, whose files are all untouched, so a failure
    // leaves a consistent dataset behind.
    let published = publish(options, &inputs, steps, previous, trusted, &mut outcome);
    if let Err(error) = published {
        give_up(out, created);
        return Err(error);
    }
    let (retained, deleted) = retire(out, &outcome.manifest, options.retain, &mut outcome.notes);
    (outcome.retained, outcome.deleted) = (retained, deleted);
    if let Err(e) = fs::remove_dir_all(&staging) {
        outcome
            .notes
            .push(format!("cannot remove {}: {e}", staging.display()));
    }
    if options.sync {
        sync_dir(out);
    }
    Ok(outcome)
}

/// Store the files of a run and replace the manifest.
fn publish(
    options: &Export,
    inputs: &[Input],
    steps: Vec<Step>,
    mut previous: BTreeMap<String, Publication>,
    trusted: bool,
    outcome: &mut Outcome,
) -> Result<()> {
    let out = options.out.as_path();
    let mut publications = vec![];
    for (input, step) in inputs.iter().zip(steps) {
        let earlier = previous.remove(&input.dataset);
        match step {
            Step::Unchanged(publication) => {
                outcome.unchanged.push(input.dataset.clone());
                publications.push(*publication);
            }
            Step::Written(publication) => {
                for (table, stored) in &publication.files {
                    promote(out, table, &input.dataset, stored, options.sync)?;
                }
                outcome.written.push(input.dataset.clone());
                publications.push(*publication);
            }
            Step::Refused { source, error } => {
                outcome.refused.push((input.label.clone(), error.clone()));
                let refused = Some(Refused {
                    error,
                    source: source.clone(),
                });
                publications.push(match earlier {
                    // Keep serving the last accepted rows and say so. They stay only
                    // when this build wrote them under these settings.
                    Some(mut kept)
                        if trusted && kept.status != Status::Rejected && intact(out, &kept) =>
                    {
                        kept.status = Status::Stale;
                        kept.refused = refused;
                        kept
                    }
                    _ => rejected(&input.dataset, source, refused),
                });
            }
            // Ruled out by the caller. Stop all the same if one is ever let through.
            Step::Failed(error) => {
                return Err(Error::Io {
                    context: input.label.clone(),
                    source: std::io::Error::other(error),
                });
            }
        }
    }
    // Publications of earlier runs that were not named this time.
    for (dataset, publication) in previous {
        if options.prune {
            outcome.removed.push(dataset);
        } else {
            publications.push(publication);
        }
    }
    publications.sort_by(|a, b| a.dataset.cmp(&b.dataset));
    outcome.manifest.publications = publications;
    outcome.manifest.summarise();

    let mut text = serde_json::to_vec_pretty(&outcome.manifest)
        .map_err(|e| Error::io(FILE)(std::io::Error::other(e)))?;
    text.push(b'\n');
    let target = out.join(FILE);
    // A run that changed nothing leaves the manifest file itself alone.
    if fs::read(&target).is_ok_and(|held| held == text) {
        return Ok(());
    }
    let draft = out.join(STAGING).join(FILE);
    let mut file = File::create(&draft).map_err(Error::io(draft.display()))?;
    file.write_all(&text).map_err(Error::io(draft.display()))?;
    if options.sync {
        file.sync_all().map_err(Error::io(draft.display()))?;
    }
    drop(file);
    replace(&draft, &target).map_err(|e| {
        if held(&e) {
            Error::Destination(format!(
                "cannot replace {}: {e}. Another program may hold it open. The dataset still \
                 holds the previous export, and nothing it lists was changed. Close the \
                 program and run the export again",
                target.display()
            ))
        } else {
            Error::io(target.display())(e)
        }
    })
}

/// The files of a dataset as one reading of its manifest lists them.
#[derive(Clone, Debug)]
pub struct Active {
    /// The dataset directory as an absolute path.
    pub root: PathBuf,
    pub manifest: Manifest,
    /// SHA-256 of the manifest that was read. Give it to a later call as a pin,
    /// and that call reads the same export or fails.
    pub sha256: String,
}
impl Active {
    /// Read the manifest once. With a pin, fail unless it is that manifest.
    pub fn open(dir: &Path, pin: Option<&str>) -> Result<Self> {
        let (manifest, sha256) = read_pinned(dir)?.ok_or_else(|| {
            Error::Destination(format!(
                "{} holds no {FILE}. Give the directory written by iati export",
                dir.display()
            ))
        })?;
        if let Some(pin) = pin
            && !pin.eq_ignore_ascii_case(&sha256)
        {
            return Err(Error::Destination(format!(
                "{} was exported again since its files were listed: its manifest is now \
                 {sha256}, not {pin}. List the files again",
                dir.display()
            )));
        }
        let root = std::path::absolute(dir).map_err(Error::io(dir.display()))?;
        Ok(Self {
            root,
            manifest,
            sha256,
        })
    }
    /// The tables of the dataset, in name order.
    pub fn tables(&self) -> impl Iterator<Item = &str> {
        self.manifest.tables.keys().map(String::as_str)
    }
    /// Absolute paths of the active files of one table, in manifest order.
    pub fn files(&self, table: &str) -> Result<Vec<PathBuf>> {
        let listing = self.manifest.tables.get(table).ok_or_else(|| {
            Error::Usage(format!(
                "{} has no table {table:?}. It holds {}",
                self.root.display(),
                self.tables().collect::<Vec<_>>().join(", ")
            ))
        })?;
        Ok(listing
            .files
            .iter()
            .map(|path| below(&self.root, path))
            .collect())
    }
}

/// The result of checking a dataset against its manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Verification {
    pub files: u64,
    pub bytes: u64,
    pub rows: u64,
    /// Reasons the dataset cannot be trusted. Empty when it verifies.
    pub problems: Vec<String>,
    /// Things worth knowing that leave the dataset sound.
    pub notes: Vec<String>,
}

/// Recompute the checksum of every file the manifest lists. A dataset fails when
/// a listed file is missing or differs. Files the manifest does not list are
/// reported and are no failure: no reader that follows the manifest opens them.
pub fn verify(out: &Path, jobs: usize) -> Result<(Manifest, Verification)> {
    let manifest = read_manifest(out)?
        .ok_or_else(|| Error::Destination(format!("{} holds no {FILE}", out.display())))?;
    let mut report = Verification::default();
    let expected: Vec<&Stored> = manifest
        .publications
        .iter()
        .flat_map(|p| p.files.values())
        .collect();
    let checks = input::parallel(&expected, jobs, |stored| {
        match input::fingerprint(&below(out, &stored.path)) {
            Err(e) => Some(format!("{}: {e}", stored.path)),
            Ok((_, bytes)) if bytes != stored.bytes => Some(format!(
                "{}: {bytes} bytes, manifest records {}",
                stored.path, stored.bytes
            )),
            Ok((hash, _)) if hash != stored.sha256 => Some(format!(
                "{}: checksum differs from the manifest",
                stored.path
            )),
            Ok(_) => None,
        }
    });
    report.problems.extend(checks.into_iter().flatten());
    report.problems.sort();
    for stored in &expected {
        report.files += 1;
        report.bytes += stored.bytes;
        report.rows += stored.rows;
    }
    if out.join(STAGING).exists() {
        report.notes.push(format!(
            "{STAGING} is present: an export is running or was interrupted. The manifest \
             lists the last export that finished"
        ));
    }
    let unlisted = unlisted(out, &manifest);
    if !unlisted.is_empty() {
        let known = journal(out);
        let retired = unlisted
            .iter()
            .filter(|path| known.contains_key(*path))
            .count();
        if retired > 0 {
            report.notes.push(format!(
                "{retired} file{} from earlier exports {} kept for readers that still use an \
                 earlier manifest. A later export removes {}",
                if retired == 1 { "" } else { "s" },
                if retired == 1 { "is" } else { "are" },
                if retired == 1 { "it" } else { "them" },
            ));
        }
        let unknown = unlisted.len() - retired;
        if unknown > 0 {
            report.notes.push(format!(
                "{unknown} file{} under {DATA} {} not listed in the manifest. The next export \
                 retires {}",
                if unknown == 1 { "" } else { "s" },
                if unknown == 1 { "is" } else { "are" },
                if unknown == 1 { "it" } else { "them" },
            ));
        }
    }
    Ok((manifest, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<iati-activities version="2.03"><iati-activity default-currency="USD"><iati-identifier>XM-DEMO-1</iati-identifier><transaction><transaction-type code="3"/><transaction-date iso-date="2020-01-02"/><value value-date="2020-01-02">5</value></transaction></iati-activity></iati-activities>"#;

    fn settings() -> Settings {
        Settings {
            tables: table_ids(false, false),
            tolerance: "0".into(),
            strict: false,
            codes: "as-published".into(),
            omit_invalid_records: false,
            snapshot: None,
            valuation: None,
        }
    }
    fn plan<'a>(out: &'a Path, settings: &'a Settings) -> Plan<'a> {
        Plan {
            out,
            settings,
            relational: false,
            reading: Reading::default(),
            codes: Codes::default(),
            sync: false,
            tolerance: Decimal::ZERO,
            pricing: None,
        }
    }
    fn publication(dir: &Path, text: &str) -> Input {
        let path = dir.join("p.xml");
        fs::write(&path, text).unwrap();
        Input {
            dataset: "p".into(),
            path,
            label: "p.xml".into(),
        }
    }

    #[test]
    fn a_destination_that_cannot_be_written_is_not_the_publications_fault() {
        let tmp = tempfile::tempdir().unwrap();
        let input = publication(tmp.path(), XML);
        let out = tmp.path().join("data");
        fs::create_dir_all(out.join(STAGING)).unwrap();
        let settings = settings();
        let plan = plan(&out, &settings);
        // The destination works: the publication is written.
        let Step::Written(written) = step(&plan, &input, None, false) else {
            panic!("a valid publication was not written");
        };
        assert_eq!(written.transactions, 1);
        // A file where the staging directory belongs: nothing can be staged, and
        // that says nothing about the publication.
        fs::remove_dir_all(out.join(STAGING)).unwrap();
        fs::write(out.join(STAGING), b"in the way").unwrap();
        match step(&plan, &input, None, false) {
            Step::Failed(error) => assert!(error.contains("cannot stage"), "{error}"),
            _ => panic!("a failed write was blamed on the publication"),
        }
    }

    #[test]
    fn a_verdict_is_only_given_about_the_bytes_that_were_hashed() {
        let tmp = tempfile::tempdir().unwrap();
        let input = publication(tmp.path(), XML);
        let source = || Source {
            path: "p.xml".into(),
            bytes: 0,
            sha256: String::new(),
        };
        let refusal = || Err(Failure::Input("activity 1: a date does not exist".into()));

        let opened = Opened::open(&input.path).unwrap();
        // Unchanged bytes: the publication is refused, and that may be remembered.
        assert!(matches!(
            settle(refusal(), &opened, source()),
            Step::Refused { .. }
        ));
        // A failed write is the run's own failure whatever the file did.
        assert!(matches!(
            settle(Err(Failure::Output("disk full".into())), &opened, source()),
            Step::Failed(error) if error == "disk full"
        ));

        // The file grows while it is read. Neither a refusal nor rows can be
        // matched to the checksum, so the run stops and stores nothing.
        let mut file = File::options().append(true).open(&input.path).unwrap();
        file.write_all(b"<!-- more -->").unwrap();
        drop(file);
        assert!(matches!(
            settle(refusal(), &opened, source()),
            Step::Failed(error) if error == CHANGED
        ));
        let out = tmp.path().join("data");
        fs::create_dir_all(out.join(STAGING)).unwrap();
        let settings = settings();
        let reread = Opened::open(&input.path).unwrap();
        let written = write(&plan(&out, &settings), &input, &reread, &source(), "s");
        assert!(written.is_ok());
        assert!(matches!(
            settle(written, &opened, source()),
            Step::Failed(error) if error == CHANGED
        ));
    }

    const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn entry(dataset: &str, table: &str, path: &str, sha256: &str) -> Publication {
        let source = Source {
            path: "p.xml".into(),
            bytes: 0,
            sha256: String::new(),
        };
        Publication {
            status: Status::Current,
            files: BTreeMap::from([(
                table.to_owned(),
                Stored {
                    path: path.into(),
                    rows: 1,
                    bytes: 1,
                    sha256: sha256.into(),
                },
            )]),
            ..rejected(dataset, source, None)
        }
    }
    fn manifest(settings: Settings, publications: Vec<Publication>) -> Manifest {
        let mut manifest = Manifest {
            format: FORMAT.to_owned(),
            generator: generator(),
            complete: true,
            settings,
            summary: Default::default(),
            totals: vec![],
            tables: BTreeMap::new(),
            publications,
        };
        manifest.summarise();
        manifest
    }

    #[test]
    fn a_manifest_is_checked_before_its_paths_are_used() {
        let full = Settings {
            tables: table_ids(true, false),
            ..settings()
        };
        let good = entry(
            "a",
            "transactions",
            "data/transactions/a.0123456789abcdef.parquet",
            DIGEST,
        );
        assert_eq!(
            well_formed(&manifest(settings(), vec![good.clone()])),
            Ok(())
        );
        let nodes = entry(
            "a",
            "nodes",
            "data/nodes/a.0123456789abcdef.parquet",
            DIGEST,
        );
        assert_eq!(well_formed(&manifest(full, vec![nodes.clone()])), Ok(()));
        // The same file is refused under settings that do not write its table.
        assert!(well_formed(&manifest(settings(), vec![nodes])).is_err());
        let upper = DIGEST.to_uppercase();
        for bad in [
            entry("a", "transactions", "../a.0123456789abcdef.parquet", DIGEST),
            entry(
                "a",
                "transactions",
                "/tmp/a.0123456789abcdef.parquet",
                DIGEST,
            ),
            // The layout of the prototype, and a path outside the data directory.
            entry("a", "transactions", "transactions/a.parquet", DIGEST),
            entry(
                "a",
                "transactions",
                "transactions/a.0123456789abcdef.parquet",
                DIGEST,
            ),
            // Another publication's file, another table's file and an unknown table.
            entry(
                "a",
                "transactions",
                "data/transactions/b.0123456789abcdef.parquet",
                DIGEST,
            ),
            entry(
                "a",
                "transactions",
                "data/sectors/a.0123456789abcdef.parquet",
                DIGEST,
            ),
            entry(
                "a",
                "elsewhere",
                "data/elsewhere/a.0123456789abcdef.parquet",
                DIGEST,
            ),
            // A name that does not carry the start of the recorded checksum.
            entry(
                "a",
                "transactions",
                "data/transactions/a.fedcba9876543210.parquet",
                DIGEST,
            ),
            entry("a", "transactions", "data/transactions/a.parquet", DIGEST),
            // A checksum that is not one.
            entry(
                "a",
                "transactions",
                "data/transactions/a.0123456789abcdef.parquet",
                "0123456789abcdef",
            ),
            entry(
                "a",
                "transactions",
                "data/transactions/a.0123456789ABCDEF.parquet",
                &upper,
            ),
            entry(
                "a",
                "transactions",
                "data/transactions/a.../../../x.parquet",
                "../../../x",
            ),
            entry(
                "../a",
                "transactions",
                "data/transactions/../a.0123456789abcdef.parquet",
                DIGEST,
            ),
            entry(
                "a/b",
                "transactions",
                "data/transactions/a/b.0123456789abcdef.parquet",
                DIGEST,
            ),
            entry(
                "",
                "transactions",
                "data/transactions/.0123456789abcdef.parquet",
                DIGEST,
            ),
        ] {
            let listed = bad.files.values().next().unwrap().path.clone();
            assert!(
                well_formed(&manifest(settings(), vec![bad])).is_err(),
                "{listed} was accepted"
            );
        }
        // Names that differ only in letter case would share files on some volumes.
        let twice = manifest(
            settings(),
            vec![
                good.clone(),
                entry(
                    "A",
                    "transactions",
                    "data/transactions/A.0123456789abcdef.parquet",
                    DIGEST,
                ),
            ],
        );
        assert!(well_formed(&twice).is_err());
        // The file lists are what a reader follows. One that lists a file no
        // publication accounts for, or leaves one out, is refused.
        let mut extra = manifest(settings(), vec![good.clone()]);
        extra
            .tables
            .get_mut("transactions")
            .unwrap()
            .files
            .push("data/transactions/b.0123456789abcdef.parquet".into());
        assert!(well_formed(&extra).is_err());
        let mut missing = manifest(settings(), vec![good.clone()]);
        missing
            .tables
            .get_mut("transactions")
            .unwrap()
            .files
            .clear();
        assert!(well_formed(&missing).is_err());
        let mut claimed = manifest(settings(), vec![good]);
        claimed.summary.transactions = 7;
        assert!(well_formed(&claimed).is_err());
    }

    #[test]
    fn a_file_is_stored_under_the_name_its_content_gives_it() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path();
        let stage = |content: &[u8]| {
            let from = staged_path(out, "transactions", "p");
            fs::create_dir_all(from.parent().unwrap()).unwrap();
            fs::write(&from, content).unwrap();
            let (sha256, bytes) = input::fingerprint(&from).unwrap();
            Stored {
                path: stored_path("transactions", "p", &sha256),
                rows: 1,
                bytes,
                sha256,
            }
        };
        let first = stage(b"first rows");
        promote(out, "transactions", "p", &first, false).unwrap();
        let place = below(out, &first.path);
        assert_eq!(fs::read(&place).unwrap(), b"first rows");

        // The same content again: the file in place stays and the staged copy goes.
        let again = stage(b"first rows");
        assert_eq!(again, first);
        promote(out, "transactions", "p", &again, false).unwrap();
        assert!(!staged_path(out, "transactions", "p").exists());
        assert_eq!(fs::read(&place).unwrap(), b"first rows");

        // Other content has another name, and the first file is untouched.
        let second = stage(b"second rows");
        assert_ne!(second.path, first.path);
        promote(out, "transactions", "p", &second, false).unwrap();
        assert_eq!(fs::read(&place).unwrap(), b"first rows");
        assert_eq!(fs::read(below(out, &second.path)).unwrap(), b"second rows");

        // A damaged file does not hold what its name says. It is replaced.
        fs::write(&place, b"cut sho").unwrap();
        promote(out, "transactions", "p", &stage(b"first rows"), false).unwrap();
        assert_eq!(fs::read(&place).unwrap(), b"first rows");

        // Two different files under one name cannot both be stored. The file in
        // place wins and the run is refused.
        let mut clash = stage(b"third rows");
        let original = clash.clone();
        clash.path = first.path.clone();
        clash.sha256 = format!("{}{}", &first.sha256[..16], &original.sha256[16..]);
        let error = promote(out, "transactions", "p", &clash, false).unwrap_err();
        assert_eq!(error.exit_code(), 4, "{error}");
        assert_eq!(fs::read(&place).unwrap(), b"first rows");
    }
}
