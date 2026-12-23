# iati-schema

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-schema on crates.io](https://img.shields.io/crates/v/iati-schema)](https://crates.io/crates/iati-schema) [![iati-schema downloads](https://img.shields.io/crates/d/iati-schema)](https://crates.io/crates/iati-schema) [![iati-schema docs.rs](https://img.shields.io/docsrs/iati-schema)](https://docs.rs/iati-schema/)
<!-- /iati:badges -->

**Read full typed activity and organisation records, including transactions, budgets, results, repeated fields and multilingual narratives.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-schema = "0.3.0"
```

Start with 2.03 XML. Add `legacy`, `json` and `validation` independently.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_schema = { package = "iati-schema", path = "../iati-crates/crates/iati-schema" }
```
<!-- /iati:dependency -->

</details>

## Choose a version and a record boundary

Use `parse_fragment` for an isolated record with an explicit version. Use `visit` for a strict scan. Version 2.03 is the default. Enable `legacy` for 2.01 and 2.02. Use `inspect` to review rejected positions where the XML still supplies a safe record boundary. Structural checks and business rules answer different questions.

Run the complete activity and organisation example from the workspace root.

```sh
cargo run --locked -p iati-crates --features finance,validation,full-json --example full
```

The full example reads nested results and organisation budgets. Keep the original XML when byte-level audit or source preservation matters.

## Inspect transactions in a 2.03 file

Save a full IATI 2.03 activity publication as `activities.xml` in the application directory before running this example.

<!-- iati:example -->
```rust,no_run
use iati_schema as schema;
use std::{fs::File, io::BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = BufReader::new(File::open("activities.xml")?);
    let root = schema::parse(input, Default::default())?;
    let doc = schema::v203::Activities::get(&root).ok_or("expected 2.03 activities")?;
    for activity in doc.iati_activity() {
        for tx in activity.transaction() {
            println!("{}", tx.transaction_type().attr_code().as_str());
        }
    }
    Ok(())
}
```
<!-- /iati:example -->

This example retains the whole document. Use `visit` for large files.

## Typed records

This crate reads the complete declared XML field trees for IATI activity and organisation files. It exposes immutable typed views over owned records. The default feature set supports 2.03. The `legacy` feature adds independent 2.01 and 2.02 models. The only default dependency is `quick-xml`.

## Read a transaction or budget

The wrapper version selects a schema. To read one standalone transaction, activity budget, activity or organisation, supply its version explicitly.

```rust
use iati_schema::{Limits, Version, parse_fragment, v203};
let source = br#"<transaction ref="d1">
  <transaction-type code="3"/>
  <transaction-date iso-date="2025-01-04"/>
  <value currency="GBP" value-date="2024-12-31">-12.300</value>
</transaction>"#;
let node = parse_fragment(&source[..], Version::V203, Limits::default())?;
let tx = v203::Transaction::get(&node).unwrap();
assert_eq!(tx.transaction_type().attr_code().as_str(), "3");
assert_eq!(tx.transaction_date().attr_iso_date().as_str(), "2025-01-04");
assert_eq!(tx.value().attr_value_date().as_str(), "2024-12-31");
assert_eq!(tx.value().text().as_str(), "-12.300");
# Ok::<(), iati_schema::Error>(())
```

## Stream records

`visit` sends the wrapper attributes and each owned top-level child to the callback. Store or discard each node. The returned header records clean completion. Commit a file only after successful EOF and source integrity checks. Roll back a staged import if the visitor fails. In-memory `parse` collects the entire document.

```rust
use iati_schema::{visit, Limits, v203};
let input = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),"/tests/data/v203-iati-activities.xml"));
let mut disbursement_candidates = Vec::new();
let header = visit(&input[..], Limits::default(), |_, node| {
    if let Some(activity) = v203::Activity::get(&node) {
        for tx in activity.transaction() {
            if tx.transaction_type().attr_code().as_str() == "3" {
                disbursement_candidates.push(tx.value().text().as_str().to_owned());
            }
        }
        for budget in activity.budget() {
            let _dates = (budget.period_start(), budget.period_end());
        }
    }
    Ok(())
})?;
assert_eq!(header.records, 1);
# Ok::<(), iati_schema::Error>(())
```

The example fixture exercises structure and all available fields. Its placeholder strings are deliberately independent of codelists. Use `v203::Organisation::get` on organisation records and `v203::Activities::get` or `v203::Organisations::get` on collected wrappers. For a multi-version importer, dispatch using `Node::rule().map(|r| r.version)`. A foreign extension has no standard rule. A failed type match never converts between versions.

## Field semantics

- The [inventory](https://github.com/codywallace/iati-crates/blob/main/crates/iati-schema/schema-paths.tsv) contains every element path, attribute path, lexical type, occurrence range and wildcard slot. Identically named fields in different contexts remain separate. Children use the XML name in snake case. Attributes use `attr_`. Text uses `text()`. Required singleton children are typed views, optional fields are `Option` and repeatable children yield source-order iterators.
- The read-only `Node` owns decoded content. `Lexical<T>` retains decimal precision, currency and code strings, XML dates, offsets and timestamps. Numeric money never travels through floating point. Boolean and signed int attributes have checked primitive accessors. Typed dates and decimal strings may still exceed another library's representable range. Make conversion to financial types explicitly fallible.
- `organisation-identifier` defaults to XSD `anyType` in these schemas. Its text accessor returns `None` for complex content. Read the original subtree via `node()`. No resolved currency or inherited language is written into absent source attributes.
- The reader handles required fields, cardinality, ordering, referenced types, base-type extensions, attributes, namespaces and common scalar lexical checks. Foreign elements and attributes are preserved at the declared wildcard locations. `Node::content()` retains mixed extension content, and names expose the resolved namespace and original qualified name. Comments, processing instructions and indentation in element-only content are outside the model. Byte-level reproduction and XML writing are outside this package.
- The input profiles cover XML 1.0 UTF-8, the `utf8` spelling, explicitly declared ISO-8859-1 and UTF-16 in either byte order with a BOM. The UTF-16 adapter rejects incomplete code units, unpaired surrogates and conflicting declarations. For this input, offsets and byte limits refer to the transcoded UTF-8 stream. DTDs are rejected. Defaults cap depth at 96, tokens at 4 MiB, record bytes at 64 MiB, text at 2 MiB per element, attributes at 2,048 per element, and nodes at 1.5 million per record. The decoded byte budget is separate from process memory. Set limits according to the source and workload.
- This implements an IATI-specific grammar. It does not implement every XML Schema constraint, arbitrary extension schemas, complete URI semantics, dynamic `xsi:type` resolution, external business registries or historical publication policy. Validate independently before publication. The model makes no claim about 1.x, registry records or direct Datastore responses.

## Full JSON and validation

Enable `json` for `json::encode` and `decode`, with `encode_array`, `decode_array`, `visit_array`, `encode_map` and `decode_map`. The format `iati-tree/1` stores a version, optional inherited wrapper language, and a root. Each root has an expanded name, ordered attributes and ordered text or child parts. Amounts and dates are strings. Source keys are arbitrary nonblank occurrence IDs. Duplicate keys are errors. The full input must fit the record byte limit for the collecting decoders. `visit_array` borrows the input and decodes one bounded record at a time. Serde JSON nesting limits also apply.

The decoder also budgets the intermediate JSON tree during deserialization. Its estimated allocation limit is twice `Limits::decoded_bytes` (256 MiB by default). Dense objects can hit this limit before the byte ceiling. Actual peak process memory depends on allocation and document shape. For large batches prefer `visit_array` or streamed XML.

Use `json::datastore` for an extracted, structured `iati_json` payload. Supply the publication version when the service omits it. Child arrays are restored to schema order. The service representation cannot recover interleaving, original attribute order or omitted fields. Unknown grouped children, non-string amounts, conflicting versions and ambiguous objects fail. Keep the original payload for audit. Use iati-json for the Solr envelope and optional HTTP.

`Node::walk` borrows inherited language and currency without changing the original attributes. Detached records carry the wrapper language. `offset()` is available on XML nodes. Source byte positions are outside the JSON contract. Text and attribute normalization follow XML decoding.

Enable `validation` for `validation::Validator`. Set a civil `as_of` day to make time checks reproducible. `check` returns paths, preorder occurrence numbers, offsets, layer, severity, rule IDs, counts and capped diagnostics. `Validator::visit` stops before delivering a rejected record in strict mode. Permissive mode delivers each structurally valid record with its report. Both modes stop on structural errors. Strict rejects errors. Require `fully_checked()` separately if unresolved memberships or dates should block import. A successful financial eligibility check still requires the fallible projection and rate lookup.

See [the standard rule inventory](https://github.com/codywallace/iati-crates/blob/main/crates/iati-schema/RULES.md) and [pins](https://github.com/codywallace/iati-crates/blob/main/crates/iati-schema/rules-lock.json). The evaluator implements local equivalents of the standard cases. It uses exact decimal shares, civil days, 365-day budget limits and the versioned codelists. Registry exceptions, remote identifier existence, arbitrary XPath programs and publication certification are outside this evaluator. An external provider can resolve non-IATI vocabularies.

Schema paths and rule identities are adapted from the [IATI Standard](https://iatistandard.org/), copyright Development Initiatives on behalf of the IATI Secretariat, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## Reproduction

Use the local checkouts of [IATI/IATI-Schemas](https://github.com/IATI/IATI-Schemas) identified in [schema-lock.json](https://github.com/codywallace/iati-crates/blob/main/crates/iati-schema/schema-lock.json). Each input schema is SHA-256 pinned. Input files come from the activity, organisation, common and XML namespace schemas. Their [upstream terms](https://github.com/IATI/IATI-Schemas/blob/b4ead00528d3785b336d9847928274c207704deb/LICENSE) remain applicable. The generated examples contain synthetic values.

From this directory, use Python 3.12+ with `lxml` for the comparison and Rust 1.95 or newer. The generated modules are checked in. Cargo builds need neither Python nor the schema checkouts.

```sh
cargo test --locked
cargo test --locked --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
python3 tools/generate.py "$XSD201" "$XSD202" "$XSD203"
python3 tools/compare.py "$XSD201" "$XSD202" "$XSD203"
```

The last command runs the six positive and 42 negative controls. To compare the real sources, supply the original ledger folder of XML files, the ZIP and its verified mirror inventory. The default archive size ceiling is 1 MiB per document. The optional detailed pass compares decoded field content, namespaces and child order through an independent lxml traversal.

```sh
python3 tools/compare.py "$XSD201" "$XSD202" "$XSD203" \
    --ledger "$SAMPLE_DIR" --archive "$ZIP_PATH" \
    --inventory "$LEGACY_INVENTORY" --compare-all
```

## Inspect a partially invalid publication

`inspect` is an explicit alternative to the strict `visit`. Each direct record produces `Inspected::Record` or `Inspected::Rejected` with a one-based ordinal. A rejection includes the first structural diagnostic and an identifier only when a single direct scalar is available. Wrapper extensions are separate. A successful inspection certifies a complete scan. Check `Inspection::rejected` before deciding whether to import. Invalid XML, namespaces, wrapper grammar, decoding failures, callback failures and resource limits remain fatal. Never commit earlier callbacks after an error. Keep the original bytes for investigation. The `inspect_xml` example emits one Y or N per occurrence followed by accepted and rejected counts.

---

[Schema paths by version](https://github.com/codywallace/iati-crates/blob/main/crates/iati-schema/schema-paths.tsv) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

`v203::Organisation::country_budgets_for` selects exact-period, country-specific headers with their positions. `effective_status` defaults only missing status to indicative. Use `attr_status` to see the original. [Organisation walkthrough](https://github.com/codywallace/iati-crates/blob/main/docs/organisation-budgets.md).

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
