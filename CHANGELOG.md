# Changelog

## Unreleased

Repository tooling and documentation only. No package has changed since 0.3.0.

- `python3 -B scripts/workspace.py refresh` records a new download total after a package joins [the registry list](.github/registry.toml). It used to refuse the changed list before it read the registry.
- [onboard.sh](scripts/onboard.sh) finds `curl` before it narrows the search path, so the public release can be timed on Windows. A download that leaves no file now stops the run with its address.
- The [benchmark report](docs/benchmarks.md) measures 0.3.0: the one-million-transaction comparison, the real snapshot with the released executable, and the first answer from the public release on Linux, macOS and Windows.

## 0.3.0 · 23 December 2026

Twelve packages at one version, published to crates.io together: the eleven libraries and the new `iati-cli`, which installs the `iati` command. The [migration guide](docs/migration.md#moving-from-02-to-03) lists every change that can affect a caller.

### The `iati` command

- Add [iati-cli](crates/iati-cli). `iati sample` writes synthetic publications, so the first question needs no download. `iati totals` answers from local XML by type, period and currency, divides payments once among recipients or sectors and prices them at value-date rates. `iati export` writes a [Parquet dataset](docs/dataset.md), and `iati verify` checks one against its manifest.
- Add `iati files`, `iati sql` and `iati rows`, so that no reader parses the manifest or guesses file names. `iati sql` writes DuckDB views over the listed files or a PostgreSQL load that runs in one transaction. `--totals` adds a question grouped exactly as `iati totals` groups it. [engines.py](scripts/engines.py) runs 288 generated questions on both engines against answers calculated from XML by separate code.
- Write the dataset as `iati-dataset/v2`. Files are immutable and named by a digest of their content. The manifest is replaced in one step and is the only list of current files. Files it stops listing are kept for `--retain`, one hour by default, so a reader pinned to the previous manifest can finish. The manifest records the version and build that wrote it. A run by another build, or with other settings, reads every publication again, including those refused before. `--rebuild` replaces a damaged file.
- A failed read or write ends the run and is never stored as a refusal. A run with other settings must name every publication or prune. A manifest is checked before any path in it is used. `--by` totals a code within its code list and counts each transaction once.
- Show white space around published codes. `"3 "` is kept as written, printed in quotes and counted. `--codes trimmed` reads it as `3`, and the count stays in the answer and the manifest.
- Add `--skip-invalid-records` to leave out a record that cannot be accepted where the default refuses its publication. Each omission is named and counted, the result is marked incomplete and the exit code is 3. A document that is not well formed or ends early is still refused whole.
- Build executables for Linux, macOS and Windows in [CI](.github/workflows/cli.yml), with archives, checksums, Python wheels and build provenance prepared by [dist.py](scripts/dist.py). The owner publishes them after verification. Those of 0.3.0 are attached to [the iati-cli release](https://github.com/codywallace/iati-crates/releases/tag/iati-cli-v0.3.0).

### Libraries

- `iati-xml` reads UTF-16 with a byte order mark, in both byte orders, as `iati-schema` already did. It also accepts a declaration that spells UTF-8 as `utf8`. Both readers report input that ends inside a character as invalid data, and every other encoding is refused by name.
- `iati-xml` adds `Options::recover`, `Record::Omitted` and the `Document` fields `omitted_count` and `ended` for opt-in recovery from single invalid records. Strict reading is unchanged and remains the default.
- `iati-transform` adds `Codes` for an explicit reading of codes with white space, with `Totals::codes` and `Report::padded_codes`. It adds `request` for one typed totals question that groups rows from XML and writes the same question as DuckDB or PostgreSQL SQL. It adds `shares` for one explicit allocation policy whose parts always add up to the payment, and `Report::count` for the transactions behind a group.
- `iati-arrow` adds `view` with documented `activities`, `transactions`, `allocations`, `recipients`, `sectors` and `valuations` tables keyed by source occurrence. Parquet files name their schema, table, key and share policy in metadata. `view::Builder::push` refuses an activity that would take one batch past `view::BATCH_WEIGHT`, so a crafted record cannot exhaust memory or overflow an Arrow text column. `view::Builder::only` builds a chosen subset of the tables.
- `iati-arrow` adds `relational::Writer` for many records in three bounded Parquet files, `Tables::schemas()` and re-exports of the Arrow and Parquet crates in use.
- Every crate exports `VERSION`, and `iati_crates::versions()` lists the linked libraries for provenance records.

### Changes to check before upgrading

- `iati_xml::Options`, `Record` and `Document` gain a field or variant, and `iati_transform::Report` gains the field `padded_codes`. Struct literals and exhaustive matches need a small change.
- `iati-xml` extended reading without `strict` now keeps a sector or recipient with no code, a percentage outside 0 to 100 and a budget with a missing or reversed period. Version 0.2.0 refused the publication. `strict` is unchanged.
- UTF-16 input that 0.2.0 refused is now read, and so is a file whose declaration says `encoding='utf8'`.
- `iati_xml::ParseError::At` displays as `file: byte N at path, record N (id), transaction N: cause`. It omits the record and transaction when the fault lies outside one. Unsupported encodings and versions are named, and an unknown transaction type is shown in quotes. The fields and variants are unchanged.
- Every valuation identity differs from the one 0.2.0 gave, because it includes the `iati-fx` version. Converted amounts are unchanged. Replace stored valuations or keep the two identities apart, so that no flow is counted twice.
- `iati-arrow` now depends on `iati-transform`.
- `iati-bulk` requires `zip` 9.0.5 or later in place of 6. No release of 6 carries the fixes for four published advisories against that archive reader: GHSA-m665-v7pm-7grj, GHSA-9hj8-73fh-9963, GHSA-q7v9-x93c-xqv3 and GHSA-8hxf-qr8p-62x4. `iati_bulk::Error::Zip` therefore carries the newer error type, and an entry whose name cannot be decoded refuses the archive. Reading a real 15,167-member archive gave the same audit, byte for byte, under both versions.
- A dataset written by a development build of the command before this release is refused. Export it into a new directory.

### Analytics, benchmarks and documentation

- Add [dataset.py](analytics/dataset.py) and [dataset.sql](analytics/dataset.sql), which require identical counts and signed sums from DuckDB, Polars, PyArrow and PostgreSQL, and an offline [Data Commons mapping](docs/datacommons.md). Nothing is submitted to Data Commons.
- Add a [benchmark suite](benchmarks/README.md) with independently calculated answers, pinned comparators, a clean-environment [first-query timing](docs/benchmarks.md), a processor-time regression check and an agreement check on real publications.
- Add an experimental [embedded query engine](benchmarks/datafusion), built apart from the workspace, for the [architecture decision](docs/architecture.md). The exporter and external engines remain the primary design.
- Add the [adoption review](docs/adoption.md) with a prioritized follow-up list.
- The README generator renders the registry install block, a two-column crate table and one dated download total from [registry.toml](.github/registry.toml). `python3 -B scripts/workspace.py refresh` is the only command that reads the registry. A failed refresh keeps the previous dated total.
- The release tooling covers twelve packages. The rehearsal installs the packaged command and checks its first answer.

## 0.2.0 · 17 December 2026

Eleven library crates, published to crates.io together.

### Final candidate corrections

- Preserve incomplete advisory evidence. Reject ambiguous hosted transaction shapes, version contradictions and malformed XML namespace and attribute syntax.
- Bind exported transactions to checked parent ordinals. Relational v3 covers all standard monetary elements. Validation v2 records scoped policy decisions. Demonstration SQL loaders reject duplicate and partial replays atomically.
- Replace publisher and IMF test inputs with reproducible synthetic scenarios. Preserve historical calculations separately. Include [third-party notices](docs/legal/THIRD-PARTY-NOTICES.md) with every package.
- Adopt [AGPL-3.0-only](LICENSE) for eligible project software across eleven crates. Preserve prior grants, data attribution and third-party terms. [Cody Wallace personally offers separate proprietary terms](docs/legal/LICENSING.md). Require privately countersigned [CLA 1.0](docs/legal/CLA.md) for new outside contributions. Contributors retain copyright. Hosted checks still require deployment.
- Add exact-period organisation budgets, native-currency reconciliation, an explicit report refresh, a private tracker comparison and a [daily upstream review workflow](docs/upstream-watch.md). Retain the original report and source identity across refreshes through pinned snapshots.

The 0.2 development series changes financial behaviour. **Recalculate affected 0.1 totals from source** if the old fixed strategy relabelled currencies at parity or unresolved currencies were skipped. See the [migration guide](docs/migration.md) for compatibility and recalculation steps.

| Area | What changes for callers |
| --- | --- |
| `iati-crates` | One entry point for the specialists. Default features cover offline financial XML and native totals. |
| `iati-types`, `iati-xml`, `iati-transform` | Checked monetary inputs, streaming limits and signed totals with explicit handling of unresolved amounts. |
| `iati-fx` | Value disbursements using dated observations and explicit policy. Keep conversion provenance. |
| `iati-schema`, `iati-codelists` | Read full activities and organisations, inspect transactions and budgets, and resolve versioned codes with documented limits. |
| `iati-json`, `iati-bulk` | Decode financial and full JSON, query indexed records or work from verified publication files. |
| `iati-validator` | Inspect official reports and choose whether to annotate or filter at record or document scope. |
| `iati-arrow` | Export financial, structural and quality tables for analytical workflows. |

The [developer workflow](.github/CONTRIBUTING.md) adds local repository, formatting, test and documentation checks. The [owner rules](docs/maintainers.md) are proposals awaiting activation.

## Published 0.1 packages

The latest verified 0.1 releases are [iati-types 0.1.1](https://crates.io/crates/iati-types/0.1.1), [iati-transform 0.1.1](https://crates.io/crates/iati-transform/0.1.1) and [iati-xml 0.1.0](https://crates.io/crates/iati-xml/0.1.0). Use the corresponding downloaded source when investigating an old result.

See [published tags](https://github.com/codywallace/iati-crates/tags) for package-specific release history. A workspace version can be newer than the latest registry release.
