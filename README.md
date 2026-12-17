# IATI Crates

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.2.0](https://img.shields.io/badge/source-0.2.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](./LICENSE)
[![No registry release](https://img.shields.io/badge/crates.io-unreleased-666666)](https://github.com/codywallace/iati-crates)
<!-- /iati:badges -->

[![Tested with nextest](https://img.shields.io/badge/tested%20with-nextest-007EC6)](https://nexte.st/)
[![Combined all-time crates.io downloads across three published crates, 12,389 on 16 Dec 2026](https://img.shields.io/badge/3%20crates%20%C2%B7%20all--time%20downloads-12%2C389%20%C2%B7%2016%20Dec%202026-087e83)](#choose-a-crate)
<!-- Refresh from GET /api/v1/crates with repeated ids[] from cargo metadata and per_page=100.
Check .github/registry.toml, then sum downloads once per published ID (iati-types, iati-xml, iati-transform) and date the snapshot. -->

<p align="center">
  <img src="docs/assets/ferris-iati.svg" width="760" alt="Ferris at a laptop tracing XML and JSON publications through activities and transactions to tables and charts.">
</p>

**IATI Crates maps nested XML and JSON into typed Rust models for activities, transactions and organisations.**

The [International Aid Transparency Initiative (IATI) Standard](https://iatistandard.org/en/iati-standard/) defines how organisations report development and humanitarian funding. An activity can span several countries and sectors and contain its own budgets, transactions and results. Separate organisation files cover overall expenditure and budgets for individual countries or regions.

The [Bulk Data Service](https://bulk-data.iatistandard.org/) provides JSON indexes and cached XML publications. The [Datastore API](https://docs.datastore.iatistandard.org/en/latest/api/) can return matching activities as nested JSON. Even after parsing the JSON, your application still has to interpret codes, keep repeated fields together and resolve defaults. A publisher can specify the currency on each transaction or set it once for the activity.

[Quick start](#try-it-offline) · [Rust API](#read-an-activity) · [Budgets](#find-an-organisation-budget) · [Sources](#choose-a-source) · [Validation](#choose-which-records-count) · [Analytics](#count-each-payment-once) · [Crates](#choose-a-crate) · [Performance](#how-much-memory-does-it-use)

## Why Rust for IATI?

`iati-crates` handles the parsing and field mapping so you can reuse the same transformations across analytics pipelines and aid information management systems.

- **Type safety.** Code `3` means *finalisation* in `activity-status` and *disbursement* in `transaction-type`. Use `.only(TxType::Disbursement)` to select disbursements. Passing the string `"3"` instead is a compile-time error.
- **Error handling.** `Option` tells you whether a transaction specifies its own currency. If both the currency and the activity default are missing, `effective_currency` returns a `MissingCurrency` error through `Result`.
- **Memory control.** Stream XML one record at a time, borrow the fields you need and drop each record as you go. [Peak memory](#how-much-memory-does-it-use) depends on record size and what you retain.
- **Your reporting rules.** Opt into local validation or official Validator reports. Choose whether to annotate or filter records, which transactions to aggregate and how to convert currencies.

## Try it offline

How much did one activity disburse in US dollars? Run the [example](crates/iati-crates/examples/disbursements.rs) from the **repository root** with **Rust 1.95+**. Cache dependencies once with `cargo fetch --locked` if needed.

```sh
d=crates/iati-crates/tests/data
cargo run --quiet --locked --offline \
  -p iati-crates --features fx \
  --example disbursements -- \
  "$d/wwf.xml" "$d/rates.json" USD
```

> `XM-DEMO-MULTI USD 51014.00 (3 disbursements)`

The [activity](crates/iati-crates/tests/data/wwf.xml) and [monthly rates](crates/iati-crates/tests/data/rates.json) are synthetic. The three transfers total **CNY 350,070** and **GBP 800** before conversion.

## Read an activity

For totals, the **financial projection** reads typed transactions and exact decimal amounts without building the entire activity tree. Choose the **full versioned model** when you also need repeated sectors, multilingual narratives or results indicators.

In a Rust project beside this checkout, add the dependency to the existing `[dependencies]` section in `Cargo.toml`. Here `iati` is an alias for the library the workspace examples import as `iati_crates`.

<!-- iati:dependency -->
```toml
[dependencies]
iati = { package = "iati-crates", path = "../iati-crates/crates/iati-crates" }
```
<!-- /iati:dependency -->

Copy [wwf.xml](crates/iati-crates/tests/data/wwf.xml) to `activities.xml` in your project root. In its final transaction, code `3` means disbursement. The value inherits GBP from the activity.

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

<details>
<summary>Reproduce the synthetic calculations and compare historical controls</summary>

Run the [three synthetic scenarios](crates/iati-crates/tests/data/README.md) and their [independent decimal calculation](scripts/references.py) from the repository root.

```sh
cargo test --locked -p iati-crates --features fx,validator --test references
python3 -B scripts/references.py
```

The separately verified historical controls used private publisher and IMF inputs. The public tests use invented amounts with the same flow counts.

| Historical control | Code 3 disbursements | Net USD |
| --- | ---: | ---: |
| USAID Bolivia | 202 | 28,183,938.00 |
| WWF UK | 3 | 928,766.78 |
| Malaria Consortium | 182 | 459,429.00 |

These are controls for selected flows. The Malaria Consortium extract also contains 16 expenditures that stay outside the disbursement total.

</details>

## Find an organisation budget

What did an organisation commit to Zambia in 2027? The [organisation example](crates/iati-crates/examples/organisation_budgets.rs) reads a [separate publication](crates/iati-crates/tests/data/zambia-2.03.xml) from the repository root.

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

Both network examples below run inside a fallible async function. Neither makes Validator requests or adds validation filters.

<details>
<summary>Download and verify one Bulk publication</summary>

Enable `bulk`. Supply a fresh directory `dir` to the anonymous [Bulk client](crates/iati-bulk/README.md). Check completion for the selected dataset before reading its XML.

```rust
use iati::bulk::{Client, Scope};

let client = Client::new()?;
let index = client.index().await?;
let dataset = index.datasets().iter()
    .find(|d| d.short_name == "wwf-uk-cn")
    .ok_or("unknown dataset")?;
let result = client.sync(&index, &dir, &[&dataset.id]).await?;
result.require_complete(Scope::Selected)?;
```

The [streaming example](crates/iati-crates/examples/bulk_stream.rs) also enables `schema` to count transactions. This command uses the live service.

```sh
cargo run --locked -p iati-crates --features bulk,schema \
  --example bulk_stream -- wwf-uk-cn target/wwf-new
```

</details>

### Page through the Datastore

Enable `datastore` and pass a Gateway key as `key`. Read at most four pages of 25 matching activities for Zambia.

```rust
let store = iati::Datastore::new(key);
let mut pages = store.activities().country("ZM").page_size(25).pager()?;
for _ in 0..4 {
    let Some(page) = pages.next_page(Ok).await? else { break };
    println!("{} activities", page.rows.len());
}
```

See [paging and limits](docs/validation.md#search-and-page). The lower-level [datastore.rs](crates/iati-crates/examples/datastore.rs) reads `IATI_DATASTORE_API_KEY` from its process environment and uses `full-json,datastore` to inspect nested transactions and budgets. Keep keys out of logs and command arguments.

## Choose which records count

Use `validation` for local rules and codelists. Replay saved reports offline with `validator` or retrieve published reports with `validator-http`. Adding `with_validation` alone annotates records. **Filtering is a separate choice.**

With `datastore,validator-http`, reuse `store` and a key authorised for both services. A page alone cannot prove an identifier is unique. Supply a document `id` and its `inventory`. A [complete publication scan](docs/validation.md#use-the-original-publication) with `bulk,schema,validator` builds the inventory for that revision.

```rust
use iati::validator::{Client, Detail, LookupBudget, Policy, Scope, Unknown};

let mut reports = Client::new(key)?.session(Detail::Full, LookupBudget::default());
let mut reviewed = store.activities().document(id).page_size(4)
    .with_validation(&mut reports)
    .inventory(&inventory)
    .validation_policy(Scope::Activity, Policy::NoCritical)
    .unknown(Unknown::Abort)
    .pager()?;
if let Some(page) = reviewed.next_page(Ok).await? {
    println!("{:?}", page.coverage);
}
```

This [policy](docs/validation.md#evidence-and-policy-decisions) excludes activities with critical findings. Missing or stale evidence stays unresolved, so `Abort` stops the page. Check financial eligibility separately. Submitting XML requires `validator-submit` and an explicit call.

One report covered all [1,000 activities in the test publication](docs/verification-validator.md). Annotation retained **1,000**. `NoCritical` retained **985** at activity scope and **0** at document scope.

Try [offline Bulk replay](crates/iati-crates/examples/bulk_reports.rs) with `bulk,validation,validator`. For live annotation, [datastore_reports.rs](crates/iati-crates/examples/datastore_reports.rs) takes the shared Gateway key from a secret manager on standard input.

## Count each payment once

Return to the [two-sector activity](crates/iati-crates/tests/data/full-activity.xml). The [Rust exporter](crates/iati-crates/examples/relational.rs) builds Arrow tables for nodes, fields and money, then writes separate Parquet files for the activity and [an organisation](crates/iati-crates/tests/data/full-organisation.xml). Run from the repository root with a new output directory.

```sh
cargo run --locked -p iati-crates --features analytics \
  --example relational -- target/guide
```

<details>
<summary>Build the Arrow tables and set up Python</summary>

With `analytics`, take a parsed activity `record` and output path `dir` as in `relational.rs`. Give each occurrence a stable snapshot, dataset and ordinal.

```rust
use iati::arrow::relational::Source;
use std::fs::File;

let source = Source { snapshot: "example-v2", dataset: "activity", ordinal: 1 };
let tables = source.tables(record, "en")?;
let out = |name: &str| File::create_new(dir.join(format!("activity-{name}.parquet")));
tables.write_parquet([out("nodes")?, out("fields")?, out("money")?])?;
```

From the repository root, prepare the [Python examples](analytics/README.md#full-model-tables-and-sql) and start an interpreter.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install 'polars==2.2.0' 'psycopg[binary]==3.3.10'
.venv/bin/python
```

</details>

### Group transfers in Polars

Filter the money DataFrame to code `3` transactions before summing. This leaves out the organisation’s USD 2,000 total budget and USD 800 total expenditure, including their detail lines.

```python
import polars as pl

money = pl.read_parquet("target/guide/*-money.parquet")
totals = (
    money.filter((pl.col("kind") == "transaction") & (pl.col("type_code") == "3"))
    .group_by("currency")
    .agg(pl.col("amount").sum())
    .sort("currency")
)
for currency, amount in totals.iter_rows():
    print(f"{currency} {amount:.2f}")
```

```text
GBP 100.00
USD -20.00
```

To filter by sector, use a **semi-join** in [Polars](analytics/relational.py) or **`EXISTS`** in [PostgreSQL](analytics/relational.sql). Match the snapshot, dataset and record ordinal. Both approaches test membership without making a copy of the payment for every sector.

<details>
<summary>Load the tables and run the same calculation in PostgreSQL</summary>

Before starting Python, point libpq (`PGHOST`, `PGDATABASE`, `PGUSER`) at a **disposable PostgreSQL 16 database** with permission to create temporary tables. Continue in the Polars session above. The [loader](analytics/replay.py) and query must share a connection because the [tables and views](analytics/relational.sql) disappear on disconnect.

```python
from pathlib import Path
import psycopg
from analytics.replay import load_model

nodes = pl.read_parquet("target/guide/*-nodes.parquet")
fields = pl.read_parquet("target/guide/*-fields.parquet")
with psycopg.connect("application_name=iati_check", autocommit=True) as db:
    db.execute(Path("analytics/relational.sql").read_text())
    load_model(db, (nodes, fields, money))
    rows = db.execute("""
        SELECT currency, sum(amount) AS net
        FROM actual_disbursements
        GROUP BY currency ORDER BY currency
    """).fetchall()
    for currency, amount in rows:
        print(f"{currency} {amount:.2f}")
```

The view selects code `3` transactions. Expect the same **GBP 100.00** and **USD −20.00**. Run `.venv/bin/python analytics/relational.py target/guide 'application_name=iati_check'` to check replay, conflict rollback and sector totals.

</details>

## Choose a crate

Use `iati-crates` for a single entry point or depend directly on any specialist. The default facade enables `xml` and `transform`. Disable default features for types alone. Facade feature names below can differ from a specialist’s own features.

<!-- iati:catalog -->
| Crate | Use it to | Facade features | Registry |
| --- | --- | --- | --- |
| [iati-crates](crates/iati-crates) | Combine the specialists through one API | Defaults or types only | Unreleased |
| [iati-types](crates/iati-types) | Share activity, transaction and money types | Always present | [![iati-types on crates.io](https://img.shields.io/crates/v/iati-types)](https://crates.io/crates/iati-types) [![iati-types downloads](https://img.shields.io/crates/d/iati-types)](https://crates.io/crates/iati-types) [![iati-types docs.rs](https://img.shields.io/docsrs/iati-types)](https://docs.rs/iati-types/) |
| [iati-xml](crates/iati-xml) | Stream financial fields from XML | `xml` · default | [![iati-xml on crates.io](https://img.shields.io/crates/v/iati-xml)](https://crates.io/crates/iati-xml) [![iati-xml downloads](https://img.shields.io/crates/d/iati-xml)](https://crates.io/crates/iati-xml) [![iati-xml docs.rs](https://img.shields.io/docsrs/iati-xml)](https://docs.rs/iati-xml/) |
| [iati-transform](crates/iati-transform) | Roll up native amounts and review omissions | `transform` · default | [![iati-transform on crates.io](https://img.shields.io/crates/v/iati-transform)](https://crates.io/crates/iati-transform) [![iati-transform downloads](https://img.shields.io/crates/d/iati-transform)](https://crates.io/crates/iati-transform) [![iati-transform docs.rs](https://img.shields.io/docsrs/iati-transform)](https://docs.rs/iati-transform/) |
| [iati-fx](crates/iati-fx) | Value flows with historical rates | `fx`, `imf` | Unreleased |
| [iati-schema](crates/iati-schema) | Read full activity and organisation trees | `schema`, `legacy`, `validation`, `full-json` | Unreleased |
| [iati-codelists](crates/iati-codelists) | Resolve codes, labels and vocabularies | `codelists` | Unreleased |
| [iati-json](crates/iati-json) | Read JSON and query the Datastore | `json`, `full-json`, `datastore` | Unreleased |
| [iati-bulk](crates/iati-bulk) | Verify archives and sync publications | `bulk` | Unreleased |
| [iati-validator](crates/iati-validator) | Inspect official reports and apply policies | `validator`, `validator-http`, `validator-submit` | Unreleased |
| [iati-arrow](crates/iati-arrow) | Export transactions, fields and quality tables | `arrow`, `parquet`, `analytics`, `quality` | Unreleased |
<!-- /iati:catalog -->

The `serde` feature adds model derives. The `finance` feature combines `schema`, `xml`, `transform` and `fx`. Version 2.03 is the default. The full reader supports 2.01 and 2.02 with `legacy`. The financial reader has separate runtime options. Preserve the source bytes when you need an audit trail. XML writing is outside the current scope.

## How much memory does it use?

The following measurements used local release builds on an Apple M6. The [projection benchmark](scripts/memory.py) generated one transaction per record. The [full-model benchmark](scripts/schema_memory.py) used two per small record. Times are five-run medians and memory is process peak RSS. The workloads exercise different fields and sizes.

| Local release workload | Elapsed | Peak resident memory |
| --- | ---: | ---: |
| Stream 100,000 financial records | 86.413 ms | 2.30 MiB |
| Strict full reader, 100,000 small records | 1.511 s | 2.55 MiB |
| Read one large record with 100,000 transactions | 129.841 ms | 190.84 MiB |

Collecting the financial records used 166.30 MiB. Streaming helps most when many records are individually small. Size limits, concurrent requests, cached reports and anything the caller retains still matter.

These local measurements used Rust 1.100.1 and a warm filesystem cache. They exclude live network latency. In the [repeated archive comparison](docs/verification-maintainer.md#archive-replay) the two readers agreed on financial fields for **11,180,229 transactions** in files both accepted. Their acceptance criteria differ. Check the [coverage matrix](docs/coverage.md) when selecting a reader.

## Standards and development

- [Standards sources](standards/README.md) · [Schema paths](crates/iati-schema/schema-paths.tsv) · [Codelist coverage](crates/iati-codelists/COVERAGE.md) · [Local rules](crates/iati-schema/RULES.md)
- [Migration](docs/migration.md) · [Financial checks](docs/verification.md) · [Schema verification](docs/verification-next.md) · [Validation and analytics](docs/verification-validator.md)
- [Current verification](docs/verification-owner.md) · [Release readiness](docs/release-readiness.md) · [Maintainer controls](docs/maintainers.md) · [Upstream monitoring](docs/upstream-watch.md)
- [Release history](CHANGELOG.md) · [Third-party notices](docs/legal/THIRD-PARTY-NOTICES.md) · [Contributor FAQ](docs/legal/CLA-FAQ.md) · [Report a security issue](.github/SECURITY.md)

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
