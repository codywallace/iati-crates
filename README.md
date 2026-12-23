# IATI Crates

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](./LICENSE)
[![Tested with nextest](https://img.shields.io/badge/tested%20with-nextest-007EC6)](https://nexte.st/)<br>
[![iati-crates on crates.io](https://img.shields.io/crates/v/iati-crates)](https://crates.io/crates/iati-crates)
[![iati-crates docs.rs](https://img.shields.io/docsrs/iati-crates)](https://docs.rs/iati-crates/)
[![Combined all-time crates.io downloads across 12 published crates, 13,391 on 23 Dec 2026](https://img.shields.io/badge/12%20crates%20%C2%B7%20all--time%20downloads-13%2C391%20%C2%B7%2023%20Dec%202026-087e83)](#choose-a-crate)
<!-- /iati:badges -->

<p align="center">
  <img src="docs/assets/ferris-iati.svg" width="760" alt="Ferris at a laptop tracing XML and JSON publications through activities and transactions to tables and charts.">
</p>

**Read IATI XML and JSON in Rust. Analyse transactions, budgets and expenditure with SQL or dataframes.**

Publishers using the [International Aid Transparency Initiative (IATI) Standard](https://iatistandard.org/en/iati-standard/) report development and humanitarian funding in nested records. A single payment can belong to an activity with several sectors and locations. IATI Crates keeps those relationships intact so you can filter by sector, count the payment once and trace it back to its source.

Start with [`iati-crates`](https://docs.rs/iati-crates/) for a single Rust API, or choose one of the [specialist crates](#choose-a-crate). If you work in SQL or dataframes, [export Parquet once](#count-each-payment-once) and stay in your own tools.

| I want to… | Start here |
| --- | --- |
| Add IATI support to a Rust app | [Install from crates.io](#install-in-a-rust-project) and [read an activity](#read-an-activity) |
| Query disbursements in SQL or Python | [Export once](#count-each-payment-once), then use [DuckDB](#query-the-export-with-duckdb), [Polars or PyArrow](#read-the-same-export-in-polars-or-pyarrow) or [PostgreSQL](#load-the-export-into-postgresql) |
| Process large publications | [Export a whole snapshot](#keep-a-dataset-current) or [work with Arrow batches](crates/iati-arrow/README.md) |
| Build a reporting pipeline | [Rerun the export safely](#keep-a-dataset-current), [choose the source](#choose-a-source) and [set a validation policy](#choose-which-records-count) |
| Check a financial figure | [Convert disbursements](#convert-disbursements-at-historical-rates) or [read an organisation budget](#find-an-organisation-budget) |

All twelve packages are on crates.io at 0.3.0: the eleven libraries and `iati-cli`, which installs the `iati` command and writes the Parquet dataset. Each section says when it needs a checkout of this repository.

## Install in a Rust project

Add this dependency to `Cargo.toml`. The alias `iati` keeps imports short. The defaults give you XML parsing and transaction totals. For Arrow and Parquet exports, add `features = ["analytics"]` to the dependency. Rust 1.95 or newer is required.

<!-- iati:install -->
```toml
[dependencies]
iati = { package = "iati-crates", version = "0.3.0" }
```
<!-- /iati:install -->

<details>
<summary>Use a local checkout instead</summary>

If your project sits beside this repository, replace the registry dependency with the local path.

<!-- iati:dependency -->
```toml
[dependencies]
iati = { package = "iati-crates", path = "../iati-crates/crates/iati-crates" }
```
<!-- /iati:dependency -->

</details>

## Try it offline

How much did one activity disburse in US dollars? Run the [example](crates/iati-crates/examples/disbursements.rs) from a [repository checkout](https://github.com/codywallace/iati-crates) with Rust 1.95+. Fetch dependencies once with `cargo fetch --locked`. The calculation uses local files and needs no API key.

```sh
d=crates/iati-crates/tests/data
cargo run --quiet --locked --offline \
  -p iati-crates --features fx \
  --example disbursements -- \
  "$d/wwf.xml" "$d/rates.json" USD
```

> `XM-DEMO-MULTI USD 51014.00 (3 disbursements)`

The [activity](crates/iati-crates/tests/data/wwf.xml) and [monthly rates](crates/iati-crates/tests/data/rates.json) are synthetic. The three transfers total **CNY 350,070** and **GBP 800** before conversion.

## Count each payment once

**How much was disbursed in each year and currency?** The `iati` command answers from local XML and writes Parquet for SQL and dataframes. Install it from crates.io with Rust 1.95 or later, or take an executable for Linux, macOS or Windows from [its release](https://github.com/codywallace/iati-crates/releases/tag/iati-cli-v0.3.0), where no Rust is needed. The [command guide](crates/iati-cli/README.md#install) has each route with its checks. After the export, your own tools read the files.

### Ask the first question

```sh
cargo install --locked iati-cli
iati sample demo
iati totals demo --type 3
```

```text
type  period  currency  transactions  amount
3     2017    CNY                  2  350070
3     2017    GBP                  1     800
3     2019    USD                  1      75
3     2020    GBP                  2     200
3     2020    USD                  3     460
```

The four synthetic publications are built into the command, so the first answer needs no download. Periods come from the transaction date. Amounts stay exact, signed and in the published currency. The 2020 dollars are USD 500 less two USD 20 refunds. Add `--to USD --rates demo/rates.json` to price each payment at its value date, or `--by recipient` to divide each payment once among its countries. The [command guide](crates/iati-cli/README.md) lists every question.

### Export once for SQL and dataframes

```sh
iati export demo --out iati-data
```

This writes one Parquet file per publication for each [table](docs/dataset.md), and a `manifest.json` that names the files of the current export with their counts, totals and checksums. A file never changes once written. A later export adds files and replaces the manifest in one step, so **let the command name the files**. A pattern such as `*.parquet` can also match the files of an earlier export and count their amounts twice.

### Query the export with DuckDB

`iati sql` writes one view per table over exactly the files the manifest lists. Nothing is imported.

```sh
iati sql iati-data | duckdb iati.duckdb
```

Open `iati.duckdb` in [DuckDB](https://duckdb.org/docs/stable/data/parquet/overview) and query the views.

```sql
SELECT year(transaction_date) AS year, currency,
       count(*) AS transactions, sum(amount) AS amount
FROM transactions
WHERE type_code = '3'
GROUP BY ALL ORDER BY ALL;
```

To inspect the payments behind one row, select them. `dataset`, `activity_ordinal` and `transaction_ordinal` locate each one in its source file.

```sql
SELECT dataset, activity_ordinal, transaction_ordinal, activity_id, amount
FROM transactions
WHERE type_code = '3' AND year(transaction_date) = 2020 AND currency = 'GBP';
```

For one answer with no database file, `iati sql iati-data --totals --type 3 | duckdb` adds the first question to the views. It accepts the grouping options of `iati totals`.

### Read the same export in Polars or PyArrow

`iati files` prints the paths of one table, one to a line. [Scan them lazily](https://docs.pola.rs/api/python/stable/reference/api/polars.scan_parquet.html) and collect the grouped result.

```python
import subprocess

import polars as pl

def files(table):
    listing = subprocess.run(
        ["iati", "files", "iati-data", table], check=True, capture_output=True, text=True
    )
    return listing.stdout.splitlines()

totals = (
    pl.scan_parquet(files("transactions"))
    .filter(pl.col("type_code") == "3")
    .group_by(pl.col("transaction_date").dt.year().alias("year"), "currency")
    .agg(pl.len().alias("transactions"), pl.col("amount").sum())
    .sort("year", "currency")
    .collect()
)
print(totals)
```

[PyArrow](https://arrow.apache.org/docs/python/dataset.html) takes the same list.

```python
import pyarrow.dataset as ds

payments = ds.dataset(files("transactions"), format="parquet").to_table(
    filter=ds.field("type_code") == "3"
)
```

DuckDB, Polars and PyArrow each return the five rows above from the sample.

### Load the export into PostgreSQL

The same command writes a `psql` script: typed tables, every row copied, one transaction. A failed step leaves the previous tables untouched.

```sh
iati sql iati-data --dialect postgres --keys | psql --dbname analysis
```

```sql
SELECT extract(year FROM transaction_date) AS year, currency,
       count(*) AS transactions, sum(amount) AS amount
FROM iati.transactions
WHERE type_code = '3'
GROUP BY 1, 2 ORDER BY 1, 2;
```

Use a database you can afford to reload. The script replaces only tables that an earlier `iati sql` load created in its schema.

### Filter by sector without multiplying totals

An activity with two sectors has two rows in `allocations`. A plain join would return each of its payments twice. Test membership with `EXISTS` or a semi-join on the activity key.

```sql
SELECT year(t.transaction_date) AS year, t.currency,
       count(*) AS transactions, sum(t.amount) AS amount
FROM transactions AS t
WHERE t.type_code = '3' AND EXISTS (
    SELECT 1 FROM allocations AS a
    WHERE (a.snapshot, a.dataset, a.activity_ordinal)
        = (t.snapshot, t.dataset, t.activity_ordinal)
      AND a.dimension = 'sector' AND a.code IN ('11110', '11120'))
GROUP BY ALL ORDER BY ALL;
```

The sample keeps one payment in 2019, two in pounds and three in dollars in 2020. To split money between sectors or countries, sum `sectors` or `recipients` instead. Each payment is [divided once](docs/dataset.md#divide-a-payment-once) and its parts add up to the payment.

[dataset.sql](analytics/dataset.sql) holds these queries for the views. [dataset.py](analytics/dataset.py) asks the same question in DuckDB, lazy Polars and PyArrow, optionally loads PostgreSQL, and fails unless every engine returns identical counts and signed sums. [engines.py](scripts/engines.py) checks the statements `iati sql` writes against answers calculated from the XML without this code. A program without the command can read `tables.<name>.files` in `manifest.json`, which is the same list.

<details>
<summary>Use the released Rust exporter instead of the command</summary>

The library crates export the full model without the command. The [Rust example](crates/iati-crates/examples/relational.rs) writes `nodes`, `fields` and `money` Parquet files for a synthetic [activity](crates/iati-crates/tests/data/full-activity.xml) and [organisation](crates/iati-crates/tests/data/full-organisation.xml). Run it from the repository root with a new output directory.

```sh
cargo run --release --locked -p iati-crates --features analytics \
  --example relational -- target/guide
```

Only two of the ten monetary rows are disbursements. Select transactions of type `3` before summing, which leaves out the organisation's budgets and expenditure.

```sql
SELECT year(CAST(transaction_date AS DATE)) AS year, currency,
       count(*) AS transactions, sum(amount) AS amount
FROM read_parquet('target/guide/*-money.parquet')
WHERE kind = 'transaction' AND type_code = '3'
GROUP BY ALL ORDER BY ALL;
```

Expect **GBP 100.00** and **USD −20.00** in 2020. The [PostgreSQL walkthrough](analytics/README.md#full-model-tables-and-sql) loads the same tables, repeats the load and tests rollback on conflicting data. Use a disposable database.

</details>

## Keep a dataset current

Point the export at a directory of publications and run it again whenever they change.

```sh
iati export publications/ --out iati-data --skip-refused
iati verify iati-data
```

- **Replay is safe.** A publication is identified by the SHA-256 of its bytes. An unchanged one is skipped. A changed one gets new files, so stale rows disappear and nothing is counted twice.
- **Readers see one whole export.** Files are immutable and carry a digest of their content in their names. The manifest is replaced in one step after every file it lists is in place, and it is the only list of current files. Files it stops listing stay for one hour by default, set with `--retain`, so a reader that began with the previous manifest can finish.
- **Nothing partial is published.** A publication is accepted only when the reader reaches a clean end of input. A refused publication keeps its last good copy, the manifest says `"complete": false` and the exit code is 3.
- **A failure is never mistaken for a refusal.** An unreadable input or a failed write ends the run with exit code 1 and stores no verdict about the publication. The previous export stays in place.
- **Verdicts follow the program.** The manifest records the version and build that wrote it. A newer build, or other settings, reads every publication again, including those refused before.
- **Every total is checkable.** The manifest lists each file with its checksum and each publication with its counts and signed totals by currency. `iati verify` recomputes every checksum, and `iati export --rebuild` replaces a damaged file.

The [dataset guide](docs/dataset.md) gives the format, its versioning and the rules for readers in full. A dataset written by the earlier prototype has no versioned files. Export it into a new directory.

Add `--full` for the `nodes`, `fields` and `money` tables of the complete model, including organisation budgets. Add `--to USD --rates FILE` for converted amounts and a `valuations` table that records the rate used or the reason none applied.

Real publications carry blemishes. A code published as `"3 "` is kept as written, shown in quotes and counted, and `--codes trimmed` reads it as `3`. One invalid record refuses its publication unless you pass `--skip-invalid-records`, which leaves the record out, counts it and marks the dataset incomplete. The [command guide](crates/iati-cli/README.md#what-is-read) shows both.

For durable ingestion, `dataset.py --postgres` loads the Parquet files into PostgreSQL one publication per transaction and checks a repeated load. The [replay walkthrough](analytics/README.md#replaying-an-immutable-import) covers conflict detection and rollback. Rust code can build the same Arrow batches with [`iati::arrow::view`](crates/iati-arrow/README.md).

## Read an activity

With the [registry dependency](#install-in-a-rust-project), copy [wwf.xml](https://github.com/codywallace/iati-crates/blob/main/crates/iati-crates/tests/data/wwf.xml) to `activities.xml` in your project root. The last transfer has no currency of its own, so it inherits GBP from the activity. Code `3` in `transaction-type` means disbursement.

```xml
<transaction>
  <transaction-type code="3" />
  <transaction-date iso-date="2017-01-01" />
  <value value-date="2016-03-15">800</value>
</transaction>
```

Save this as `src/main.rs` and run `cargo run`. Borrow each `Transaction` from its `Activity`, inspect the signed `Money` value and [total disbursements by currency](crates/iati-crates/examples/totals.rs). This example requires a value date for every transfer.

<!-- iati:example -->
```rust
use iati::{Activity, Money, TxType, transform::Totals, xml};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let payments = Totals::new().only(TxType::Disbursement);
    for row in xml::open("activities.xml")? {
        let activity: Activity = row?;
        println!("{}", activity.iati_identifier);
        for tx in &activity.transactions {
            let money: &Money = &tx.value;
            let default = activity.default_currency.as_ref();
            let currency = money.effective_currency(default)?;
            let value_date = money.value_date.ok_or("missing value date")?;
            println!(
                "{} {} {currency} {} {value_date}",
                tx.code_text(), money.amount, tx.date
            );
        }
        let report = payments.for_activity(&activity)?.require_complete()?;
        for (key, amount) in report.groups {
            println!("{} {}", key.currency, amount.text());
        }
    }
    Ok(())
}
```
<!-- /iati:example -->

The last transfer prints `3 800 GBP 2017-01-01 2016-03-15`. Treat streamed results as provisional until the reader reaches a clean end of file and source integrity checks pass.

<details>
<summary>Read both education sectors from a full 2.03 activity</summary>

Enable `schema` and read [full-activity.xml](crates/iati-crates/tests/data/full-activity.xml) into a string named `xml`. In a function returning `Result`, the [typed reader](crates/iati-crates/examples/full.rs) exposes both codes, `11110` and `11120`.

```rust
use iati::schema::{self, v203::Activities};

let doc = schema::parse(xml.as_bytes(), Default::default())?;
let activities = Activities::get(&doc).ok_or("expected IATI 2.03 activities")?;
for activity in activities.iati_activity() {
    for sector in activity.sector() {
        println!("{}", sector.attr_code().as_str());
    }
}
```

Use `schema::visit` to stream complete records or `schema::parse_fragment` for a single activity, transaction, budget or organisation of a known version.

</details>

## Convert disbursements at historical rates

Report by **transaction date** and price by **value date**. All three transfers fall in 2017, but the snapshot quotes units per USD for January, February and March 2016. Converting each transfer first gives **350,000 ÷ 7 + 70 ÷ 5 + 800 ÷ 0.8 = USD 51,014.00**.

Add `features = ["fx"]` to the `iati` dependency and copy [rates.json](crates/iati-crates/tests/data/rates.json) beside `activities.xml`. Replace the `payments` declaration in [the Rust example](#read-an-activity).

```rust
let rates = iati::fx::Snapshot::open("rates.json")?;
let usd = "USD".parse()?;
let payments = Totals::new()
    .only(TxType::Disbursement)
    .in_currency(&usd, &rates);
```

- **Select the flow.** Keep reversals signed. Count expenditure (code `4`), budgets and planned disbursements separately.
- **Check coverage.** Use `require_complete()` to catch incomplete totals. Investigate missing currencies and rates.
- **Round once.** Combine unrounded results across activities. Use [display rounding](docs/migration.md#valuation-choices) for the final result.

For other rate sources, enable `imf` for [historical IMF rates](crates/iati-fx/README.md) or supply a [custom provider](crates/iati-crates/examples/custom_provider.rs).

Run the [independent financial checks](scripts/references.py) against the [synthetic fixtures](crates/iati-crates/tests/data/README.md). See [financial verification](docs/verification.md) for the historical controls.

## Find an organisation budget

What did an organisation budget for Zambia in 2027? The [organisation example](crates/iati-crates/examples/organisation_budgets.rs) reads a [separate publication](crates/iati-crates/tests/data/zambia-2.03.xml) from the repository root.

```sh
cargo run --locked -p iati-crates --no-default-features \
  --features schema --example organisation_budgets
```

Given a 2.03 `Organisation` from the reader, select the exact budget period and inspect [expenditure](crates/iati-crates/examples/full.rs) separately.

```rust
for (_, budget) in org.country_budgets_for("ZM", "2027-01-01", "2027-12-31") {
    println!("ZM budget {}", budget.value().text().as_str());
}
for spent in org.total_expenditure() {
    println!("Expenditure {}", spent.value().text().as_str());
}
```

The **USD 250,000** budget inherits the organisation’s currency and already includes the two USD 75,000 lines. The organisation separately reported **USD 760,000** in 2025 expenditure. Keep each header separate from its breakdown and [check for overlap](docs/organisation-budgets.md#reconcile-without-multiplying-money).

<details>
<summary>Calculate disbursements for Zambia under a country allocation policy</summary>

Run a [separate synthetic country analysis](crates/iati-crates/examples/country.rs) from the repository root.

```sh
cargo run --locked -p iati-crates --features finance --example country
```

A GBP 100 payment priced on its December 2019 value date and a USD 20 reversal give **USD 111.31** for 2020. The example counts an activity in full only for a single country with an absent or 100% share and no regional or transaction-level geography. A USD 500 flow on a shared activity stays **pending allocation**. A country match alone cannot allocate every transaction.

</details>

## Choose a source

| Source | What you receive |
| --- | --- |
| Local XML or JSON | Reproducible input under your own limits. [Financial JSON](crates/iati-json/README.md) accepts objects, arrays and identifier maps. Use `full-json` for versioned trees and nested Datastore responses. |
| [Bulk Data Service](crates/iati-crates/examples/bulk_stream.rs) | Publication files, including activities outside the index. Check for missing or stale copies. |
| [Datastore API](crates/iati-crates/examples/datastore.rs) | Indexed rows matching a query. The service can omit critically invalid activities while keeping eligible siblings. |

Record the source and revision when you compare totals. The [Bulk service](https://bulk-data.iatistandard.org/) lists cached XML publications in a JSON index. The [Datastore API](https://docs.datastore.iatistandard.org/en/latest/api/) searches an index of eligible records.

- [Verify a Bulk publication and stream records](crates/iati-crates/examples/bulk_stream.rs) with `bulk,schema`.
- [Page through Datastore results](crates/iati-crates/examples/datastore.rs) with `full-json,datastore`. Use [bounded pages](docs/validation.md#search-and-page) for large result sets. Keep API keys out of logs and command arguments.

## Choose which records count

Use `validation` for local rules and codelists, `validator` to replay saved reports and `validator-http` for published reports. Adding `with_validation` annotates the records. Filtering requires an explicit [policy and scope](docs/validation.md#evidence-and-policy-decisions).

A [test publication](docs/verification-validator.md) illustrates why scope matters. Annotation retained all 1,000 activities. `NoCritical` retained 985 at activity scope and zero at document scope. Missing or stale evidence remains unresolved. Check financial completeness separately.

Start with [offline Bulk replay](crates/iati-crates/examples/bulk_reports.rs) or the [Datastore example with reports](crates/iati-crates/examples/datastore_reports.rs). Use a [complete publication inventory](docs/validation.md#use-the-original-publication) to attribute findings when identifiers repeat. Uploading XML requires `validator-submit` and an explicit call.

## Choose a crate

The eleven library crates are on crates.io, and `iati-cli` joins them with 0.3.0. Start with `iati-crates` for XML parsing and transaction totals, or depend directly on a specialist crate. The feature names below apply to `iati-crates`. Disable default features for shared types alone.

<!-- iati:catalog -->
| Crate | Purpose and features |
| :--- | :--- |
| **[iati-crates](https://crates.io/crates/iati-crates/0.3.0)**<br>[Guide](crates/iati-crates)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-crates/0.3.0/iati_crates/) | Access all ten specialist crates through one API<br>Defaults to `xml` and `transform` |
| **[iati-types](https://crates.io/crates/iati-types/0.3.0)**<br>[Guide](crates/iati-types)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-types/0.3.0/iati_types/) | Share activity, transaction and money types<br>Always included |
| **[iati-xml](https://crates.io/crates/iati-xml/0.3.0)**<br>[Guide](crates/iati-xml)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-xml/0.3.0/iati_xml/) | Stream financial fields from XML<br>`xml` · default |
| **[iati-transform](https://crates.io/crates/iati-transform/0.3.0)**<br>[Guide](crates/iati-transform)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-transform/0.3.0/iati_transform/) | Sum transactions by currency<br>`transform` · default |
| **[iati-fx](https://crates.io/crates/iati-fx/0.3.0)**<br>[Guide](crates/iati-fx)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-fx/0.3.0/iati_fx/) | Convert amounts using historical exchange rates<br>`fx`, `imf` |
| **[iati-schema](https://crates.io/crates/iati-schema/0.3.0)**<br>[Guide](crates/iati-schema)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-schema/0.3.0/iati_schema/) | Read full activities and organisations<br>`schema`, `legacy`, `validation`, `full-json` |
| **[iati-codelists](https://crates.io/crates/iati-codelists/0.3.0)**<br>[Guide](crates/iati-codelists)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-codelists/0.3.0/iati_codelists/) | Resolve codes, labels and vocabularies<br>`codelists` |
| **[iati-json](https://crates.io/crates/iati-json/0.3.0)**<br>[Guide](crates/iati-json)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-json/0.3.0/iati_json/) | Read JSON and query the Datastore<br>`json`, `full-json`, `datastore` |
| **[iati-bulk](https://crates.io/crates/iati-bulk/0.3.0)**<br>[Guide](crates/iati-bulk)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-bulk/0.3.0/iati_bulk/) | Verify archives and sync publications<br>`bulk` |
| **[iati-validator](https://crates.io/crates/iati-validator/0.3.0)**<br>[Guide](crates/iati-validator)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-validator/0.3.0/iati_validator/) | Read Validator reports and filter records by severity<br>`validator`, `validator-http`, `validator-submit` |
| **[iati-arrow](https://crates.io/crates/iati-arrow/0.3.0)**<br>[Guide](crates/iati-arrow)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-arrow/0.3.0/iati_arrow/) | Export Arrow tables and Parquet files<br>`arrow`, `parquet`, `analytics`, `quality` |
| **[iati-cli](https://crates.io/crates/iati-cli/0.3.0)**<br>[Guide](crates/iati-cli)&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/iati-cli/0.3.0/iati_cli/) | Answer questions and export Parquet from a terminal<br>Installs the `iati` command |
<!-- /iati:catalog -->

The `serde` feature adds model derives. The `finance` feature combines `schema`, `xml`, `transform` and `fx`. Version 2.03 is the default. The full reader supports 2.01 and 2.02 with `legacy`. The financial reader has separate runtime options. Preserve the source bytes when you need an audit trail. XML writing is outside the current scope.

## How does it compare?

The [benchmark report](docs/benchmarks.md) runs IATI Crates beside [IATI Tables](https://github.com/IATI/iati-tables), the [Country Development Finance Data](https://github.com/iati-data-access/data-backend) flattener and [IATI.cloud](https://github.com/zimmerman-team/IATI.cloud) on the same publications. Each tool's totals were checked against independently calculated answers before any time was compared.

| Same job, 1,000,000 synthetic transactions | IATI Crates | Comparator | Processor time |
| --- | ---: | ---: | ---: |
| XML into typed PostgreSQL tables | 49.3 s | IATI Tables, 155 s | 7 times less |
| XML into analysis files with US dollar amounts by recipient and sector | 0.84 s | CDFD flattener, 101 s | 12 times less |
| XML into a running query server | 49.3 s | IATI.cloud, 202 s | 25 times less |

- **Without a database.** `iati totals` read those million transactions in 0.22 s, and a real 12 GB snapshot in about 9 s with 211 MB of memory.
- **Where it is behind.** Its PostgreSQL tables are about six times larger than IATI Tables'. IATI.cloud's index answers a repeated server query faster. It refuses 3.6% of real publications whole, mostly version 1 files that the other tools read. It has no hosted service. Its executables carry no vendor code signature and its Python wheels are on no package index.
- **On real publications.** On a 327-publication sample, IATI Tables and IATI Crates counted the same 365,419 transactions, group by group, in the 314 files both accepted. 734 of the 748 group sums were identical and 14 differed by less than 10⁻⁹. Another 447 transactions were in files IATI Crates refused. Grouped totals were compared, not individual transactions.
- **The first answer.** From the public 0.3.0 release, a correct first total took 0.3 to 1.5 s with a downloaded executable and 0.3 to 7.6 s with pip or uvx, on Linux, macOS and Windows, including the download and its checksum. `cargo install` took from 33 s on a twelve-core laptop to seven minutes on a hosted Intel macOS runner. Later answers take milliseconds.

The comparison is a set of medians from one laptop that was in use, measured on 23 December 2026 with 0.3.0. A second run under heavy load gave processor-time ratios of 8, 20 and 20. The first-answer times are scripted runs on GitHub's hosted runners and on that laptop. Elapsed time rewards using more cores, so processor time is the like-for-like column. The report gives the ranges, the method and the limits.

## How much memory does it use?

These previously recorded parser measurements used local release builds on an Apple M6. The [projection benchmark](scripts/memory.py) generated one transaction per record. The [full-model benchmark](scripts/schema_memory.py) used two per small record. Times are five-run medians and memory is process peak RSS. The workloads exercise different fields and sizes.

| Local release workload | Elapsed | Peak resident memory |
| --- | ---: | ---: |
| Stream 100,000 financial records | 86.413 ms | 2.30 MiB |
| Strict full reader, 100,000 small records | 1.511 s | 2.55 MiB |
| Read one large record with 100,000 transactions | 129.841 ms | 190.84 MiB |

Collecting the financial records used 166.30 MiB. Streaming helps most when many records are individually small. Size limits, concurrent requests, cached reports and anything the caller retains still matter.

These local measurements used Rust 1.100.1 and a warm filesystem cache. They exclude live network latency. In the [repeated archive comparison](docs/verification-maintainer.md#archive-replay) the two readers agreed on financial fields for **11,180,229 transactions** in files both accepted. Their acceptance criteria differ. Check the [coverage matrix](docs/coverage.md) when selecting a reader.

These tests measure the Rust readers only. Export, indexing and query time depend on the rest of your pipeline.

## Standards and development

- [Standards sources](standards/README.md) · [Schema paths](crates/iati-schema/schema-paths.tsv) · [Codelist coverage](crates/iati-codelists/COVERAGE.md) · [Local rules](crates/iati-schema/RULES.md)
- [Migration](docs/migration.md) · [Financial checks](docs/verification.md) · [Schema verification](docs/verification-next.md) · [Validation and analytics](docs/verification-validator.md)
- [Current verification](docs/verification-owner.md) · [Release readiness](docs/release-readiness.md) · [Maintainer controls](docs/maintainers.md) · [Upstream monitoring](docs/upstream-watch.md)
- [Release history](CHANGELOG.md) · [Third-party notices](docs/legal/THIRD-PARTY-NOTICES.md) · [Contributor FAQ](docs/legal/CLA-FAQ.md) · [Report a security issue](.github/SECURITY.md)
- [Dataset format](docs/dataset.md) · [Benchmarks](docs/benchmarks.md) · [Adoption review](docs/adoption.md) · [Query architecture](docs/architecture.md) · [Data Commons prototype](docs/datacommons.md)

Start with `bash scripts/dev.sh quick`. Run `bash scripts/dev.sh full` before review. The full check requires Python 3.12 or newer. We welcome [AI-assisted contributions](.github/CONTRIBUTING.md#ai-assisted-contributions-are-welcome) with human review.

## License

IATI Crates is licensed under the
[GNU Affero General Public License v3.0](LICENSE)
(AGPL-3.0-only).

Separate commercial licensing options are available.
See [Licensing](docs/legal/LICENSING.md) for details.

## Contributing

Contributions are welcome. Please review the
[Contribution Guidelines](.github/CONTRIBUTING.md)
and [Contributor License Agreement](docs/legal/CLA.md)
before submitting a pull request.
