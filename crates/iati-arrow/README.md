# iati-arrow

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-arrow on crates.io](https://img.shields.io/crates/v/iati-arrow)](https://crates.io/crates/iati-arrow) [![iati-arrow downloads](https://img.shields.io/crates/d/iati-arrow)](https://crates.io/crates/iati-arrow) [![iati-arrow docs.rs](https://img.shields.io/docsrs/iati-arrow)](https://docs.rs/iati-arrow/)
<!-- /iati:badges -->

**Move typed transactions, valuations and validation evidence into Arrow batches and Parquet files for Polars or SQL.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-arrow = "0.3.0"
```

Arrow is always available. Enable `parquet` for files, `full` for relational tables or `quality` for validation evidence.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_arrow = { package = "iati-arrow", path = "../iati-crates/crates/iati-arrow" }
```
<!-- /iati:dependency -->

</details>

## Convert a decimal exactly

Create borrowed rows from `Occurrence` and a transaction-grain Arrow batch from `batch`. A source key combines snapshot, dataset, activity ordinal and transaction ordinal. Ordinals start at one. The v1 profile uses UTF-8 identifiers, Date32 civil dates and Decimal128(38,12) native amounts. Export fails on unrepresentable amounts.

<!-- iati:example -->
```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let amount = iati_arrow::coefficient("1.123456789123".parse()?)?;
    assert_eq!(amount, 1_123_456_789_123);
    Ok(())
}
```
<!-- /iati:example -->

The optional `parquet` feature provides `write_parquet` for bounded row groups. Pricing selects type 3 only and writes 28-place decimal text, the target, snapshot digest, valuation identity, series, directions and original quote strings. USD and same-currency identity legs have no quote. The original flows stay intact. `allocate` accepts one ordered set of percentages summing to 100 and returns exact integer coefficients at scale 12, assigning the rounding residual to the last positive share. Apply independent allocation dimensions separately.

## Analyst tables

`view::Builder` turns activity occurrences into flat tables for SQL engines and dataframes: `activities`, `transactions`, `allocations`, `recipients`, `sectors` and, when priced, `valuations`. `view::Table` documents every column, key and schema identifier in code. The [dataset guide](https://github.com/codywallace/iati-crates/blob/main/docs/dataset.md) lists them. The share tables divide each transaction once under `iati_transform::shares`, so the parts of a transaction add up to its amount. Read the publication with `iati_xml::Options { extended: true, .. }` to include sectors and recipients.

Push occurrences in key order. Call `finish` whenever `buffered()` passes your batch size and write each set of batches with `view::Writer` under `parquet`. `push` refuses an activity that would take one batch past `view::BATCH_WEIGHT`, so a crafted record cannot exhaust memory, and a builder that is never drained is stopped before an Arrow text column overflows. When a question reads one table, `Builder::only(&[Table::Transactions])` builds just that table: the others stay empty and every check still runs. Every file names its `iati.schema`, `iati.table` and `iati.key` in the Parquet metadata, and the share tables add `iati.policy`. Amounts are Decimal128(38,12). An amount with more decimal places is rounded half to even and its published text is kept in `exact_amount`.

The module is new in 0.3.0.

## Full-model relational export

Enable `full` to call `relational::Source { snapshot, dataset, ordinal }.tables(&record, "en")` on one typed activity or organisation. The result includes three v3 batches. `nodes` retains schema paths, expanded element names, inherited languages, positions and parent IDs. `fields` retains attributes and text, source codes, resolved list names and labels. `money` retains each monetary occurrence once, with a unique `field_id`, `amount_path`, kind, currency source, applicable year, value date, reporting date or period and resolved currency. `parquet` enables `Tables::write_parquet`.

Join on snapshot, dataset, one-based record ordinal and node ID. Attribute and text positions have separate domains. Order the text rows and child nodes together by position to recover mixed content. The transaction ordinal connects actual flows to v1 valuation rows. Restrict by kind before summing. A budget line explains its parent, and a recipient budget may already be included in total budget. Filter repeated dimensions with existence checks, or allocate one complete partition using `allocate`. Unsupported Decimal128 scales or ranges cause an error.

Since 0.3.0, `relational::Writer` appends the tables of many records to three Parquet files in bounded row groups, and `Tables::schemas()` gives the three schemas without a record. The crate re-exports `arrow_array`, `arrow_schema` and, under `parquet`, `parquet`, so callers share one Arrow version.

## Quality tables

Enable `quality` for `quality::reports` and `quality::Tables::new`. Enable `parquet` to write five batches in order of documents, issues, contexts, records and local diagnostics. Document identity is the exact response SHA-256. Issue and context ordinals preserve repeated messages. Each record uses snapshot, dataset and one-based XML record ordinal. The record carries nullable evidence, attribution, scope, selection, retrieval and local validation state. Group links require exact occurrence attribution. Use a semi-join for issue predicates. Joining monetary facts directly to multiple findings multiplies amounts. Batches allow 65,536 rows, 16,384 reports, 32 MiB of distinct response bodies, 500,000 local diagnostics and 32 MiB per text column. Deduplicate repeated report bodies across batches.

## Preserve the grain of every table

Keep each financial row tied to its snapshot, dataset and occurrence. One activity can have many issues, sectors or locations. Select relevant occurrence keys first and use a semi-join when filtering transactions. Joining every diagnostic directly to every monetary row can multiply the total.

Run the batch and export tests with all features enabled from the workspace root.

```sh
cargo test --locked -p iati-arrow --all-features
```

Reconcile signed native amounts and transaction counts before and after filtering, then test that loading the same snapshot again leaves totals unchanged.

## Choose a table

| Question | Starting point |
| --- | --- |
| How much was disbursed? | Transaction rows with original currency, amount and valuation identity |
| How did the publisher describe each activity? | Nodes, fields and language-aware narratives |
| Which rows were excluded, and why? | Decisions linked to individual occurrences and findings |

A budget header and its lines can describe the same money. Select one level for an aggregate. Keep rejected or unresolved occurrences in the coverage report.

## Updating exports

Use `occurrence.rows()` or `occurrence.row(1)?`. The row owns its association with that parent. Batches reject duplicate keys. Feed `write_parquet` strictly increasing keys ordered by snapshot, dataset, activity ordinal and transaction ordinal, including across batches. Use a temporary destination and publish only after successful completion.

Relational v3 separates the amount field from its owner (`node_id`). Select the intended [monetary paths](https://github.com/codywallace/iati-crates/blob/main/docs/monetary-paths.tsv) before summing. Four loan fields can share a parent. A forecast has its own year and valuation date. Keep stock, repayments, projections and actual flows separate.

For validation v2 use `quality::Tables::with_policy(records, policy, unknown)` to populate `gate_policy`, `gate_decision`, `unknown_disposition` and `gate_included` at each declared scope. `new` leaves these null. Use explicit gate results for filtering. A kept unknown remains unknown.

---

[Polars and PostgreSQL examples](https://github.com/codywallace/iati-crates/blob/main/analytics/README.md) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

For the [organisation budget walkthrough](https://github.com/codywallace/iati-crates/blob/main/docs/organisation-budgets.md), join a line to its header via the parent node within the same snapshot, dataset and record ordinal. Never add the two grains.

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
