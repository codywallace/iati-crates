# IATI Crates

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.2.0](https://img.shields.io/badge/source-0.2.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](./LICENSE)
[![No registry release](https://img.shields.io/badge/crates.io-unreleased-666666)](https://github.com/codywallace/iati-crates)
<!-- /iati:badges -->

**Stream, validate and analyse development and humanitarian finance data in Rust.** Use the [International Aid Transparency Initiative (IATI)](https://iatistandard.org/) standard to follow funding from a publisher’s XML file to a reproducible total, a Parquet dataset or a PostgreSQL database.

How much did development partners disburse in Zambia last year? A budget describes a plan. A disbursement records a transfer. Adding the two together inflates the total. So does counting a transaction once for every sector an activity supports. IATI Crates keeps those distinctions visible from the first record to the final table. You decide which flows count, how to convert them and what to do with incomplete evidence.

**Workspace 0.2.0 is unreleased.** The examples use this checkout. The CI badge follows `main`. Registry badges link to the three published 0.1 packages. If you used the 0.1 fixed-currency strategy or had transactions with unresolved currencies, [recalculate those totals from source](docs/migration.md).

[Quick start](#try-it-offline) · [Choose a crate](#choose-a-crate) · [Validation](#choose-which-records-count) · [Performance](#how-much-memory-does-it-use) · [Contributing](#contributing)

## Try it offline

From the repository root, run the synthetic multi-currency example with Rust 1.95 or newer. Once Cargo has fetched dependencies, the example needs only the included files.

```sh
cargo run --locked -p iati-crates --example totals -- crates/iati-crates/tests/data/wwf.xml
```

Three disbursements for `XM-DEMO-MULTI` give **CNY 350,070** and **GBP 800**. To answer “How much was disbursed in USD?”, supply the rate snapshot and target currency.

```sh
cargo run --locked -p iati-crates --features fx --example disbursements -- \
  crates/iati-crates/tests/data/wwf.xml crates/iati-crates/tests/data/rates.json USD
```

The [reference calculation](crates/iati-crates/tests/references.rs) gives **USD 51,014.00** under the fixture’s monthly policy. Each transaction’s `value-date` selects its rate. The transaction date determines the reporting period. The example uses invented monthly rates. Keep the snapshot and apply [display rounding](docs/migration.md#valuation-choices) only to the final total.

Try all three [synthetic scenarios](crates/iati-crates/tests/data/README.md) with `cargo test --locked -p iati-crates --features fx,validator --test references`. The tests reconcile the original and annotated signed amounts before display rounding. Run `python3 -B scripts/references.py` for an independent calculation with Python’s decimal arithmetic.

The following separately verified historical controls used private publisher and IMF inputs. The public tests use invented amounts with the same flow counts.

| Historical control | Code 3 disbursements | Net USD |
| --- | ---: | ---: |
| USAID Bolivia | 202 | 28,183,938.00 |
| WWF UK | 3 | 928,766.78 |
| Malaria Consortium | 182 | 459,429.00 |

These are controls for selected flows. The Malaria Consortium extract also contains 16 expenditures that stay outside the disbursement total.

### Use the library in your own project

For a Rust project beside this checkout, add the facade under the local name `iati`. Save the Rust example as `src/main.rs`, copy the synthetic fixture to `activities.xml` in your project root and run `cargo run`.

<!-- iati:dependency -->
```toml
[dependencies]
iati = { package = "iati-crates", path = "../iati-crates/crates/iati-crates" }
```
<!-- /iati:dependency -->

<!-- iati:example -->
```rust
use iati::{transform, xml};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for item in xml::open("activities.xml")? {
        let activity = item?;
        let totals = transform::native_totals(&activity)?;
        println!("{} {:?}", activity.iati_identifier, totals);
    }
    Ok(())
}
```
<!-- /iati:example -->

This prints provisional results as records arrive. For a database load, stage changes until the reader reaches a clean end of file and source integrity checks pass. A malformed closing tag can invalidate an otherwise productive run.

## Why Rust for IATI?

- **Keep the meaning of each field.** Typed models preserve repeated results, multilingual narratives, currencies and dates. Explicit errors let you handle a missing rate differently from a genuine zero.
- **Control memory and dependencies.** Rust’s ownership and borrowing rules let safe code process records without dangling references. Borrow the fields you need and drop each record as you move on. Select the financial projection for totals or the full model for nested records. Neither parsing nor arithmetic contacts an API.
- **Make analytical decisions reproducible.** Keep native amounts, the valuation policy, source revision and validation coverage alongside the result. In a country dashboard, select matching activities before joining money to repeated sectors or issues. See the [Polars, Arrow, Parquet and PostgreSQL examples](analytics/README.md).

For an aid information system, stream a publication into staging tables and reconcile it before updating a government dashboard. For research, keep an immutable source snapshot and compare reporting periods under the same currency policy. For ETL, use bounded Arrow batches and Parquet row groups to feed Polars or SQL. In-memory collection is convenient for revisiting a small dataset. A streaming reader releases each owned record when you drop it, so you can trade random access for lower peak memory.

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

### Build a country-level analysis

Run a [synthetic Zambia example](crates/iati-crates/examples/country.rs) offline.

```sh
cargo run --locked -p iati-crates --features finance --example country
```

The 2020 report includes GBP 100 priced at its December 2019 value date and a USD 20 reversal, giving **USD 111.31**. A USD 500 flow on a shared activity stays **pending allocation**. The example considers only activity-level matches. It counts an activity in full only for a single country with an absent or 100% share and no region or transaction-level geography. Repeated sectors leave the money unchanged. The earlier year's transfer and an expenditure stay outside the result. These figures illustrate a policy and make no estimate of actual aid to Zambia.


To investigate real disbursements for Zambia, query the Datastore with `activities().country("ZM")` or select matching publisher records in Bulk. Keep each activity’s source and occurrence. A country match alone does not establish that the entire amount belongs to Zambia. Decide how to handle regional or multi-country activities and report unallocated amounts separately.

Select signed disbursements (code 3) for the reporting period. Keep expenditure (code 4) and planned budgets separate. Check unresolved currencies and missing rates before presenting a converted total. The [query examples](docs/validation.md#search-and-page) show how to page through results.

### What did the organisation budget for Zambia in 2027?

Run the [organisation example](crates/iati-crates/examples/organisation_budgets.rs) on a [synthetic publication](crates/iati-crates/tests/data/zambia-2.03.xml).

```sh
cargo run --locked -p iati-crates --no-default-features --features schema --example organisation_budgets
```

**USD 250,000.00 committed** covers 1 January to 31 December 2027. The currency comes from the organisation. The 1 October 2026 value date serves a different purpose from the budget period. The two USD 75,000 lines describe part of the same budget. Adding them to the header would overstate it by USD 150,000.

Append `-- organisation.xml dataset-id immutable-revision` for local 2.03 XML. The command reports each matching header separately. It takes the identity you supply on trust. For a verified Bulk publication use [the streaming reader and occurrence keys](docs/organisation-budgets.md). An organisation publication has its own XML root. An activity’s participants and the reporting organisation index cannot answer this question.

### Work with full activities and organisations

Financial JSON supports single objects, arrays and identifier maps. Use `full-json` for ordered versioned trees and nested Datastore payloads. Use `schema::parse_fragment` for a single activity, transaction, budget or organisation with a known version. Use `schema::visit` to process a buffered document record by record. The [full example](crates/iati-crates/examples/full.rs) walks budgets, results and indicators, checks codes, round-trips JSON and values disbursements. Organisation budgets and expenditures stay separate from activity budgets, planned disbursements and actual flows. Merge unfinished accumulators before rounding multi-activity results. The `imf` feature adds optional historical exchange-rate acquisition.

```sh
cargo run --locked -p iati-crates --features finance,validation,full-json --example full
cargo run --locked -p iati-crates --features fx --example custom_provider
```

### Choose which records count

| Source | What you receive | When to use it |
| --- | --- | --- |
| [Datastore](crates/iati-crates/examples/datastore.rs) | The service’s indexed rows. A critically invalid activity can be absent while eligible siblings are present. | Search a country or identifier and page through matching records. |
| [Bulk Data Service](crates/iati-crates/examples/bulk_stream.rs) | Cached publication files, including records outside the index. Bodies can be missing or stale. | Reconcile source coverage or apply a policy to each original occurrence. |
| Local XML or JSON | The supplied input under the selected parser and limits. | Reproduce an analysis, test an import or process private files offline. |

**Validation and filtering are opt-in.** Run local checks with `validation`. Read existing reports with `validator` or request them with `validator-http`. A lookup for one activity can reuse a publication report. Inspect that activity’s issues separately from file messages and sibling findings. A page of results alone cannot establish that an identifier is unique in a publication. An uncertain match stays unresolved. By default both sources retain all returned records subject to parsing and caller constraints, with zero Validator requests. Report enrichment alone never filters. Financial eligibility remains independent. XML submission needs both `validator-submit` and a deliberate call.

In the [1,000-activity control](docs/verification-validator.md), annotation kept all 1,000 records. Activity-level `NoCritical` kept 985. The same policy at document scope kept zero. One report served the publication. See [identity, evidence and filtering](docs/validation.md) before applying thresholds.

```sh
cargo run --locked -p iati-crates --no-default-features --features bulk,validation,validator --example bulk_reports
cargo run --locked -p iati-validator --example with_validation
```

<details>
<summary>Fetch a publication or search the live Datastore</summary>

Use a fresh destination for the [Bulk example](crates/iati-crates/examples/bulk_stream.rs). The [Datastore example](crates/iati-crates/examples/datastore.rs) expects `IATI_DATASTORE_API_KEY` in its process environment. Keep credentials out of command arguments, logs and examples. An authorised maintainer can separately run `python3 -B scripts/datastore.py --live` as described in [service verification](docs/verification-next.md).

```sh
cargo run --locked -p iati-crates --features bulk,schema --example bulk_stream -- wwf-uk-cn target/wwf-new
cargo run --locked -p iati-crates --features full-json,datastore --example datastore
```

</details>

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
