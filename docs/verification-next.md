# IATI Crates verification · M5 and M9–M11

Local runs finished on 14 December 2026 in New York. Service timestamps below use UTC. The workspace builds from the corrected, uncommitted M0–M8 checkout at `e6b4dce990fdc3711b101f931962ea00581bbe65`. The [earlier record](verification.md) remains the baseline. The [coverage matrix](coverage.md), [standards reproduction guide](../standards/README.md) and [fixture hashes](verification-fixtures.sha256) accompany this record.

## Integration and package checks

The new ZIP SHA-256 was `2957d872c6518f06f4f9c8b3450ea30139b4ee38bc7515fda81e59c6eb271210`. Its 50 manifest entries passed SHA-256 verification before and after the review. The standalone package harness passed on both compilers. The new specialist crates share workspace versions and ship their own sources, generated assets, documentation and licence files. No private transfer workspace is a build dependency.

| Rust | Default | No defaults | All features | Packaged crates | Downstream and extracted tests |
| --- | ---: | ---: | ---: | ---: | --- |
| 1.100.1 stable | 80 | 78 | 108 | 10 | Passed |
| 1.95.0 minimum | 80 | 78 | 108 | 10 | Passed |
| Previous M0–M8 on each | 57 | 55 | 73 | 8 | Passed |

Counts include doctests. One large test is ignored in the default and minimal builds. The all-feature run also excludes two live tests. All three passed separately on stable. [The gate](../scripts/check.sh) covers rustfmt, all-target Clippy and rustdoc with warnings denied, locked builds, individual packages in three modes, dependency identity, offline dependency checks and seven individual facade profiles. The [consumer harness](../scripts/consumers.py) verifies archive contents, builds independent local and unpacked applications including quick-xml encoding coexistence, and runs the all-feature suite from the ten extracted archives. Local patches resolve unpublished siblings. Registry publication, name availability and remote CI were not tested.

A repeat run exposed a Cargo test binary retaining a previous temporary `CARGO_MANIFEST_DIR`. We verified the old path in the binary. Packaging, downstream compilation and unpacked tests now use a fresh build directory for each run. [Generated consumer tests](../scripts/accessors.py) compile and exercise 649 element views, 774 attribute accessors, 224 scalar paths and 1,036 extension positions using six XSD-valid all-field inputs. These tests run against both the working tree and the archive contents.

```sh
RUSTUP_TOOLCHAIN=stable bash scripts/check.sh
RUSTUP_TOOLCHAIN=1.95.0 bash scripts/check.sh
cargo test --release --locked -p iati-xml --test stream -- --ignored
cargo test --locked -p iati-fx --features imf --test imf -- --ignored
python3 -B scripts/datastore.py --live
shasum -a 256 -c docs/verification-fixtures.sha256
```

## M5 · Datastore

The [gateway](https://reference.iatistandard.org/en/iati-tools-and-resources/api-gateway/) and [Datastore API](https://docs.datastore.iatistandard.org/en/latest/api/) were checked against authenticated responses. `iati-json` parses offline by default. The `http` feature adds a fixed HTTPS endpoint per collection. The key is a sensitive request header, redirects are disabled and the integration runner keeps credentials out of command arguments and Cargo. The runner suppresses all live test output except a fixed result message. Its only local credential input is a literal assignment in an ignored `.env` or the process environment.

| Collection | Observed and tested |
| --- | --- |
| Activity | A Solr document has its own source ID and a string-valued `iati_json` with child arrays, attributes and `text()`. A filtered live example included 103 transactions and one budget. We compared nested transaction counts with both projections and exercised the full budget decoder. |
| Transaction | Independent source IDs and selected transaction-specific arrays, including indexed value, currency, dates and type where present. |
| Budget | Independent source IDs and budget-specific arrays, including value, currency, type and periods where present. A broader response also contained 24 transaction values. Their positions cannot establish budget relationships. |

For each collection the integrated Rust test compared start 0 and 1 at one row per page to a two-row control using `id asc`, an exact count, a nonempty field filter and selected fields. It queried one source ID with a larger page size, then exhausted a closed two-ID filter in two pages and checked every row against the control. It also confirmed an empty result and HTTP 400 on an invalid query. Malformed pages, inexact totals, short or partial results, drift, wrong offsets, duplicate or descending IDs, callback failure, oversize responses, timeouts, redirects, 401/403, throttling and transient failures are covered offline. Progress advances only after acceptance. A live offset query over a changing index has no snapshot guarantee if edits preserve the count. Use verified bulk bytes for reproducible whole-population reporting.

[The fixture script](../scripts/gateway_fixtures.py) regenerates the three [offline fixtures](../crates/iati-json/tests/data) using substituted values, including distinct source IDs sharing an activity identifier. No raw authenticated payload is needed. Indexed numbers preserve the returned token. The search index can have lower precision than the publisher. Use original XML or nested lexical values for valuation. No Datastore organisation collection is claimed.

## M9 · XML and the complete available archive

| Verified ZIP | Index time on 14 December | ZIP bytes | Expanded bytes | Stale cached |
| --- | --- | ---: | ---: | ---: |
| Earlier pinned | 02:22:37 | 803,060,711 | 13,080,733,959 | 155 |
| Fresh download | 04:26:17 | 803,052,187 | 13,080,735,603 | 138 |

- Pinned ZIP SHA-256 `2596ce938d6737672f9fafe2d03de41b60b5137b15131a504e5aa599fd0db9d8`. Index `a24b6e0c8c0c0323e91a10cf00826bcf8d6f56dad6ab8f9085720b5eb6241590`.
- Fresh ZIP SHA-256 `0356be13e31db50b9f74c752613c180a1b01e8543014fa8fc1b7908f4db50116`. Index `99444ffe33d385faba59ae9f9b274146709ca125b5bf20bd1983880c0175eab9`.

Each [Bulk Data Service](https://bulk-data.iatistandard.org/) archive contained 15,132 members, 13,830 registrations, 13,034 verified cached files and 796 unavailable registrations. The sets of cached member names agreed. Forty-five bodies changed. The [archive evidence](verification-archive.json) includes their before and after digests by hashed member name and the aggregate diagnostic counts. No unexpected member remained. All financial outcome tuples and all structural outcomes matched across snapshots. The 796 registrations have no body to test. Of the available files, 364 declared 1.x and five had absent or blank versions. Their bytes were checked and they remain outside the typed 2.x models.

The supplied comparison classified another 53 files as unknown encoding. Independent decoding found 53 valid UTF-16BE 2.03 documents with 246 activities and zero transactions. The inventory now recognises both BOM orders. The full reader transcodes incrementally and rejects broken units, unpaired surrogates and conflicting declarations. All original 12,612 decisions were preserved.

| Version | Selected | Accepted | Rejected | Activities | Organisations | Transactions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.01 | 221 | 192 | 29 | 10,146 | 30 | 160,679 |
| 2.02 | 1,013 | 988 | 25 | 69,037 | 299 | 2,236,108 |
| 2.03 | 11,431 | 11,163 | 268 | 771,035 | 1,404 | 8,823,463 |
| **Total** | **12,665** | **12,343** | **322** | **850,218** | **1,733** | **11,220,250** |

Accepted files contained 2,595,996 activity budgets, 416,977 planned disbursements, 756,028 results, 45,843 organisation budgets and 1,038 expenditure records. Each is an occurrence count.

| Independent differential | Both accepted | Both rejected | Different decisions |
| --- | ---: | ---: | ---: |
| Up to 1 MiB | 10,725 | 277 | 0 |
| Larger than 1 MiB | 1,618 | 45 | 0 |

Python 3.12.16, lxml 6.2.1 and libxml2 2.14.6 compared the pinned XSDs to the Rust reader. Of the 322 rejections, ten were malformed and 312 schema-invalid. One reader limit also corresponded to malformed XML in libxml2. A foreign-qualified standard root was rejected. Independent content traversal compared names, attributes, namespaces, values, mixed content and order for all 10,725 smaller accepted documents and 25 supported ledger files. Large documents were checked for XSD decisions by hashed member key. Only the financial projection received all-field parity checks at every size. The expanded structural result SHA-256 was `365f1ab5f32a7dc86080be03693e4e52153f02987ce9b11c168952ba6c1a054d` on both ZIPs. The large XSD result SHA-256 was `eb7a934c1c0cd4e10795b3ca6d626c4a7c70ffd4d7bfdbe1960ad5839570ced3`.

## M10 · Standards, validation and interchange

Clean downloads and cached rebuilds matched all [source pins](../standards/sources.json), [schema paths](../crates/iati-schema/schema-paths.tsv), [codelist coverage](../crates/iati-codelists/COVERAGE.md), generated tables, fixtures and [standard rule IDs](../crates/iati-schema/RULES.md). Six positive and 42 negative full-reader XSD controls passed. The earlier financial controls passed six positive and eight negative cases per release. The two new full-model examples are independently XSD-valid.

| Version | Index pages / data tables | Rows | Label strings | Included description strings | Official mapping conditions and paths |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.01 | 70 / 69 | 5,640 | 5,412 | 341 | 81 |
| 2.02 | 71 / 70 | 5,643 | 5,421 | 347 | 98 |
| 2.03 | 71 / 70 | 5,645 | 5,425 | 351 | 124 |

Every row was checked against the upstream XML and exercised through Rust lookup, including exact reverse matches where labels exist. Missing labels remain absent. English and French are present. Two duplicated FileFormat codes are preserved. The versioned [official inventory](https://reference.iatistandard.org/en/iati-standard/203/codelists/) includes the historical [Vocabulary page](https://reference.iatistandard.org/en/iati-standard/203/codelists/vocabulary/). Non-core data use the shared pinned snapshot. Replicated descriptions are omitted under the [source terms](https://github.com/IATI/IATI-Guidance/blob/main/en/license.rst). External and publisher vocabularies need an authority-specific provider. The financial compatibility set contains all 176 current table entries and additional historical currency codes.

The [JS differential](../scripts/rules.py) compared 59 structurally eligible upstream files, two local publications and 27 version-specific controls for reporting references, identifiers, shares, periods, future dates and currencies. All 446 comparisons agreed, with 130 distinct rule-ID occurrences after combining batches per file. The test uses pinned prefix data and an empty external organisation-ID set. It compares IDs, leaving exact message counts, live registry exceptions and service certification unverified. Local checks use civil dates and exact percentage sums, which may differ from time-sensitive or rounded JavaScript calculations.

With a civil as-of date of 2026-12-14, the fresh archive yielded 851,951 structurally accepted records. Of those, 134,649 had at least one local error and 453,495 had at least one unresolved check. The sets overlap. The evaluator counted 1,666,942 errors in 7,222,200 findings including warnings and unresolved checks. These are local diagnostics across three layers. They do not imply a publication verdict.

All six generated documents round-tripped through `iati-tree/1`. Tests covered one object, arrays, occurrence maps, streaming delivery, nested service data, ambiguous and duplicate properties, prefix and namespace conflicts, unknown codes, numeric amounts, invalid calendar values, limits and rejected tails. The JSON decoder budgets intermediate storage before tree validation. Grouped service records lose some source ordering, and JSON has no original XML byte positions. Preserve source bytes when fidelity matters.

## M11 · Financial and analytical parity

The lightweight reader's legacy-enabled strict audit still accepted 12,465 files, 860,627 activities, 11,360,188 transactions and 1,768 organisations on each ZIP. There were 569 unsupported or failed files, with 63 empty organisation names retained among accepted records. The new schema bridge feeds the original projection builder without serialising XML or fetching rates. A differential caught 389 metadata mismatches involving wrapper language. Preserving inheritance on detached records resolved them.

| Outcome for the 12,665 supported-version files | Files | First reason where different |
| --- | ---: | --- |
| Both accepted | 12,262 | 848,455 activity projections and 11,180,229 transactions compared, zero financial or other field differences |
| Financial only | 203 | 132 missing required fields, 57 content or order errors, 14 lexical errors |
| Structural only | 81 | 56 encodings including the 53 UTF-16 files, 11 currency, six transaction type, six missing code, two date |
| Both rejected | 119 | No accepted output from either profile |

[The discrepancy file](financial-structural-differences.json) identifies all 284 differences by SHA-256 of the exact member path, with a category and structural path where applicable. The [comparison program](../crates/iati-crates/examples/compare_finance.rs) checks original activity order and fields on jointly accepted activity files and compares file decisions for both standards. The run took 167.018 s at 276,320 KiB peak. Apply one explicit input policy before comparing totals.

| Reference | Code 3 disbursements | Native nets | USD |
| --- | ---: | --- | ---: |
| USAID Bolivia | 202 | USD 28,183,938.00 | 28,183,938.00 |
| WWF UK | 3 | CNY 993,769 and GBP 535,107 | 928,766.78 |
| Malaria Consortium | 182 | GBP 336,382 and NGN 8,545,360 | 459,429.00 |

The [source checks](../scripts/references.py) matched all 403 extracted rows on both archives, including 16 excluded Malaria expenditures. The checked bridge reproduced the reference results with synthetic mandatory publication metadata supplied around the financial extracts. All 4,407 integer-oracle cases passed along with signed ties, cancellation, merge order, large values, explicit repairs and the exclusion of exactly CNY 382,219 when January 2016 CNY was missing. The [IMF ER](https://data.imf.org/Datasets/ER) live test passed. Independent consumers compared all 189 observations over 63 months. Currency-to-area history is caller policy.

The original 26-file ledger retained the 20 activity files at 2.03 with 346 activities, 3,355 transactions, 1,180 dates, 1,875 providers, 2,532 receivers, 1,700 budgets, four plans, 336 results and 2,346 allocations. Four 2.02 files and one organisation file completed the 25 supported inputs. The 1.x file remained explicitly unsupported. The extracted nested financial check covered 48 activities and 140 transactions. The public bulk example verified and streamed five records with 184 transactions.

The [full example](../crates/iati-crates/examples/full.rs) yielded USD 111.31 from GBP 100 and USD −20. Pricing used the December 2019 value date and reporting used January 2020. The [custom provider](../crates/iati-crates/examples/custom_provider.rs) returned USD −125 at its example contract rate. No planning or organisation amount entered a flow total.

[Polars and PostgreSQL](../analytics/README.md) were exercised using Polars 2.2.0, psycopg 3.3.10 and a disposable PostgreSQL 16.2 instance. The v1 export replayed 201 native rows and 185 valuations in four currency/type buckets, including independent decimal recalculation and two conflict rollbacks. The v2 export replayed 80 nodes, 96 fields and ten monetary occurrences. Eager and lazy dataframes, type labels, French text, date separation, a 60/40 split and a sector existence filter agreed. Repeated loads stayed unique. Altered money and an omitted field both rolled back. The database stopped after the tests.

## Performance

The host was an Apple M6 running arm64 macOS 27.2. The tables give five-run release medians and process peak RSS by fixture. The lightweight and full inputs have different record shapes. The full reader's standalone consumer resolved quick-xml 0.38.4. The locked workspace used 0.38.3.

| Mode | 10,000 records | Peak MiB | 100,000 records | Peak MiB |
| --- | ---: | ---: | ---: | ---: |
| Financial XML stream | 8.735 ms | 2.31 | 85.453 ms | 2.31 |
| Financial XML collection | 8.861 ms | 23.05 | 91.054 ms | 166.31 |
| Financial JSON stream | 5.772 ms | 2.16 | 51.931 ms | 2.16 |
| Full XML stream, two transactions per record | 150.083 ms | 2.59 | 1,491.865 ms | 2.59 |

One full activity containing 100,000 transactions went from 162.664 ms and 328.92 MiB to 128.350 ms and 190.81 MiB after reducing per-node storage and initial vector capacities. Streaming bounds the number of live records. A single record can still dominate memory.

A separate stress input held exactly 1,500,000 nodes and 64 MiB in one record. It was delivered once at 233.47 MiB peak. Inputs one node and one byte over the configured limits failed before delivery. These are single observations on a fixture padded with foreign elements and comments. They do not establish an upper bound on process memory.

The fresh ZIP integrity and financial pass took 79.449 s with 106,896 KiB peak. The four-worker full structural replay of the pinned ZIP took 28.641 s and 304,176 KiB. The fresh four-worker replay with layered diagnostics took 36.118 s and 334,096 KiB. These are local wall times on cached inputs. The supplied transfer's 66.51 s and 542,008 KiB came from a different environment and population.

## Reproduce locally

First follow [standards setup](../standards/README.md). The complete inputs are external. Set `ZIP_PATH` to a verified ZIP, `SAMPLE_DIR` to the original [ledger](../scripts/ledger.json) XML directory and `SAMPLE_XML` to the activity sample for the nested projection. A current download may have different bytes. Use a fresh output directory for each run. Verification commands use Python with assertions enabled.

```sh
S=target/iati-sources
X1=$S/IATI-Schemas-2.01
X2=$S/IATI-Schemas-2.02
X3=$S/IATI-Schemas-2.03
T=crates/iati-schema/tools
D=target/replay-review
mkdir "$D"
IATI_INCLUDE_LEGACY=1 cargo run --locked --release -p iati-bulk --example mirror -- "$ZIP_PATH" "$D/inventory.json"
python3 scripts/ledger.py "$SAMPLE_DIR" "$X3"
python3 scripts/references.py "$ZIP_PATH"
python3 scripts/projected.py "$SAMPLE_XML"
python3 scripts/validators.py "$X1" "$X2" "$X3" --archive "$ZIP_PATH" --inventory "$D/inventory.json"
python3 "$T/compare.py" "$X1" "$X2" "$X3" --ledger "$SAMPLE_DIR" --archive "$ZIP_PATH" --inventory "$D/inventory.json" --compare-all
python3 "$T/compare_large.py" "$ZIP_PATH" "$D/inventory.json" "$D/large.json" "$X1" "$X2" "$X3" --jobs 2
cargo run --locked --release -p iati-schema --features legacy,validation --example schema_replay -- "$ZIP_PATH" "$D/inventory.json" 4 "$D/status.json" 2026-12-14
python3 "$T/agree.py" "$D/inventory.json" "$D/status.json" "$D/large.json"
cargo run --locked --release -p iati-crates --features finance,legacy --example compare_finance -- "$ZIP_PATH" "$D/inventory.json" "$D/differences.json"
python3 scripts/memory.py
python3 scripts/schema_memory.py --limits
```

The comparison and replay outputs contain aggregate counts or hashed member keys. Keep the mirror inventory private because it includes publisher metadata and diagnostic text. The full benchmark uses an isolated path consumer and requires a cached Rust dependency graph. The live checks and analytics examples are separate from these offline commands.
