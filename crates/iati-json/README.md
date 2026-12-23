# iati-json

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-json on crates.io](https://img.shields.io/crates/v/iati-json)](https://crates.io/crates/iati-json) [![iati-json downloads](https://img.shields.io/crates/d/iati-json)](https://crates.io/crates/iati-json) [![iati-json docs.rs](https://img.shields.io/docsrs/iati-json)](https://docs.rs/iati-json/)
<!-- /iati:badges -->

**Decode financial JSON, preserve full typed trees and page through hosted Datastore results.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-json = "0.3.0"
```

The default reader works offline. Add `full` for complete trees or `http` for the Datastore pager.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_json = { package = "iati-json", path = "../iati-crates/crates/iati-json" }
```
<!-- /iati:dependency -->

</details>

## Read an array

The v1 financial projection uses explicit shapes, date strings, transaction code strings and exact monetary strings.

<!-- iati:example -->
```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use iati_json::{Shape, collect};
    let array = r#"[{"iati_identifier":"A","transactions":[]}]"#;
    let rows = collect(array, Shape::Array)?;
    assert_eq!(rows[0].iati_identifier, "A");
    Ok(())
}
```
<!-- /iati:example -->

Select `Object`, `Array` or `ByIdentifier`. Use `visit` to process one activity at a time. Repeated IDs are retained in arrays. Map keys must be unique and agree with embedded IDs. Map limits default to 100,000 keys and 16 MiB of key text. Each activity must fit in memory. The visitor checks the transaction count before decoding each additional entry. The default is 250,000 per activity. Limit individual fields or total input bytes upstream for untrusted sources. Treat callbacks as provisional until the reader confirms clean EOF.

`financial_json` exports only the identifier, default currency, transaction reference, code, dates, amount and currency. Missing or null optional values become `None`. An absent transaction array means no transactions. Checked totals reject missing value dates under the default policy. `legacy` reads a model snapshot using the earlier Serde representation with exact string amounts. Numeric amounts and conflicting type codes fail validation. Preserve the original XML or use model Serde if additional fields matter.

`datastore::projected` accepts an extracted nested `iati_json` value with one-element child arrays and `text()`. The only additional top-level fields accepted are `@version` (2.03) and `@generated-datetime`. This adapter deliberately rejects flattened responses and bulk index envelopes.

## Datastore

The offline `gateway::Progress` decoder checks the service envelope, exact totals, start offsets, row counts, ascending source keys and nested activity identity. Enable `http` for `gateway::Pager` and `full` to expose `full::datastore` and the versioned iati-schema JSON APIs.

```rust,no_run
# #[cfg(feature="http")]
# async fn page(key:&str) -> Result<(),iati_json::gateway::Error> {
use iati_json::gateway::{Collection, Pager, Record};
let mut pages = Pager::new(key, Collection::Activity, "*:*", Some("budget_value:[* TO *]"), 2)?;
let count = pages.next_page(|page| {
    for row in &page.rows {
        if let Record::Activity { iati_json } = &row.record {
            let _activities = iati_json::datastore::projected(iati_json)
                .map_err(|_| iati_json::gateway::Error::Rejected)?;
        }
    }
    Ok(page.rows.len())
}).await?;
# Ok(()) }
```

The subscription header is sensitive. The client fixes the HTTPS origin, disables redirects, caps response bodies at 16 MiB and times requests out after 45 seconds. Transient failures get at most two retries. Long or unparseable Retry-After values return control to the caller. Progress advances only after the callback succeeds. Stage database writes atomically. Offset pagination cannot guarantee snapshot consistency during an upstream edit that preserves the count.

The [gateway](https://reference.iatistandard.org/en/iati-tools-and-resources/api-gateway/) exposes structured activity records. Transaction and budget endpoints return selected search-index fields. Keep these projections separate. Their JSON numbers retain the returned token, which may already have lost source precision. Use nested activity values or XML for financial calculations.

## Document provenance

The hosted pager requests optional `document_id`, `document_hash` and `dataset_version` metadata for the parent activity on every collection. Older offline pages without these fields remain readable. `Row::id` is the paging identity. Transaction and budget hits carry parent-level evidence only. `next_page_async` lets a caller await enrichment or an atomic sink before checkpoint advancement. A failed callback or cancelled future leaves the pre-page progress intact. Queries never initiate Validator requests here.

## Match the decoder to the data

For financial data, select the shape that represents your single activity, array or map. Use unique keys for repeated identifiers. Use `iati-tree/1` for the full model. Keep transaction, budget and activity searches separate. When reading a nested Datastore record, supply its version to the full decoder.

Run the decoder and service-page tests with all features enabled from the workspace root.

```sh
cargo test --locked -p iati-json --all-features
```

The ordinary tests use offline inputs. The three service fixtures contain synthetic values generated by the workspace’s `scripts/gateway_fixtures.py`. A Datastore hit represents an indexed record. Page through the source and retain publication identity before joining evidence.

## Select an interchange format

| Input | Preserve |
| --- | --- |
| Single financial activity, array or identifier map | Exact money strings, transaction order and explicit shape |
| Full tree in `iati-tree/1` | Qualified names, ordered children, wrapper context and unique occurrence keys |
| Indexed Datastore row | Paging ID, publication fields, explicit version and the selected projection |

An identifier-keyed map can lose duplicate activities before parsing begins. Prefer an ordered array when identifiers repeat.

## Hosted data boundaries

Named identifier, value, date and type children require objects in one-element arrays. Keep `text()` and attributes as named fields. The projection ignores unrelated extensions and rejects competing flat transaction fields. The pager checks parent identity and comparable XML versions before delivery. If only one assertion is present it is preserved. If both are missing no version is invented. Legacy retrieval and 2.03 financial projection are separate. Flat transaction and budget rows alone do not prove an XML occurrence.

---

[Search and pagination](https://github.com/codywallace/iati-crates/blob/main/docs/validation.md#search-and-page) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
