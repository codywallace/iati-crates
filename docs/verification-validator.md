# M12–M14 verification record

Local verification on 14 December 2026, Apple silicon macOS. This extends the [M0–M8](verification.md) and [M5 and M9–M11](verification-next.md) records. See the [API guide](validation.md), [coverage](coverage.md) and [migration notes](migration.md). The working tree began at `e6b4dce990fdc3711b101f931962ea00581bbe65` with the previous local work intact.

## Inputs and independent checks

- The new transfer ZIP had SHA-256 `5c316393110221f06e138e6e3598de076e0c46677521795afb0434b3c2b48363`. All 36 entries listed by its checksum file matched. Its isolated checks passed on both compilers with 16 default, 19 HTTP and 20 all-feature tests including doctests, plus the isolated private consumer.
- The original 15 public inputs and three further service source files passed the [18-file source lock](../standards/validator-sources.json). The [audit](../scripts/validator_audit.py) checked the existing operation, the stored fields and filters in all three Solr schemas and exact JSON field preservation. The public fixtures supplied 16 identifier groups, 253 errors, 16 advisories and 774 contexts. A projected summary remained distinct. The contradictory gateway template example yielded `ConflictingFlags` and `Indeterminate`.
- The [existing operation](https://developer.iatistandard.org/api-details#api=iati-validator-v2&operation=get-pub-get-report), [contract](https://cdn.iatistandard.org/prod-iati-website/documents/IATI_Validator_API_Contract.pdf), [GET handler](https://github.com/IATI/validator-services/blob/f985bef0488a7be1601684298b58d8ada3503528/pub-get-report/index.js), [query projection](https://github.com/IATI/validator-services/blob/f985bef0488a7be1601684298b58d8ada3503528/database/db.js) and [grouping and schema flags](https://github.com/IATI/js-validator-api/blob/9eb481d4d56e3196f1845e562941b91ffe9b2f67/services/rulesValidator.js) informed the parser. The [Datastore schemas](https://github.com/IATI/datastore-solr-configs/tree/4f1b0d6299adbd295edcbbfaf37bad7441f8dcac/configsets) support the five scalar fields and indexed country predicate. No fictional validation query parameter is used.
- The workspace lockfile retained its previous third-party resolutions. The public specialist uses workspace versions and licence files. Its offline parser has only Serde, serde_json and SHA-2 as direct dependencies. The private transfer workspace, its live helper and the API key are outside the package.

## Workspace results

| Rust | Default | No default features | All features | Packaged | Path and unpacked consumers |
| --- | ---: | ---: | ---: | ---: | --- |
| Stable 1.100.1 | 109 | 107 | 150 | 11 | Passed |
| Minimum 1.95.0 | 109 | 107 | 150 | 11 | Passed |

Numbers are passed tests per configuration, including doctests. The large XML boundary test was ignored by default. All features also omitted the opt-in IMF, Datastore and joint Validator checks. **All four were run separately and passed on each toolchain.** The [workspace gate](../scripts/check.sh) includes formatting, all-target Clippy and rustdoc with warnings denied, build, isolated crate feature checks, dependency boundaries and 14 facade feature combinations. The [package harness](../scripts/consumers.py) checks against local paths and freshly extracted packages, with local patches for unpublished siblings. An independent direct report consumer unified `serde_json` arbitrary precision and raw values. The full consumer verified 649 element views, 774 attributes, 224 scalar paths, 425 extension slots and 611 extension-attribute positions. Extracted all-feature tests passed. The viewer control replayed SQLite twice with 3 messages, 4 contexts, 3 flows and unchanged 13,000 cents, of which 8,000 were selected.

## Authenticated reads

The protected local gateway credential was passed to the compiled report test on stdin. Live checks were GET-only. No service body, header, source XML or credential was written into fixtures. Only aggregate results are recorded. The three published-report controls used the same Bulk index and XML revision as the Datastore where applicable.

| Publication | Bulk records | Published findings | Selected by record NoCritical | Datastore activity hits |
| --- | ---: | --- | ---: | ---: |
| WWF UK China | 5 | One non-critical error | 5 | 5 |
| Malaria Consortium 3F | 3 | One critical and two errors | 2 | 2 |
| ASIL organisation | 1 | No findings | 1 | Outside activity collection |

The [integrated check](../crates/iati-crates/tests/live_reports.rs) made three full document requests and reused them 12 times, plus one separate summary GET. Summary counts and the revision matched the full WWF response. A specific activity exposed the non-critical issue even without uniqueness proof. The two eligible siblings in the mixed publication had affirmative element flags. Its third record failed local structure, had an explicit negative element flag and a critical issue and was absent from the hosted hits. Document scope excluded all three. The organisation used organisation scope and a verified complete inventory. Independent summary GETs by name, service hash and public URL each returned the same WWF ID, revision and single error without details. A separate small mixed TRF check found one of three activities indexed. Both excluded identifiers had critical findings. This additional control compared identifiers and the Datastore/Validator revision only.

The [Datastore regression](../crates/iati-json/tests/gateway.rs) verified exact paging, bounded exhaustion, duplicate checks, nested parsing, activity, transaction and budget projections, empty and erroneous queries, and provenance on all three collections. Parent-level links were exercised with the integrated pager. Upstream [activity-level selection](https://iatistandard.org/documents/10739/IATI_Annual_Report_2022_EN.pdf#page=16) is distinct from complete validation. The [Datastore FAQ](https://docs.datastore.iatistandard.org/en/latest/faqs/) documents version constraints and update delay. Live agreement does not imply snapshot isolation or a completeness guarantee for a changing service.

In each integrated publication the raw SHA-1 differed from the service revision. The full index's `hash_excluding_generated_timestamp` matched the report and was independently recomputed for all three UTF-8 bodies following the [Bulk service algorithm](https://github.com/IATI/bulk-data-service/blob/a13e8f2ba907f2e4d79d39df9f3e2716a3f16bc5/src/utilities/misc.py). Files differing only in the omitted text can share a service revision. Use SHA-256 for exact-byte identity and trust the original index separately.

## Policy and failure cases

- The [1,000-activity control](../crates/iati-validator/tests/policy.rs) has 15 critical activities. Record `NoCritical` produced 985 included, 15 excluded and zero unresolved. Document `NoCritical` excluded 1,000. Annotation retained 1,000 with one provider lookup and 999 cache hits. Identifier-only hits remained unknown.
- Positive flags, errors, warnings, advisories, older reports, missing and duplicate IDs, suffixed duplicates, exact sibling matching, local and foreign kinds, version or revision changes, partial metadata, absent groups, inconsistent counts, custom rules, stale bodies, replay corruption and unavailable reports have offline controls. A missing advisory count cannot establish `Clean`. No lookup occurred on default Bulk or Datastore reads or when publication integrity failed.
- Local transport tests verified sensitive headers, fixed endpoints, no redirects, key reflection rejection, concurrent outstanding requests, retry budget, throttling and checkpoint rollback. Status controls include 204, both known 404 cases, unknown 404, 401, 403, 408, 429, 5xx, redirects and malformed or excessive input. XML submission was limited to constructing an unsent request and decoding canned grouped 400 and 422 errors. No live submission was made.

## Complete archive replay

The pinned [Bulk Data Service](https://bulk-data.iatistandard.org/) archive was the 04:26:17 UTC inventory of 14 December 2026 from the M11 run. ZIP SHA-256 `0356be13e31db50b9f74c752613c180a1b01e8543014fa8fc1b7908f4db50116` and full-index SHA-256 `99444ffe33d385faba59ae9f9b274146709ca125b5bf20bd1983880c0175eab9`. The new audit of 803,052,187 ZIP bytes reproduced every previous audit field and financial outcome. All 13,034 available bodies had service revision metadata. Of 13,830 registrations, 796 had no body and 138 cached bodies were stale. There were 369 available documents outside the three enabled schema versions.

The strict four-worker replay with local validation retained exactly 12,343 successes and 322 rejections across 12,665 supported publications. The status file was byte-identical to M11, SHA-256 `365f1ab5f32a7dc86080be03693e4e52153f02987ce9b11c168952ba6c1a054d`. No archive-wide report calls were made.

| Re-inspection of strict rejections | Result |
| --- | ---: |
| Complete inspections | 255 |
| Activity / organisation publications | 215 / 40 |
| 2.01 / 2.02 / 2.03 | 29 / 21 / 205 |
| Mixed good and bad records | 193 |
| Structurally accepted records | 12,424 |
| Explicitly rejected records | 879 |
| Fatal files without a usable complete scan | 67 |

The [differential](../scripts/inspect_archive.py) independently wrapped each of the 13,303 inspected occurrences under the original root and checked it with its corresponding official XSD in lxml 6.2.1 and libxml2 2.14.6. All decisions matched. Earlier callbacks from a fatal file contributed nothing. Unsupported wrappers, malformed XML and resource failures require retaining the source. This corpus result does not prove universal XSD equivalence.

## Financial and analytical regression

The projection versus full-model comparison produced 12,262 jointly accepted files, 81 structural-only, 203 projection-only and 119 joint rejections. All 284 entries in the [difference ledger](financial-structural-differences.json) matched semantically. There were zero financial and zero other field differences over 848,455 records and 11,180,229 transactions.

| Reference | Disbursements | Native totals | USD after enrichment |
| --- | ---: | --- | ---: |
| USAID Bolivia | 202 | USD 28,183,938 | 28,183,938.00 |
| WWF UK | 3 | CNY 993,769 and GBP 535,107 | 928,766.78 |
| Malaria Consortium | 182 | GBP 336,382 and NGN 8,545,360 | 459,429.00 |

The [direct regression](../crates/iati-crates/tests/references.rs) checked all 403 original transactions, unchanged unrounded valuation units and record retention, including 18 transaction-free USAID activities. The 16 non-disbursement Malaria rows stayed outside the selected total. Both source ZIPs, 48 projected activities, 140 transactions and the ledger controls passed. Both 1,401 cents cases and 3,006 working-scale integer cases passed, along with signed ties, cancellation, merging, missing rates and explicit repairs. All 189 pinned observations over 63 months matched independent consumers.

[Quality analytics](../analytics/quality.py) used Polars 2.2.0, psycopg 3.3.10 and a temporary PostgreSQL 16.2 cluster listening only on a private Unix socket. Six occurrences, five synthetic report bodies, eight issues, twelve contexts and thirteen local diagnostics exercised missing evidence and changed snapshots. The signed two-publisher control kept 201 transaction rows, 185 disbursements, four native buckets and both USD nets across joins and duplicate reloads. A deliberate error-linked semi-join retained three rows. An explicit zero-error predicate retained 198. Country and sector predicates preserved both full-model transaction rows. Changed records or missing contexts rolled back. Original v2 analytics still yielded 80 nodes, 96 fields and 10 monetary rows.

## Performance and memory

Local release observations with Rust 1.100.1, Python 3.12.16 and a warm filesystem cache. Timing depends on host load. The [benchmark](../scripts/validation_memory.py) records the median of five iterations and process peak resident memory. It does not measure live network latency.

| Work | Wall time or median | Peak RSS |
| --- | ---: | ---: |
| 1,000 parent hits, one local report | 1.512 ms | 12.53 MiB |
| 100,000 parent hits, same report | 13.266 ms | 12.56 MiB |
| Inspect 10,000 records | 165.838 ms | 2.56 MiB |
| Inspect 100,000 records | 1.622 s | 2.58 MiB |
| Strict reader, 100,000 small records | 1.552 s | 2.61 MiB |
| One record with 100,000 transactions | 142.350 ms | 190.78 MiB |
| Full ZIP integrity plus financial audit | 82.020 s | 110,656 KiB |
| Strict archive replay with local rules, four workers | 37.793 s | 330,272 KiB |
| Financial/full-model field comparison | 156.297 s | 266,736 KiB |

Each report iteration included inventory creation, one provider retrieval and parsing of 208,199 bytes, an index for 1,000 records, and threshold decisions with 15 critical and 985 warning groups. Longer runs repeated those parent hits. XML runs used one invalid record in every hundred. At the default record limit, the large structural test delivered one exact-boundary record and zero records in the over-node and over-byte controls. The separate financial reader streamed 100,000 records in 88.889 ms at 2.30 MiB, compared with 166.28 MiB when collected. Memory still scales with the largest individual record, configured in-flight requests, retained bodies, inventory and caller-held references. Per-record streaming does not bound the heap to the size of a wire document.

## Reproduction

Use the [standards setup](../standards/README.md) first. Run Python with assertions enabled and an offline Cargo cache after initial dependency fetches. Use fresh private output directories. The fixture manifest covers the prior standards and financial controls. The [new manifest](verification-validator.sha256) covers the synthetic report examples and public source pins.

```sh
RUSTUP_TOOLCHAIN=stable bash scripts/check.sh
RUSTUP_TOOLCHAIN=1.95.0 bash scripts/check.sh
python3 -B scripts/validator_audit.py target/validator-sources --fetch
python3 -B scripts/validator_audit.py target/validator-sources
python3 -B scripts/validator_viewer.py
python3 -B scripts/validation_memory.py
python3 -B scripts/schema_memory.py --limits
shasum -a 256 -c docs/verification-fixtures.sha256
shasum -a 256 -c docs/verification-validator.sha256
```

With `ZIP_PATH` set to the trusted archive, run the following from the repository root. The M11 [reproduction section](verification-next.md#reproduce-locally) lists additional ledger, source and full XSD controls. Compare like-for-like archive revisions.

```sh
D=target/review-validator
mkdir "$D"
IATI_INCLUDE_LEGACY=1 cargo run --locked --release -p iati-bulk --example mirror -- "$ZIP_PATH" "$D/inventory.json"
cargo run --locked --release -p iati-schema --features legacy,validation --example schema_replay -- "$ZIP_PATH" "$D/inventory.json" 4 "$D/status.json" 2026-12-14
cargo build --locked --release -p iati-schema --features legacy --example inspect_xml
python3 -B scripts/inspect_archive.py target/release/examples/inspect_xml "$ZIP_PATH" "$D/inventory.json" "$D/status.json" target/iati-sources
cargo run --locked --release -p iati-crates --features finance,legacy --example compare_finance -- "$ZIP_PATH" "$D/inventory.json" "$D/differences.json"
cargo test --locked --release -p iati-xml --test stream -- --ignored
```

A default-only inspector initially produced 205 complete inspections and 117 fatal files by disabling 2.01 and 2.02. The benchmark now builds with `legacy` and the differential checks all six versioned wrapper fixtures before processing the ZIP. The three-version results above supersede that diagnostic run.

The following commands require network access and the first two require a suitable subscription. The report test is tied to three published controls in the verified archive. A later revision or permission change may invalidate the comparison. The example never sends XML. See [analytics](../analytics/README.md#published-and-local-quality-data) for disposable relational checks.

```sh
python3 -B scripts/datastore.py --live
python3 -B scripts/validator_live.py --live "$ZIP_PATH"
cargo test --locked -p iati-fx --features imf --test imf -- --ignored
```

## Remaining boundaries

No live submission, full-archive Validator crawl, production database operation, registry upload, push or release was performed. The official samples do not establish all publishers' eligibility. Publisher-specific registration exceptions and effective-date histories of external vocabularies remain outside the local rule oracle. Missing bodies, incomplete evidence and malformed XML remain visible. The full hosted service can evolve independently of the pinned implementation. Remote CI and registry name availability remain unverified.
