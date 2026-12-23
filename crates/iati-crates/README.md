# iati-crates

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-crates on crates.io](https://img.shields.io/crates/v/iati-crates)](https://crates.io/crates/iati-crates) [![iati-crates downloads](https://img.shields.io/crates/d/iati-crates)](https://crates.io/crates/iati-crates) [![iati-crates docs.rs](https://img.shields.io/docsrs/iati-crates)](https://docs.rs/iati-crates/)
<!-- /iati:badges -->

**Read an IATI file and calculate native totals, then add full records, validation, historical FX or analytical exports as needed.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-crates = "0.3.0"
```

Defaults enable `xml` and `transform`. Use `default-features = false` for shared types alone. The examples below use the standard Rust name `iati_crates`.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_crates = { package = "iati-crates", path = "../iati-crates/crates/iati-crates" }
```
<!-- /iati:dependency -->

</details>

## Resolve a transaction currency

A value can inherit the activity currency. An explicit currency takes precedence. This works even with defaults disabled.

<!-- iati:example -->
```rust
use iati_crates::{Activity, Money, decimal};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut activity = Activity::new("DEMO-1");
    activity.default_currency = Some("GBP".parse()?);
    let mut value = Money::new(decimal("-20.00")?);
    let default = activity.default_currency.as_ref();
    assert_eq!(value.effective_currency(default)?.as_str(), "GBP");
    value.currency = Some("USD".parse()?);
    assert_eq!(value.effective_currency(default)?.as_str(), "USD");
    Ok(())
}
```
<!-- /iati:example -->

## Calculate a native total

Use the defaults for XML and aggregation. The `serde` feature enables model serialisation. Enable `fx` for valuation, `imf` for IMF acquisition or `json` for financial JSON. Add `arrow` and `parquet` as needed. The remaining snippets are crate doctests. Lines prefixed with `# ` supply rustdoc setup.

```rust
# #[cfg(all(feature = "xml", feature = "transform"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use iati_crates::{transform, xml};
    let xml = "<iati-activity><iati-identifier>A</iati-identifier></iati-activity>";
    let a = xml::parse_activity(xml)?;
    assert_eq!(transform::native_totals(&a)?.coverage().seen, 0);
    Ok(())
}
# #[cfg(not(all(feature = "xml", feature = "transform")))]
# fn main() {}
```

The example `totals` reads a file incrementally and computes separate native currency buckets. The `fx` feature adds historical conversion through a local rate snapshot. No network runtime or analytics engine is enabled by default.

## Start with a financial question

Run the native totals example with the default features from the workspace root.

```sh
cargo run --locked -p iati-crates --example totals -- crates/iati-crates/tests/data/wwf.xml
```

Expect CNY 350,070 and GBP 800. With the pinned monthly snapshot, the [value-date example](https://github.com/codywallace/iati-crates/blob/main/crates/iati-crates/examples/disbursements.rs) gives USD 51,014.00. For a country breakdown, run `cargo run --locked -p iati-crates --features finance --example country`.

The [fixture notes](https://github.com/codywallace/iati-crates/blob/main/crates/iati-crates/tests/data/README.md) explain the synthetic transactions and rates. The AGPL covers the project code. Retain the separate attribution when reusing data.

## Read an organisation budget

Enable `schema` alone for 2.03. Run `cargo run --no-default-features --features schema --example organisation_budgets` in this source package. The included example selects calendar-year Zambia headers and prints the reported USD 250,000.00 once. Add `-- organisation.xml dataset-id revision` to supply private XML and its immutable identity. The example stages just the matches through end of file. Use `schema::visit` and `schema::v203::Organisation::get` with `country_budgets_for` for other periods. Keep budget lines, annual totals and actual expenditure distinct. See [Bulk and relational processing](https://github.com/codywallace/iati-crates/blob/main/docs/organisation-budgets.md).

## Choose a full-model workflow

| Feature | API |
|---|---|
| `schema` | `schema::parse`, `parse_fragment`, `visit` and `schema::v203` |
| `legacy` | Explicit schema versions 2.01 and 2.02 |
| `codelists` | Typed codes, multilingual labels and vocabulary-aware mappings |
| `full-json` | `json::full` for versioned interchange and nested activity values |
| `datastore` | `gateway::Pager` for read-only authenticated queries |
| `validation` | `validation::Validator` and layered reports |
| `finance` | `xml::from_schema`, totals and historical valuation |
| `analytics` | Full-model relational Arrow and Parquet batches |

```rust
# #[cfg(all(feature="finance",feature="codelists"))] {
use iati_crates::{schema, xml, codelists::{List, Version}};
let data = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/tests/data/full-activity.xml"));
let root = schema::parse(&data[..], Default::default())?;
let doc = schema::v203::Activities::get(&root).unwrap();
for activity in doc.iati_activity() {
    let finance = xml::from_schema(activity.node())?;
    for tx in activity.transaction() {
        let raw = tx.transaction_type().attr_code().as_str();
        let label = List::TransactionType.label(Version::V203, raw, "en");
        println!("{} {}", finance.iati_identifier, label.unwrap_or(raw));
    }
}
# }
# Ok::<(), Box<dyn std::error::Error>>(())
```

Run `cargo run --locked -p iati-crates --example full --features finance,validation,full-json` for a complete offline activity, net USD valuation and a separate organisation. Other examples include `custom_provider`, `datastore`, `bulk_stream` and `relational`. Their required features are listed in Cargo.toml.

## Query and annotate

Use `datastore` for the hosted index and `bulk,schema` for verified publication bytes. Both retain the selected input independently of local rules and report policies. `validation` enables local diagnostics. `validator` adds offline reports, `validator-http` adds asynchronous GETs and `validator-submit` enables explicit XML submission. `quality` adds offline validation tables to `analytics`.

```rust,no_run
# #[cfg(all(feature="datastore",feature="validator-http"))]
async fn inspect(key: &str, identifier: &str) -> Result<(), Box<dyn std::error::Error>> {
    use iati_crates::{Datastore, validator::{Client, Detail, LookupBudget}};
    let iati = Datastore::new(key);
    // Use iati.activity(identifier).fetch().await? to skip report lookup.
    let mut reports = Client::new(key)?.session(Detail::Full, LookupBudget::default());
    let page = iati.activity(identifier).with_validation(&mut reports).fetch().await?;
    for hit in page.rows {
        let activity = hit.validation()?;
        println!("{:?} {:?}", activity.attribution(), activity.summary());
        for finding in activity.issues() {
            println!("{} {}", finding.category, finding.issue.id);
        }
    }
    Ok(())
}
# fn main() {}
```

An identifier query can match several occurrences. `fetch` limits collection to 1,000 source hits and 64 MiB across pages. For larger results use `pager()?.next_page(Ok).await?` repeatedly. Attach a complete source inventory with `inventory(&scan)` and opt into `validation_policy(Scope::Activity, Policy::NoCritical)`. A page alone only permits identifier-level display. Unresolved decisions remain visible by default. `unknown(Unknown::Abort)` rejects a page before advancing the checkpoint. The source total, exclusions and unresolved counts are separate.

Use `Publication::new(&outcome, &mut file)` for one verified Bulk publication, optionally followed by `inspection()`. `inventory()` builds an offline index. `with_validation(&mut reports).await?` checks the source and prepares a second streaming pass. Visit with `Review::default()` for annotation only. A rejected row remains a diagnostic even when the policy would include it. Commit staged effects only after EOF, hash verification and review of the inspection counts.

Run `bulk_reports` with `bulk,validation,validator` for a complete offline activity and organisation. `datastore_reports` with `datastore,validator-http` reads a shared Gateway key from standard input. `quality` with the feature of the same name writes Parquet controls to a new directory.

---

[Examples and features](https://github.com/codywallace/iati-crates/blob/main/README.md) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
