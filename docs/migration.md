# Migration guide

This page covers the move from 0.1 to 0.2 first, then [from 0.2 to 0.3](#moving-from-02-to-03).

## Moving to the AGPL-only 0.2.0 candidate

Before upgrading, review [licensing](legal/LICENSING.md) and [source and attribution requirements](legal/THIRD-PARTY-NOTICES.md). The eligible 0.2.0 project code uses `AGPL-3.0-only`. Earlier snapshots retain their original grants. If you require separate proprietary rights, arrange a private discussion with Cody Wallace personally before relying on such terms. New outside contributions require privately countersigned [CLA 1.0](legal/CLA.md).

Use [country budget headers](organisation-budgets.md) for organisation allocations. Do not combine them with breakdowns or activity transactions. `Session::refresh` is explicit and budgeted. Store the original report snapshot and digest separately before refreshing. The [monitor](upstream-watch.md) proposes metadata only.

The eleven library packages were released together as 0.2.0. For the changes that 0.3.0 makes, see [moving from 0.2 to 0.3](#moving-from-02-to-03). The 0.1 releases of `iati-types`, `iati-transform` and `iati-xml` use an older API. No 0.1 patch release is bundled. The toolchain floor tested here is Rust 1.95. Use one source and one version of `iati-types` across the dependency graph.

**Recompute any 0.1 fixed-currency or incomplete native reports from the original transactions.** The old fixed path treated foreign amounts at parity. A missing currency could silently remove a transaction from the old native totals. The old totals alone cannot reveal which original amounts were affected.

## Changes for callers

| 0.1 usage | 0.2 replacement |
| --- | --- |
| Mix registry and path packages | Use the [local facade dependency](../README.md) or point all specialists at this checkout. Confirm one model identity with `cargo tree -d`. |
| Pass a wrapper to the singular parser | `xml::parse_activity` takes one fragment. `xml::parse_activities` collects a fragment or wrapper. `xml::open` and `xml::activities` stream one record at a time. |
| Depend on a partial document producing a vector | Propagate every item error, stage writes, and wait for clean EOF. For mixed corpora inspect `xml::records` and match `Record`. |
| Construct models with struct literals | Start with `Activity::new`, `Money::new` and `Transaction::new`. Supply `details` if using struct literals. Use `currency.parse::<CurrencyCode>()?` and `as_str()`. |
| Read only the convenience activity dates | Consult `activity.details.dates` for typed planned and actual dates and offsets. Actual dates take precedence in convenience fields. |
| Use `ByTypeAndCurrency` or `ByYearTypeAndCurrency` | The two `aggregate_by_*` functions take `FxCurrency::Native` and return `Result<Report>`. Look up native amounts with `total_for` and `year_total` or iterate `rows()`. |
| Combine multiple activity reports | Use `Totals::for_activities` or merge unfinished accumulators. Narrowing native partial sums before merging can lose cancellations. |
| Request `FxCurrency::Fixed` | Use `transform::disbursements_in` with a validated historical `Snapshot`. For arbitrary groupings use `Totals::new().in_currency(&target, &rates)`. Enable `fx` and `transform`. |
| Store a Rust model snapshot | Use `iati_json::legacy` for supported 0.1 Serde fixtures with exact string amounts. Numeric money, conflicting codes and impossible date offsets are rejected. For new financial interchange select an explicit v1 shape. Preserve original files for additional fields. |
| Ignore missing amounts or currencies | Strict calculations return errors. To inspect partial results call `collect_issues` and check `coverage()`, `uncovered` and `require_complete()` before publication. |

## Valuation choices

The default workflow groups signed native flows by transaction type and resolved currency. A currency on the value wins. Only an absent currency inherits the activity default. Hints never supply a missing currency. Use `Transaction::set_code` for input tokens. Direct parsing of `TxType` rejects ambiguous spellings such as `03` or `+3`. Unknown types retain their source token in the financial projection and count as unclassifiable in checked reporting.

An explicit monthly snapshot values each selected flow using its `value-date`. The transaction date governs the reporting year, quarter, month or fiscal year. An absent value date fails XML ingestion. For manually supplied or legacy model values, `Policy::AllowTransactionDate` makes a repair visible. There is no silent lookback. Signed cross-rates use exact rational arithmetic, half-even rounding to 28 places per flow, integer summation and final half-even display rounding. Record the valuation identity alongside the original dataset digest. Access both native and converted groups using `Report::amount_at`. In the compatibility API prefer `FxTable::insert` for checked rates. `convert_activity` materialises a changed clone and makes inherited planning currencies explicit before changing its default.

Keep code 3 disbursements separate from code 4 expenditures. A zero net is a legitimate result. `disbursements_in` returns `NoMatches` for an empty selection. The [reference workflow](../crates/iati-crates/tests/references.rs) demonstrates the difference.

## Moving from the financial workspace to the full model

Existing default features, financial JSON v1, native reports and the v1 Parquet layout are unchanged. The following additions are opt-in.

| Need | Migration |
| --- | --- |
| Full fields and repeated children | Enable `schema` and call `schema::visit` or `schema::parse`. Match the version-specific `v203`, `v202` or `v201` view. `legacy` enables the last two. `xml::Options::legacy` still controls the lightweight reader. |
| Checked finance | Enable `finance`. Pass one activity node to `xml::from_schema` or `from_schema_with`. Handle projection errors before pricing. Keep the full node for unsupported financial fields and the original spelling of identifiers. |
| Code lookups | Enable `codelists`. Use typed `Code` when the list is known and `Context` when a vocabulary selects the list. Keep the source code alongside the label. Select the matching codelist version with `codelists::Version::parse(version.as_str())`. |
| Publication checks | Enable `validation`. Supply a civil as-of date. Review `Report::accepts`, `fully_checked` and per-layer diagnostics separately. An unresolved external membership needs a local provider or manual review. |
| Full JSON | Enable `full-json` and use `json::full` with `iati-tree/1`. An older projection cannot restore omitted children. Re-ingest from the publication. Use unique occurrence keys for maps. |
| Online access | Enable `datastore` for `gateway::Pager`. Parse the nested activity string through `json::full::datastore` with an explicit version. Keep the three search collections distinct. A source document ID is the paging key. |
| Analysis | Keep the v1 valuation key. Enable `analytics` to add the v3 nodes, fields and money tables. Join by occurrence. Aggregate only selected kinds and use a semi-join or a reconciled allocation for repeated dimensions. |

Bulk root detection now recognises BOM-marked UTF-16. Regenerate mirror inventories from the archive when comparing structural coverage. In 0.2 the legacy financial profile still rejects UTF-16 at ingestion, and [0.3 reads it](#moving-from-02-to-03). Use the full reader and the checked bridge if you choose to expand an existing financial population. Record that policy change with the new report.

## Before release

The [0.2.0 release matrix](release-readiness.md) distinguishes published 0.1 artifacts from local candidates. The new [offline country example](../crates/iati-crates/examples/country.rs) illustrates the existing transaction-year and value-date choices. M15–M17 require no changes for callers of the M14 library APIs.

Review the [coverage matrix](coverage.md) and [verification record](verification.md), including input limits and third-party fixture terms. Run `bash scripts/dev.sh full`, which retains `scripts/check.sh`. The packaging test builds consumers from extracted archives with local patches for the unpublished dependencies. It cannot establish registry availability or reserve a package name. Publish dependencies before their consumers only once release approval has been given.


## Moving from the M11 checkout or the standalone Validator candidate

Existing default features, local `validation`, strict readers and valuation entry points remain available. The [validation guide](validation.md) covers optional capabilities and unresolved results.

| Earlier use | Current API |
| --- | --- |
| Datastore `gateway::Pager` with a synchronous receiver | Still supported. Use `next_page_async` for fallible asynchronous work before advancing. A `gateway::Page` literal now includes `wire_bytes`. |
| Constructing `gateway::Row` directly | Supply optional `document_id`, `document_hash` and `dataset_version`. Legacy JSON with no provenance fields decodes to absent values. Handle the new `gateway::Error::Unresolved` in exhaustive matches. |
| Constructing Bulk cache or outcome literals | Add optional `hash_excluding_generated_timestamp` on `Cache` and `registry_hash` on `Outcome`. Keep the original byte digests. An old audit without the service revision needs a matching full index before report enrichment. |
| Standalone blocking client | Await `Client::get` or use `Client::session` with `Reports`. Only a separate explicit `submit_xml` call under `submit` transmits XML. Custom synchronous providers still implement `Provider`. |
| Manually setting `Multiplicity::Unique` | Supply an ordered complete inventory. `Linked::for_source` and `Linked::at` check identity and ordinal. A lone query hit cannot prove uniqueness. |
| Interpreting a document verdict for each row | Choose `Scope::Activity`, `Organisation` or `Document`. The default review retains all records. Keep unresolved decisions separate or configure an explicit gate. |
| Reporting several findings against a transaction | Keep validation facts on the parent occurrence. Use a semi-join or pre-aggregate messages before joining one quality row to monetary facts. |

The standalone demo consumer is retained as an independent build control under `scripts`. Its transfer-only workspace, private package settings and live harness are outside released crate contents.

## Final pre-release corrections

- Exhaustive matches on `iati_validator::Status` must handle `AdvisoriesUnreported`. A zero critical/error/warning summary without advisory coverage leaves `Clean` unknown. Use the assessment’s scoped `decide` for attached evidence.
- Pass one named object per nested identifier, date, transaction type or value in Datastore arrays. Positional children and flat financial keys in the same projection fail. An explicit wrapper version and its hosted dataset version must agree before delivery. Keep the source revision separate from the standard version. Select a legacy decoder explicitly.
- Both XML readers check quoted attribute separation, declarations and namespace collisions before accepting a start event. Literal line breaks and tabs in attributes become spaces. Numeric references retain their character. Retain provisional output until successful completion and integrity checks.
- Replace `Row` struct literals with `occurrence.row(one_based_index)?` or `occurrence.rows()`. Use `parent()`, `transaction()` and `transaction_ordinal()`. Batches reject duplicate keys. Sort transaction streams by snapshot, dataset and numeric activity and transaction ordinals before writing Parquet.
- Re-export full tables as v3. Use the record key plus `field_id` as the money key. Join `node_id` to the owner and `field_id` to the amount leaf. Use `amount_path`, `kind`, `currency_source` and `year`. Keep stock, interest, arrears, forecasts, plans, budget headers and lines distinct. Require exact Decimal128(38,12) before export. Use [the inventory](monetary-paths.tsv) to review selection.
- Rebuild validation tables as v2. `Tables::new` records annotation with no filter. `Tables::with_policy` records a separate assessment at the requested threshold and scope. Require matching `gate_policy`, `unknown_disposition` and `gate_included` for selection. A kept unknown retains its decision. Recreate demonstration SQL tables for the new shape. Replaying a different snapshot requires a new destination.
- The financial scenario filenames remain stable. Public examples now use [invented inputs](../crates/iati-crates/tests/data/README.md). Never mix these rates with production data or compare their valuation IDs with older extracts.

## Moving from 0.2 to 0.3

All twelve packages carry 0.3.0: the eleven libraries and the new `iati-cli`. Use one version of every `iati-*` crate in a dependency graph, and confirm it with `cargo tree -d`. The default features of every library are unchanged and Rust 1.95 remains the floor. Totals computed by 0.2.0 from publications it accepted are unchanged.

**Converted amounts keep their value and change their identity.** `Snapshot::valuation_id` includes the `iati-fx` version, so 0.3.0 gives a different identity from 0.2.0 for the same snapshot, target and policy. The priced amounts are the same to all 28 places. A store that keys valuations on this identity will see every 0.3.0 row as a new valuation. Replace the earlier rows or keep them apart, because a total over both identities counts each flow twice.

| Change | Who is affected | What to do |
| --- | --- | --- |
| `iati_xml::Options` has the new field `recover`. | Code that builds `Options` with a struct literal naming every field | End the literal with `..Options::default()`. The default leaves the field off and keeps strict behaviour. |
| `iati_xml::Record` has the new variant `Omitted`. It is produced only when `recover` is set. | Code that matches `Record` exhaustively | Add an arm. Count the record and report `omitted.error`. |
| `iati_xml::Document` has the new fields `omitted_count` and `ended`. `complete` is false when a record was left out. | Code that destructures `Document`, or treats a clean end as completeness | Use `complete` to decide whether a document may be published. Use `ended` for a clean end alone. |
| UTF-16 input with a byte order mark is read, and so is a declaration that spells UTF-8 as `utf8`. 0.2.0 refused both as an unsupported encoding. | Pipelines that converted such files first or counted them as refused | Remove the conversion step if you wish. Other encodings, and UTF-16 without a mark, are still refused. |
| `ParseError::Unsupported` names what it found: `encoding ISO-8859-1`, or `version 1.05. This reader accepts IATI 2.03, and 2.01 and 2.02 with the legacy option`. | Code or tests that match the message | Match the variant. Treat the text as a message for people. |
| Extended, non-strict XML reading keeps a classification it cannot apply: a sector or recipient without a code, a percentage outside 0 to 100, a budget with a missing or reversed period. 0.2.0 returned an error for the publication. | Callers who set `extended: true` and relied on that error | Set `strict: true` to keep refusing, or check `code` and `percentage` before allocating. `iati_transform::shares::divide` leaves such a transaction whole and reports `Basis::Unresolved`. |
| `ParseError::At` has new display text. | Code or tests that match the message | Match on the fields `source_name`, `offset`, `path`, `id`, `ordinal` and `transaction`. |
| An unknown transaction type is shown in quotes: `unknown code "3 "` and `unsupported transaction type "3 "`. White space around a published code is now visible. | Code or tests that match the message | Match the error variant. Choose how such codes are read with `iati_transform::Codes`. |
| `iati_transform::Report` has the new public field `padded_codes`. | Code that builds or destructures a `Report` by naming every field | Obtain reports from `Totals`, and add `..` to a destructuring pattern. |
| `iati-bulk` requires `zip` 9.0.5 or later, which carries fixes that no release of `zip` 6 has. `iati_bulk::Error::Zip` holds the newer `zip::result::ZipError`. | Code that names the `zip` 6 error type, and builds that pin `zip` 6 | Update `zip` in your own manifest, or let Cargo resolve it. `zip` 9 needs Rust 1.89, below this workspace's floor of 1.95. |
| `iati-arrow` depends on `iati-transform`. | Builds that used `iati-arrow` alone | No code change. The added crate is small and has no network or engine dependency. |
| New tables and Parquet metadata from `iati_arrow::view`. | Nobody. The v1 transaction batch and relational v3 tables are unchanged. | Opt in when you want one flat row per transaction with shares. |
| Datasets written by a development build of the `iati` command before 0.3.0 used unversioned file names. The released command writes `iati-dataset/v2` and refuses the earlier layout with exit code 4. | Anyone who exported with a checkout build of the command | Export into a new directory. The [dataset guide](dataset.md#format-versions) explains the format and its versioning. |

Every crate now exports `VERSION`, and `iati_crates::versions()` lists the linked libraries, so derived data can record the code that produced it. The `iati_cli` library inside the `iati-cli` package serves the command and its tests. It makes no promise of stability. Build your own programs on `iati-crates`. `clap` and the Parquet writer stay out of library builds unless you enable them.
