// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! The `iati` command. Exit codes: 0 success, 1 I/O failure, 2 usage,
//! 3 an input was refused or records were left out, 4 the destination was
//! refused or failed verification, 5 totals are incomplete and
//! `--require-complete` was given.
use clap::{Args, Parser, Subcommand, ValueEnum};
use iati::{CurrencyCode, Decimal, arrow::view::Table, transform::Codes};
use iati_cli::{
    Error, Result,
    dataset::{self, Active, Export},
    input, printable, rows, sample,
    sql::{self, Dialect, Script},
    totals::{self, Answer, By, Period, Query},
};
use std::{io::Write, path::PathBuf, process::ExitCode, time::Duration};

#[derive(Parser)]
#[command(
    name = "iati",
    version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("IATI_BUILD"), ")"),
    about = "Query IATI publications and export them to Parquet. No Rust or database required.",
    after_help = "Try it offline:\n  iati sample iati-sample\n  iati totals iati-sample --type 3 --by recipient\n  iati export iati-sample --out iati-data\n  iati sql iati-data --totals --type 3\n\nExit codes: 0 success, 1 I/O failure, 2 usage,\n3 an input was refused or records were left out,\n4 the destination was refused or failed verification,\n5 totals are incomplete and --require-complete was given."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Total transactions by type, period and currency, straight from XML.
    Totals(TotalsArgs),
    /// Export publications to a Parquet dataset for SQL engines and dataframes.
    Export(ExportArgs),
    /// Check an exported dataset against its manifest.
    Verify {
        /// Dataset directory written by `iati export`.
        dir: PathBuf,
        #[arg(long, default_value_t = input::default_jobs())]
        jobs: usize,
    },
    /// List the Parquet files of an exported dataset, exactly as its manifest names them.
    Files {
        /// Dataset directory written by `iati export`.
        dir: PathBuf,
        /// One table. Without it every table is listed, each line starting with its name.
        table: Option<String>,
        #[arg(long, value_enum, default_value = "lines")]
        format: Listing,
        /// Fail unless the manifest has this SHA-256, as an earlier listing reported it.
        #[arg(long, value_name = "SHA256")]
        pin: Option<String>,
    },
    /// Write the statements that put an exported dataset in front of DuckDB or PostgreSQL.
    Sql(SqlArgs),
    /// Write one table of an exported dataset as CSV, for engines that load text.
    Rows {
        /// Dataset directory written by `iati export`.
        dir: PathBuf,
        table: String,
        /// Fail unless the manifest has this SHA-256, as an earlier listing reported it.
        #[arg(long, value_name = "SHA256")]
        pin: Option<String>,
    },
    /// Print the documented tables and columns of an exported dataset.
    Schema {
        /// Print Markdown tables.
        #[arg(long)]
        markdown: bool,
    },
    /// Write small synthetic publications for trying the commands offline.
    Sample {
        /// Directory to create or fill.
        #[arg(default_value = "iati-sample")]
        dir: PathBuf,
        /// Overwrite sample files that already exist.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Args)]
struct Reading {
    /// Convert to this currency at each transaction's value date. Needs --rates.
    #[arg(long, value_name = "CURRENCY", requires = "rates")]
    to: Option<String>,
    /// Monthly rate snapshot in the iati-fx JSON format. Needs --to.
    #[arg(long, value_name = "FILE", requires = "to")]
    rates: Option<PathBuf>,
    /// Accept sector or recipient percentages within this distance of 100 and rescale them.
    #[arg(long, value_name = "POINTS", default_value = "0")]
    tolerance: String,
    /// Refuse publications with unknown transaction types or unresolved currencies.
    #[arg(long)]
    strict: bool,
    /// How to read a code published with white space around it. `as-published`
    /// keeps "3 " apart from "3". `trimmed` reads both as "3" and keeps the count.
    #[arg(long, value_enum, default_value = "as-published")]
    codes: CodesArg,
    /// Leave out a record that cannot be accepted and count it, where the default
    /// refuses its whole publication. The exit code is then 3.
    #[arg(long)]
    skip_invalid_records: bool,
    /// Continue with the accepted publications when others are refused. The exit code is still 3.
    #[arg(long)]
    skip_refused: bool,
    /// Worker threads.
    #[arg(long, default_value_t = input::default_jobs())]
    jobs: usize,
}
impl Reading {
    fn codes(&self) -> Codes {
        match self.codes {
            CodesArg::AsPublished => Codes::AsPublished,
            CodesArg::Trimmed => Codes::Trimmed,
        }
    }
    fn pricing(&self) -> Result<Option<(CurrencyCode, PathBuf)>> {
        match (&self.to, &self.rates) {
            (Some(to), Some(rates)) => {
                let target = to
                    .parse()
                    .map_err(|e| Error::Usage(format!("--to {to}: {e}")))?;
                Ok(Some((target, rates.clone())))
            }
            _ => Ok(None),
        }
    }
    fn tolerance(&self) -> Result<Decimal> {
        let value: Decimal = self.tolerance.parse().map_err(|_| {
            Error::Usage(format!(
                "--tolerance {:?} is not a decimal number of percentage points",
                self.tolerance
            ))
        })?;
        if value < Decimal::ZERO || value > Decimal::ONE_HUNDRED {
            return Err(Error::Usage(
                "--tolerance must lie between 0 and 100".into(),
            ));
        }
        Ok(value)
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CodesArg {
    AsPublished,
    Trimmed,
}
#[derive(Clone, Copy, ValueEnum)]
enum PeriodArg {
    Year,
    Quarter,
    Month,
    All,
}
impl From<PeriodArg> for Period {
    fn from(period: PeriodArg) -> Self {
        match period {
            PeriodArg::Year => Period::Year,
            PeriodArg::Quarter => Period::Quarter,
            PeriodArg::Month => Period::Month,
            PeriodArg::All => Period::All,
        }
    }
}
#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Listing {
    /// One path on each line.
    Lines,
    /// One object with the manifest checksum and the files of each table.
    Json,
}
#[derive(Clone, Copy, ValueEnum)]
enum DialectArg {
    Duckdb,
    Postgres,
}
#[derive(Clone, Copy, ValueEnum)]
enum ByArg {
    /// Recipient country or region.
    Recipient,
    Sector,
}
/// The classification a question divides by.
fn by(by: Option<ByArg>) -> By {
    match by {
        Some(ByArg::Recipient) => By::Recipient,
        Some(ByArg::Sector) => By::Sector,
        None => By::Nothing,
    }
}
#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Format {
    Table,
    Csv,
    Json,
}

/// A length of time: seconds, or a number followed by s, m, h or d.
fn duration(text: &str) -> std::result::Result<Duration, String> {
    let (digits, unit) = match text.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        Some((at, _)) => text.split_at(at),
        None => (text, "s"),
    };
    let seconds = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return Err("give seconds, or a number followed by s, m, h or d".into()),
    };
    digits
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(seconds))
        .map(Duration::from_secs)
        .ok_or_else(|| "give seconds, or a number followed by s, m, h or d".into())
}

#[derive(Args)]
struct TotalsArgs {
    /// XML files, or directories searched for .xml files.
    #[arg(required = true, value_name = "INPUT")]
    inputs: Vec<PathBuf>,
    /// Keep one transaction type code: 2 commitments, 3 disbursements, 4 expenditure.
    #[arg(long = "type", value_name = "CODE")]
    only: Option<String>,
    /// Reporting period, taken from the transaction date.
    #[arg(long, value_enum, default_value = "year")]
    period: PeriodArg,
    /// Also divide each transaction among its recipients or sectors.
    #[arg(long, value_enum)]
    by: Option<ByArg>,
    #[arg(long, value_enum, default_value = "table")]
    format: Format,
    /// Exit with 5 when a selected transaction has no currency or cannot be converted.
    #[arg(long)]
    require_complete: bool,
    #[command(flatten)]
    reading: Reading,
}

#[derive(Args)]
struct ExportArgs {
    /// XML files, or directories searched for .xml files.
    #[arg(required = true, value_name = "INPUT")]
    inputs: Vec<PathBuf>,
    /// Dataset directory. Created when missing. Updated in place when it holds a manifest.
    #[arg(long, short, value_name = "DIR")]
    out: PathBuf,
    /// Name for a single input. The default is the file name without its extension.
    #[arg(long, value_name = "NAME")]
    dataset: Option<String>,
    /// Label stored on every row. The default is the SHA-256 of each publication.
    #[arg(long, value_name = "LABEL")]
    snapshot: Option<String>,
    /// Also write the full-model nodes, fields and money tables.
    #[arg(long)]
    full: bool,
    /// Remove publications that are in the dataset and absent from the inputs.
    #[arg(long)]
    prune: bool,
    /// Read every named publication again and store its rows afresh, whatever the
    /// manifest says. Use it after `iati verify` reports a damaged file.
    #[arg(long)]
    rebuild: bool,
    /// Flush every file to stable storage before it is renamed into place.
    #[arg(long)]
    sync: bool,
    /// Keep a file this long after an export stops listing it, so a reader that
    /// took its file list from the previous manifest can finish. Seconds, or a
    /// number followed by s, m, h or d. 0 removes such files at once.
    #[arg(long, value_name = "TIME", default_value = "1h", value_parser = duration)]
    retain: Duration,
    /// Print nothing on success.
    #[arg(long, short)]
    quiet: bool,
    #[command(flatten)]
    reading: Reading,
}

#[derive(Args)]
struct SqlArgs {
    /// Dataset directory written by `iati export`.
    dir: PathBuf,
    #[arg(long, value_enum, default_value = "duckdb")]
    dialect: DialectArg,
    /// Schema for the views or tables. DuckDB defaults to its current schema, PostgreSQL to iati.
    #[arg(long, value_name = "NAME")]
    schema: Option<String>,
    /// PostgreSQL: add the primary key of each table after loading it.
    #[arg(long)]
    keys: bool,
    /// PostgreSQL: the command that reads the rows. The default is this executable.
    #[arg(long, value_name = "COMMAND")]
    program: Option<String>,
    /// Also ask for totals, grouped exactly as `iati totals` groups them.
    #[arg(long)]
    totals: bool,
    /// With --totals: keep one transaction type code.
    #[arg(long = "type", value_name = "CODE", requires = "totals")]
    only: Option<String>,
    /// With --totals: reporting period, taken from the transaction date.
    #[arg(long, value_enum, default_value = "year")]
    period: PeriodArg,
    /// With --totals: divide each transaction among its recipients or sectors.
    #[arg(long, value_enum, requires = "totals")]
    by: Option<ByArg>,
    /// With --totals: add up the amounts the export converted to this currency.
    #[arg(long, value_name = "CURRENCY", requires = "totals")]
    to: Option<String>,
}

fn cell(value: &Option<String>, empty: &str) -> String {
    value.clone().unwrap_or_else(|| empty.to_owned())
}

/// One CSV field. Publishers put commas, quotes, line breaks and stray spaces in
/// codes. A field holding one is quoted, so the spaces can be seen and survive.
fn field(value: &str) -> String {
    let mut text = vec![];
    rows::field(value, &mut text);
    String::from_utf8(text).expect("quoting keeps text valid")
}

/// A published value as a table shows it. One with white space at either end, or
/// with nothing in it, is put in quotes: "3 " is then plainly not 3.
fn visible(value: &str) -> String {
    if value.is_empty() || value.trim() != value {
        format!("\"{value}\"")
    } else {
        value.to_owned()
    }
}

fn print_totals(args: &TotalsArgs, answer: &Answer) -> Result<()> {
    let out = std::io::stdout();
    let mut out = out.lock();
    let io = Error::io("standard output");
    if args.format == Format::Json {
        serde_json::to_writer_pretty(&mut out, answer)
            .map_err(std::io::Error::other)
            .and_then(|()| writeln!(out))
            .map_err(io)?;
        return Ok(());
    }
    let by = match args.by {
        Some(ByArg::Recipient) => Some("recipient"),
        Some(ByArg::Sector) => Some("sector"),
        None => None,
    };
    let periods = !matches!(args.period, PeriodArg::All);
    let mut header = vec!["type"];
    if periods {
        header.push("period");
    }
    let csv = args.format == Format::Csv;
    header.extend(by);
    if by.is_some() {
        // The code list a sector or region code belongs to.
        header.push("vocabulary");
    }
    if by.is_some() && csv {
        // Why an amount has no code: undeclared or unresolved. The table shows it in brackets.
        header.push("basis");
    }
    header.extend(["currency", "transactions", "amount"]);
    let mut lines = vec![header.iter().map(|h| (*h).to_owned()).collect::<Vec<_>>()];
    // CSV keeps an absent value apart from an empty one: the first is an empty
    // field and the second is "". A table shows what was published and marks
    // anything that would be invisible.
    let published = |value: &Option<String>, absent: &str| match value {
        Some(value) if csv => field(value),
        Some(value) => visible(value),
        None => absent.to_owned(),
    };
    for row in &answer.rows {
        let mut line = vec![published(&Some(row.type_code.clone()), "")];
        if periods {
            line.push(cell(&row.period, ""));
        }
        if by.is_some() {
            // An unattributed amount stays visible under the reason it has no code.
            let unattributed = format!("({})", cell(&row.basis, "none"));
            line.push(published(&row.code, if csv { "" } else { &unattributed }));
            line.push(published(&row.vocabulary, ""));
            if csv {
                line.push(cell(&row.basis, ""));
            }
        }
        line.push(published(&row.currency, if csv { "" } else { "(none)" }));
        line.push(row.transactions.to_string());
        line.push(row.amount.clone());
        lines.push(line);
    }
    let mut text = String::new();
    if csv {
        for line in &lines {
            text.push_str(&line.join(","));
            text.push('\n');
        }
    } else {
        // A table is read on a terminal, so publication text is made printable first.
        for value in lines.iter_mut().flatten() {
            if let std::borrow::Cow::Owned(shown) = printable(value) {
                *value = shown;
            }
        }
        let widths: Vec<usize> = (0..header.len())
            .map(|i| {
                lines
                    .iter()
                    .map(|l| l[i].chars().count())
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        for line in &lines {
            let last = line.len() - 1;
            for (i, value) in line.iter().enumerate() {
                // Right-align the two numeric columns.
                if i + 2 > last {
                    text.push_str(&format!("{value:>width$}", width = widths[i]));
                } else {
                    text.push_str(&format!("{value:<width$}", width = widths[i]));
                }
                text.push_str(if i == last { "\n" } else { "  " });
            }
        }
    }
    out.write_all(text.as_bytes()).map_err(io)
}

fn run_totals(args: TotalsArgs) -> Result<ExitCode> {
    let query = Query {
        inputs: args.inputs.clone(),
        only: args.only.clone(),
        period: args.period.into(),
        by: by(args.by),
        pricing: args.reading.pricing()?,
        tolerance: args.reading.tolerance()?,
        strict: args.reading.strict,
        codes: args.reading.codes(),
        skip_invalid_records: args.reading.skip_invalid_records,
        skip_refused: args.reading.skip_refused,
        jobs: args.reading.jobs,
    };
    let answer = totals::totals(&query)?;
    print_totals(&args, &answer)?;
    let excluded: u64 = answer.excluded.values().sum();
    eprintln!(
        "{} of {} transactions selected from {} activities in {} publications",
        answer.selected, answer.transactions, answer.activities, answer.publications
    );
    if let Some(target) = &answer.converted_to {
        eprintln!(
            "{} converted to {target} at value-date monthly rates, {excluded} excluded",
            answer.selected - excluded
        );
        for (reason, n) in &answer.excluded {
            eprintln!("  excluded {n}: {reason}");
        }
    } else if answer.missing_currency > 0 {
        eprintln!(
            "{} selected transactions declare no currency and are totalled apart",
            answer.missing_currency
        );
    }
    if answer.rounded_amounts > 0 {
        eprintln!(
            "{} amounts were published with more than twelve decimal places and are rounded half to even",
            answer.rounded_amounts
        );
    }
    padded(
        query.codes,
        answer.padded_type_codes,
        answer.padded_classifications,
    );
    for (label, error) in &answer.refused {
        eprintln!("refused {}: {}", printable(label), printable(error));
    }
    let omitted: Vec<_> = answer
        .omitted
        .iter()
        .map(|o| (o.publication.as_str(), o.ordinal, &o.identifier, &o.error))
        .collect();
    left_out(answer.omitted_records, &omitted, "the totals");
    // A converted answer leaves out what it could not price. A native answer keeps
    // amounts without a currency apart, where no reader can add them to a total.
    let outside = if answer.converted_to.is_some() {
        excluded
    } else {
        answer.missing_currency
    };
    Ok(
        if !answer.refused.is_empty() || answer.omitted_records > 0 {
            ExitCode::from(3)
        } else if args.require_complete && outside > 0 {
            eprintln!("incomplete: {outside} selected transactions are outside the totals");
            ExitCode::from(5)
        } else {
            ExitCode::SUCCESS
        },
    )
}

/// Say how codes published with white space around them were read.
fn padded(codes: Codes, type_codes: u64, classifications: u64) {
    let reading = |example: &str| match codes {
        Codes::AsPublished => format!(
            "and are read as published, so {example}. Pass --codes trimmed to read them without it"
        ),
        Codes::Trimmed => "and were read without it (--codes trimmed)".to_owned(),
    };
    if type_codes > 0 {
        eprintln!(
            "{type_codes} transaction type codes are published with white space around them {}",
            reading("\"3 \" is not \"3\"")
        );
    }
    if classifications > 0 {
        eprintln!(
            "{classifications} sector or recipient codes or vocabularies are published with white space around them {}",
            reading("\"11110 \" is not \"11110\"")
        );
    }
}

/// Most records to name on the terminal. The count is always complete.
const SHOWN: usize = 20;

/// Name the records that were left out, and say that the result lacks them.
fn left_out(count: u64, omitted: &[(&str, u64, &Option<String>, &String)], result: &str) {
    for (publication, ordinal, identifier, error) in omitted.iter().take(SHOWN) {
        let identifier = identifier
            .as_deref()
            .map(|id| format!(" ({})", printable(id)))
            .unwrap_or_default();
        eprintln!(
            "omitted {} record {ordinal}{identifier}: {}",
            printable(publication),
            printable(error)
        );
    }
    if count > 0 {
        let more = count - omitted.len().min(SHOWN) as u64;
        if more > 0 {
            eprintln!("omitted {more} more records");
        }
        eprintln!("incomplete: {count} records could not be accepted and are left out of {result}");
    }
}

fn run_export(args: ExportArgs) -> Result<ExitCode> {
    let options = Export {
        inputs: args.inputs,
        out: args.out,
        dataset: args.dataset,
        snapshot: args.snapshot,
        relational: args.full,
        pricing: args.reading.pricing()?,
        tolerance: args.reading.tolerance()?,
        strict: args.reading.strict,
        codes: args.reading.codes(),
        skip_invalid_records: args.reading.skip_invalid_records,
        jobs: args.reading.jobs,
        prune: args.prune,
        rebuild: args.rebuild,
        skip_refused: args.reading.skip_refused,
        sync: args.sync,
        retain: args.retain,
    };
    let outcome = dataset::export(&options)?;
    for (label, error) in &outcome.refused {
        eprintln!("refused {}: {}", printable(label), printable(error));
    }
    for note in &outcome.notes {
        eprintln!("note: {}", printable(note));
    }
    let summary = &outcome.manifest.summary;
    padded(
        options.codes,
        summary.padded_type_codes,
        summary.padded_classifications,
    );
    let omitted: Vec<_> = outcome
        .manifest
        .publications
        .iter()
        .flat_map(|p| {
            p.omitted
                .iter()
                .map(|o| (p.source.path.as_str(), o.ordinal, &o.identifier, &o.error))
        })
        .collect();
    left_out(summary.omitted_records, &omitted, "the dataset");
    if !args.quiet {
        println!(
            "{}: {} written, {} unchanged, {} refused, {} removed",
            options.out.display(),
            outcome.written.len(),
            outcome.unchanged.len(),
            outcome.refused.len(),
            outcome.removed.len()
        );
        println!(
            "publications {}, activities {}, transactions {}, organisations {}",
            summary.current + summary.stale,
            summary.activities,
            summary.transactions,
            summary.organisations
        );
        if !outcome.manifest.complete {
            println!(
                "incomplete: {} stale and {} rejected publications, {} omitted records. See {}",
                summary.stale,
                summary.rejected,
                summary.omitted_records,
                options.out.join("manifest.json").display()
            );
        }
        if outcome.retained > 0 {
            println!(
                "{} files of earlier exports stay for readers that still use an earlier manifest",
                outcome.retained
            );
        }
    }
    Ok(
        if outcome.refused.is_empty() && summary.omitted_records == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(3)
        },
    )
}

fn run_files(
    dir: PathBuf,
    table: Option<String>,
    format: Listing,
    pin: Option<String>,
) -> Result<ExitCode> {
    let active = Active::open(&dir, pin.as_deref())?;
    let tables: Vec<&str> = match &table {
        Some(table) => vec![table.as_str()],
        None => active.tables().collect(),
    };
    let unicode = |path: &PathBuf| {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| Error::Usage(format!("{} is not Unicode text", path.display())))
    };
    let mut text = String::new();
    if format == Listing::Json {
        let mut listed = serde_json::Map::new();
        for name in &tables {
            let files = active.files(name)?;
            let listing = &active.manifest.tables[*name];
            let paths = files.iter().map(unicode).collect::<Result<Vec<_>>>()?;
            listed.insert(
                (*name).to_owned(),
                serde_json::json!({
                    "schema": listing.schema,
                    "rows": listing.rows,
                    "files": paths,
                }),
            );
        }
        let listing = serde_json::json!({
            "dataset": unicode(&active.root)?,
            "format": active.manifest.format,
            "manifest_sha256": active.sha256,
            "complete": active.manifest.complete,
            "tables": listed,
        });
        text = serde_json::to_string_pretty(&listing)
            .map_err(|e| Error::io("standard output")(std::io::Error::other(e)))?;
        text.push('\n');
    } else {
        for name in &tables {
            for path in active.files(name)? {
                let path = unicode(&path)?;
                // A line is one path. A path that holds a line break has no line form.
                if path.contains(['\n', '\r']) {
                    return Err(Error::Usage(format!(
                        "{path:?} holds a line break. Use --format json"
                    )));
                }
                if table.is_none() {
                    text.push_str(name);
                    text.push('\t');
                }
                text.push_str(&path);
                text.push('\n');
            }
        }
    }
    std::io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(Error::io("standard output"))?;
    Ok(ExitCode::SUCCESS)
}

fn run_sql(args: SqlArgs) -> Result<ExitCode> {
    let active = Active::open(&args.dir, None)?;
    let dialect = match args.dialect {
        DialectArg::Duckdb => Dialect::DuckDb,
        DialectArg::Postgres => Dialect::Postgres,
    };
    let target = args
        .to
        .as_deref()
        .map(|to| {
            to.parse::<CurrencyCode>()
                .map(|target| target.to_string())
                .map_err(|e| Error::Usage(format!("--to {to}: {e}")))
        })
        .transpose()?;
    let script = Script {
        dialect,
        schema: args.schema,
        keys: args.keys,
        program: args.program,
        totals: args.totals.then(|| iati::transform::request::Request {
            only: args.only,
            period: args.period.into(),
            by: by(args.by),
            target,
        }),
    };
    let text = sql::script(&active, &script)?;
    std::io::stdout()
        .lock()
        .write_all(text.as_bytes())
        .map_err(Error::io("standard output"))?;
    Ok(ExitCode::SUCCESS)
}

fn run_rows(dir: PathBuf, table: String, pin: Option<String>) -> Result<ExitCode> {
    let active = Active::open(&dir, pin.as_deref())?;
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::with_capacity(1 << 16, out.lock());
    rows::rows(&active, &table, &mut out)?;
    Ok(ExitCode::SUCCESS)
}

fn print_schema(markdown: bool) {
    for table in Table::ALL {
        let key = table.key().join(", ");
        if markdown {
            println!("### `{}`\n", table.name());
            println!("{} Schema `{}`. Key: `{key}`.\n", table.about(), table.id());
            println!("| Column | Type | Required | Meaning |\n| --- | --- | --- | --- |");
            for c in table.columns() {
                let required = if c.nullable { "" } else { "yes" };
                println!(
                    "| `{}` | {} | {required} | {} |",
                    c.name,
                    c.kind.label(),
                    c.about
                );
            }
            println!();
        } else {
            println!(
                "{} ({})\n  {}\n  key: {key}",
                table.name(),
                table.id(),
                table.about()
            );
            let width = table
                .columns()
                .iter()
                .map(|c| c.name.len())
                .max()
                .unwrap_or(0);
            for c in table.columns() {
                let null = if c.nullable { "null" } else { "    " };
                let kind = c.kind.label();
                println!("  {:<width$}  {kind:<14}  {null}  {}", c.name, c.about);
            }
            println!();
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Totals(args) => run_totals(args),
        Command::Export(args) => run_export(args),
        Command::Verify { dir, jobs } => {
            let (manifest, report) = dataset::verify(&dir, jobs)?;
            if !report.problems.is_empty() {
                return Err(Error::Destination(format!(
                    "{} failed verification\n{}",
                    dir.display(),
                    report.problems.join("\n")
                )));
            }
            println!(
                "{}: {} files, {} rows and {} bytes match the manifest",
                dir.display(),
                report.files,
                report.rows,
                report.bytes
            );
            if !manifest.complete {
                println!(
                    "incomplete: {} stale and {} rejected publications, {} omitted records",
                    manifest.summary.stale,
                    manifest.summary.rejected,
                    manifest.summary.omitted_records
                );
            }
            for note in &report.notes {
                println!("note: {}", printable(note));
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Files {
            dir,
            table,
            format,
            pin,
        } => run_files(dir, table, format, pin),
        Command::Sql(args) => run_sql(args),
        Command::Rows { dir, table, pin } => run_rows(dir, table, pin),
        Command::Schema { markdown } => {
            print_schema(markdown);
            Ok(ExitCode::SUCCESS)
        }
        Command::Sample { dir, force } => {
            let written = sample::write(&dir, force)?;
            println!(
                "{} synthetic files written to {}",
                written.len(),
                dir.display()
            );
            println!("Next: iati totals {} --type 3", dir.display());
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            // The line breaks are the command's own. Anything else unprintable came
            // from a path or a publication and is shown as an escape.
            let text = error.to_string();
            let lines: Vec<_> = text.lines().map(printable).collect();
            eprintln!("error: {}", lines.join("\n"));
            ExitCode::from(error.exit_code())
        }
    }
}
