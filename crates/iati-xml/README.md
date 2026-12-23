# iati-xml

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-xml on crates.io](https://img.shields.io/crates/v/iati-xml)](https://crates.io/crates/iati-xml) [![iati-xml downloads](https://img.shields.io/crates/d/iati-xml)](https://crates.io/crates/iati-xml) [![iati-xml docs.rs](https://img.shields.io/docsrs/iati-xml)](https://docs.rs/iati-xml/)
<!-- /iati:badges -->

**Stream the financial fields of IATI activities from an XML file without retaining every activity in memory.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-xml = "0.3.0"
```

The default reads financial fields. Enable `schema` for projection from complete typed records. Runtime options control strictness, legacy versions and planning details.

Upgrading from 0.1? Read the [migration guide](https://github.com/codywallace/iati-crates/blob/main/docs/migration.md) and recalculate affected totals from source.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_xml = { package = "iati-xml", path = "../iati-crates/crates/iati-xml" }
```
<!-- /iati:dependency -->

</details>

## Process a publication safely

Choose `open` for a path, `activities` for a reader and `parse_activity` for one activity fragment. A wrapper containing many activities belongs in the streaming reader or `parse_activities`. If you need nested results or organisation accounts, use `iati-schema` and project selected records with `from_schema`.

Stream the synthetic multi-currency fixture and inspect the native totals from the workspace root.

```sh
cargo run --locked -p iati-crates --example totals -- crates/iati-crates/tests/data/wwf.xml
```

Stage side effects until a clean end of file. Check the source digest before accepting a download. Set limits for the largest individual activity as well as the file.

## Read a file

Save a financial activity file as `activities.xml` in the application directory before running this example.

<!-- iati:example -->
```rust,no_run
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for row in iati_xml::open("activities.xml")? {
        println!("{}", row?.iati_identifier);
    }
    Ok(())
}
```
<!-- /iati:example -->

A financial projection cannot recover omitted fields later.

## Read from memory

Read IATI activities directly from a string, file or buffered reader. The default financial projection accepts a standalone fragment or a 2.03 wrapper. The singular API accepts a fragment only.

```rust
let xml = "<iati-activity><iati-identifier>M&amp;E</iati-identifier></iati-activity>";
let mut items = iati_xml::activities(xml.as_bytes());
let one = items.next().unwrap()?;
assert_eq!(one.iati_identifier, "M&E");
assert!(items.next().is_none());
assert!(items.document().complete);
# Ok::<(), iati_xml::ParseError>(())
```

Use `open` for a file, `activities` for a reader, `parse_activity` for one fragment, and `parse_activities` to collect into memory. `records` also distinguishes organisation records. Inputs must end cleanly. A consumer which stops early has seen only a prefix. Preserve the dataset ID, input digest, ordinal and `offset()` alongside each record if a downstream join needs occurrence identity. XML identifiers need not be globally unique in a mirror.

`Options::default()` caps nesting at 96, a token at 4 MiB, an activity at 64 MiB, field text at 2 MiB and transactions at 250,000 per activity. Memory depends on the largest activity. `strict` additionally requires a reporting organisation with a nonblank reference, resolvable transaction currencies and known type codes. In the extended projection it also requires resolvable planned amounts and a title and at least one indicator per result. Organisation records require a name narrative. An empty narrative is preserved and counted in `Document::unnamed_organisations` when no name has text. `as_of` supplies an optional reporting cut-off. `legacy` permits the shared 2.01/2.02 subset. `extended` adds separate financial plans, allocations and result summaries. Unsupported roots, DTDs, reference errors, duplicates in required financial fields and truncation are fatal. This reader does not perform full IATI schema validation.

With `extended` and without `strict`, a classification the reader cannot apply is kept as the publisher wrote it. A sector or recipient without a code keeps an empty code, a percentage outside 0 to 100 is kept, and a budget with a missing or reversed period is kept. Version 0.2.0 refused the whole publication in each case. `strict` still does. Check these values before you allocate by them, or use `iati_transform::shares`, which leaves such a transaction whole and says why.

An error names the source, byte offset and element path. It adds the record and transaction only when the fault lies inside one.

## Encodings

Input is UTF-8, or UTF-16 when it begins with a byte order mark. Both byte orders are read, and the declared encoding must agree with the bytes. A declaration may spell UTF-8 as `utf8`. UTF-16 without a mark, input that ends inside a character and every other encoding are refused with an error that names the encoding. Convert such a file to UTF-8 first, and keep the original bytes for the audit trail.

## Leave out a single record

One record that cannot be accepted refuses its whole document, because a total that silently lacks a record is worse than no total. When the rest of the publication is still wanted, set `Options::recover`. The reader then checks the remainder of that record for well-formed XML, yields `Record::Omitted` with the reason and reads on.

```rust
use iati_xml::{Options, Record};

let xml = r#"<iati-activities version="2.03">
  <iati-activity><iati-identifier>A</iati-identifier></iati-activity>
  <iati-activity><iati-identifier>B</iati-identifier>
    <transaction><transaction-type code="3"/><transaction-date iso-date="not a date"/>
      <value currency="USD" value-date="2020-01-01">10</value></transaction>
  </iati-activity>
  <iati-activity><iati-identifier>C</iati-identifier></iati-activity>
</iati-activities>"#;
let options = Options { recover: true, ..Options::default() };
let mut records = iati_xml::records(xml.as_bytes(), options);
let mut kept = Vec::new();
for record in &mut records {
    match record? {
        Record::Activity(activity) => kept.push(activity.iati_identifier.clone()),
        Record::Omitted(omitted) => {
            assert_eq!(omitted.ordinal, 2);
            assert_eq!(omitted.identifier.as_deref(), Some("B"));
        }
        Record::Organisation(_) => {}
    }
}
assert_eq!(kept, ["A", "C"]);
let document = records.document();
assert!(document.ended && !document.complete);
assert_eq!(document.omitted_count, 1);
# Ok::<(), iati_xml::ParseError>(())
```

`Document::complete` stays false whenever a record was left out, so a caller that publishes only complete documents keeps refusing. `Document::ended` says the input reached a clean end. Only a fault in what a record says can be passed over. A document that is not well formed, or that ends early, is still an error, because its record boundaries cannot be trusted. `with_options` and `open` pass over omitted records and count them. Use `records` to see each reason. The option is new in 0.3.0 and is off by default.

## Full activity inputs

The optional `schema` feature enables `from_schema(&node)` for an activity from iati-schema. It uses the same financial builder, preserving transaction order, signs and date offsets. Strict projection checks that transaction codes and currencies are usable. `from_schema_with` accepts `Options` for extended planning details, optional issue handling and reporting dates. Keep the original node when metadata, multilingual content, organisation accounts or values beyond the decimal range matter.

---

[Reader coverage and limits](https://github.com/codywallace/iati-crates/blob/main/docs/coverage.md) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
