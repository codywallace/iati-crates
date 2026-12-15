# IATI 0.2 verification record

**Current results** are in the [M5 and M9–M11 verification record](verification-next.md). This page retains the original M0–M8 measurements for comparison. The later run includes authenticated paging, two new packages, an expanded UTF-16 inventory and full-archive comparisons.

## Historical M0–M8 baseline

Local checks ran on 13 December 2026 in New York on an Apple M6, arm64, macOS 27.2. Upstream timestamps use UTC. The base revision was [e6b4dce](https://github.com/codywallace/iati-crates/commit/e6b4dce990fdc3711b101f931962ea00581bbe65). The results below cover the integrated implementation including the subsequent fixes. This workspace is unpublished. See the [migration guide](migration.md) and [field matrix](coverage.md).

## Workspace and packaging

Run the two commands separately with the corresponding toolchains, Clippy, rustfmt and Python 3.12 or newer installed. Registry access is needed for fresh consumers. The suite uses loopback HTTP servers. Live IATI and IMF requests are separate.

```sh
RUSTUP_TOOLCHAIN=stable bash scripts/check.sh
RUSTUP_TOOLCHAIN=1.95.0 bash scripts/check.sh
```

| Rust | Default | No default features | All features | Packages verified | Independent consumers |
| --- | ---: | ---: | ---: | ---: | --- |
| 1.100.1 stable | 57 | 55 | 73 | 8 | Local and unpacked passed |
| 1.95.0 declared minimum | 57 | 55 | 73 | 8 | Local and unpacked passed |

Counts include doctests. Both opt-in tests passed separately on stable. All eight crates also passed the 73-test all-feature suite together in a temporary workspace constructed solely from their unpacked archives. Local CI-equivalent checks passed for formatting, locked builds, all-target Clippy, warnings-as-errors docs and three isolated library profiles per crate. Remote GitHub Actions was not run.

[The consumer test](../scripts/consumers.py) exercises the local-file program, a real cross-crate rate conversion, quick-xml encoding coexistence, optional adapters and all 189 pinned quotes. It checks one source identity for each package, compares source files, examples, fixtures, READMEs and both licence texts, and patches unpublished dependencies to the extracted archives. Each package verification uses a fresh target directory because a previous temporary registry can retain an older build with the same version. The minimal and default facade graphs exclude JSON, HTTP, asynchronous runtimes and analytical engines. The offline FX graph excludes HTTP and Python.

## XML and schema comparison

[The ledger](../scripts/ledger.json) pins filenames, URLs and SHA-256 digests for 26 files. Supply the original bytes using each URL's final path component. The independent traversal uses ElementTree. Schema checks use Python lxml and the [2.03 schema revision](https://github.com/IATI/IATI-Schemas/tree/b4ead00528d3785b336d9847928274c207704deb), [2.02 branch](https://github.com/IATI/IATI-Schemas/tree/version-2.02) and [2.01 branch](https://github.com/IATI/IATI-Schemas/tree/version-2.01).

```sh
python3 scripts/ledger.py "$SAMPLE_DIR" "$XSD203"
python3 scripts/validators.py "$XSD201" "$XSD202" "$XSD203" \
  --archive "$ZIP_PATH" --inventory "$LEGACY_INVENTORY"
```

The financial reader matched 20 files at 2.03 with 346 activities, 3,355 transactions, 346 reporting organisations, 1,180 activity dates, 1,875 providers and 2,532 receivers. Checks included the identifier `NL-KVK-58279199-M&E`, transaction order, codes, signs, dates and offsets, names, languages, references, humanitarian flags, planning periods, result summaries and allocation percentages. The extended projection matched 2,346 allocations, 1,700 budgets, four planned disbursements and 336 results. The organisation file was read separately. All 21 passed the 2.03 XSD. Four 2.02 files passed their XSD and the common financial reader. The 1.03 file was explicitly unsupported.

The [controls](../scripts/fixtures) tested both readers against each schema. Six valid and eight invalid cases agreed per version, including repeated branches and extensions. The upstream test trees also contain placeholder documents carrying `version="xx"`. The reader classified these as unsupported even when they passed XSD. The controls and real data provide the useful version comparisons.

The following table covers every verified activity or organisation document at these versions up to 1 MiB in the pinned ZIP. The comparison uses the strict base reader with legacy enabled. It excludes larger files and does not run the full IATI business rules.

| Version | Both accepted | XSD accepted, reader rejected | Reader accepted, XSD rejected | Both rejected |
| --- | ---: | ---: | ---: | ---: |
| 2.01 | 159 | 1 | 18 | 8 |
| 2.02 | 794 | 1 | 8 | 16 |
| 2.03 | 9,698 | 19 | 136 | 91 |

Of 10,949 documents, 21 passed XSD but failed the reader. Causes included empty or invalid currencies, missing codes, type tokens with trailing spaces, unsupported encodings and five-digit years. Conversely 162 passed the reader but failed XSD. Interpretation of projected fields and full publication validity are separate decisions. For example, a 2.02 ledger file contains a blank region code. It passes base extraction and fails extended extraction.

## Resource measurements

```sh
python3 scripts/memory.py
cargo test --locked --release -p iati-xml --test stream -- --ignored
```

Release medians over five iterations per size follow. Peak RSS comes from child process resource usage. All generated activities have one transaction. Each streaming run discards completed records.

| Workload | 10,000 records | 100,000 records | 100,000 throughput |
| --- | ---: | ---: | ---: |
| XML streaming | 9.142 ms, 2.34 MiB | 85.265 ms, 2.34 MiB | 1.17 million/s |
| XML collecting | 8.871 ms, 23.12 MiB | 90.654 ms, 166.28 MiB | 1.10 million/s |
| JSON array streaming | 5.127 ms, 2.16 MiB | 41.211 ms, 2.16 MiB | 2.43 million/s |

Streaming growth was below 16 MiB in both cases. Collection retains all records. The maximum-size check accepted a 64 MiB activity with 250,000 transactions and rejected a one-byte overrun and one extra transaction independently. A blocked-tail reader yielded the first record, then failed on the unavailable tail. Every truncated prefix of the two-record XML and JSON fixtures failed completion.

A separate comparison used the original 24,100,052-byte review input, SHA-256 `727fc77e6f68ff421113f5686236c70c65c783a7e4d2023d9472ea2ff783154d`. Nine alternating release runs timed the same preloaded string-to-vector operation, including the transaction count. The original binary took 90.800 ms and the new `measure INPUT preloaded` took 92.503 ms at the median, a 1.9% increase. The investigation threshold was 15%.

## Financial correctness and replay

[The reference sources](../crates/iati-crates/tests/data/README.md) were checked against the ZIP's original XML. The comparison covers every projected financial row in order and verifies the original file hashes.

```sh
python3 scripts/references.py "$ZIP_PATH"
for name in wwf malaria
do
  cargo run --locked -p iati-crates --features fx --example disbursements -- \
    "crates/iati-crates/tests/data/$name.xml" crates/iati-crates/tests/data/rates.json USD
done
cargo test --locked -p iati-fx --all-features --test imf -- --ignored
```

| Source | Type 3 rows | Native disbursement nets | USD at scale 2 |
| --- | ---: | --- | ---: |
| USAID Bolivia | 202 | USD 28,183,938.00 | Native USD |
| WWF UK CN204800 | 3 | CNY 993,769 and GBP 535,107 | 928,766.78 |
| Malaria Consortium V4-NG | 182 | GBP 336,382 and NGN 8,545,360 | 459,429.00 |

The Malaria extract also held 16 expenditures. Removing January 2016 CNY failed strict pricing and identified one excluded WWF flow of CNY 382,219. Repeated conversion of 1,000 transactions used only a cached snapshot. Independent integer checks covered 1,401 final-cent cases and 3,006 scale-28 cases including signed ties. Additional cases covered large values, both USD directions, non-USD crosses, date repair and transaction periods independent of the valuation month.

Native and uncovered totals use wide integer accumulation before a checked conversion to Decimal. This permits exact cancellation across partitions. The compatibility table now converts 70 DKK at 7 DKK per USD to exactly USD 10. Snapshot reloading and reordering reproduced the WWF yearly valuation digest `ff5b89a79e4de7006697b82cc1b5937870f1bd0dfc65403de0b38dddb54a9f70`. Partition merges preserved groups, coverage, exclusions and issue counts.

The live and offline [IMF ER](https://data.imf.org/Datasets/ER) checks returned 189 monthly observations for CHN, GBR and NGA over 63 months. Three additional real March 2024 fixtures exercise DNK in both directions and the G163 euro area. The currency transition remains a synthetic mapping test. Retain reviewed mappings and raw response bodies. The client cannot infer a country's historical currency regime or establish which vintage was available on a particular past date.

## Full mirror and offline replay

The earlier BDS index dated 00:06:56 UTC on 14 December had 13,830 registrations, 13,035 cached files and 795 unavailable. Of those cached files, 269 had a failed latest GET. The original index SHA-256 was `ba6fd3eda12d4468a8d771d91a7dc20ed84a055895e3840fe6fedf6df610a1de`. The [public ZIP](https://bulk-data.iatistandard.org/iati-data.zip) contained a later index at 02:22:37 UTC. Its own registration and organisation indices were used for verification.

- 13,830 registrations comprised 13,034 verified cached files and 796 unavailable. Among cached files 155 had a failed latest GET. All expected member hashes matched.
- The 15,132 members comprised 13,034 XML files, 2,095 directories and three metadata files. Version 2.03 had 9,961 activity and 1,417 organisation wrappers. At 2.02 there were 801 and 212, and at 2.01 there were 186 and 35. Remaining cases comprised 364 version 1.x, five missing or blank versions and 53 unreadable encodings.
- The download was 803,060,711 bytes in 57.60 s, about 13.94 MB/s. The Rust client verified a byte-identical copy served on loopback. Expanded size was 13,080,733,959 bytes. The mirror streamed members without extracting an XML tree. The strict and legacy inventories used 9,556,283 and 9,431,377 bytes respectively.
- A real selective sync fetched `acf-789` and rehashed and reused the cached body on the next run. Local fixtures exercised interruption, 429, 503, bad digests, changed sources, ETags, tampered files, path and index conflicts, duplicate members and expansion limits. Six selected downloads used at most two concurrent transfers with a three-byte write cap. Completed objects are checkpoints. Range resumption is outside this implementation.

| Profile | Accepted files | Activities | Transactions | Organisations | Rejected files | Wall time | Expanded MiB/s | Peak RSS KiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Strict 2.03 | 11,258 | 780,978 | 8,954,853 | 1,437 | 1,776 | 69.879 s | 178.5 | 106,096 |
| Strict offline replay | 11,258 | 780,978 | 8,954,853 | 1,437 | 1,776 | 75.907 s | 164.3 | 106,112 |
| Strict plus 2.01 and 2.02 | 12,465 | 860,627 | 11,360,188 | 1,768 | 569 | 85.120 s | 146.6 | 107,008 |

A rejected file contributes zero accepted rows, including on failure after a valid prefix. Of 11,378 files marked 2.03, 120 failed the strict profile. Against the original patch on this same ZIP, one additional file failed, `adjarra/adjarra-act.xml`, due to a missing reporting reference. Its one activity and three transactions account for the difference. The reader preserved 63 empty organisation name narratives, which the XSD permits, and recorded a separate count. Legacy profiles added 995 files at 2.02 and 212 at 2.01.

| Artifact | SHA-256 |
| --- | --- |
| ZIP | `2596ce938d6737672f9fafe2d03de41b60b5137b15131a504e5aa599fd0db9d8` |
| Embedded full index | `a24b6e0c8c0c0323e91a10cf00826bcf8d6f56dad6ab8f9085720b5eb6241590` |
| Integrity audit | `fd2972c65f316f80cc46da55efe23ba13d07f95f4bd311bb1383b54c95016274` |
| Strict inventory, both runs | `99779e2c8e0516ba5953d808345775f9105e82c9ca767c8dcfe7870760b8279e` |
| Legacy-enabled inventory | `41f222949aca2802a4afb6facdbc1d7c140de8da7bd2dca42b0312796c0620a8` |

Use fresh paths for all inventories. The [bulk examples](../crates/iati-bulk/README.md) cover download and selective sync.

```sh
cargo run --locked -p iati-bulk --example index -- "$REVIEW_INDEX"
cargo build --locked --release -p iati-bulk --examples
target/release/examples/mirror "$ZIP_PATH" target/strict.json
target/release/examples/mirror "$ZIP_PATH" target/replay.json
cmp target/strict.json target/replay.json
IATI_INCLUDE_LEGACY=1 target/release/examples/mirror "$ZIP_PATH" "$LEGACY_INVENTORY"
```

## JSON and service boundary

Objects, arrays and bounded identifier maps produced equal financial records and native totals. Regression cases cover duplicates, mismatched keys, nulls, malformed money, transaction limits before decoding excess rows, legacy exact strings, conflicting type tokens and flattened payloads. `python3 scripts/projected.py "$SAMPLE_XML"` matched 48 activities and 140 transactions derived from [IATI's example XML](https://github.com/IATI/IATI-code-examples/blob/3bad90940e221d2214e4b61b03699874f555ab00/data/sample.xml).

**Open external gate**. The [Datastore API](https://docs.datastore.iatistandard.org/en/latest/api/) requires a key. The credential-free activity query returned HTTP 401. Only the extracted nested projection is supported. Direct query-response decoding and pagination require an authorised, redacted first response and page transition. No credentials were used or retained.

## Analytics

The [reference workflow](../analytics/README.md) passed with Polars 2.2.0, Psycopg 3.3.10 and PostgreSQL 16.2. Eager and lazy reads matched all XML values and independently recomputed all 185 valuations at scale 28. Two database loads preserved 201 flows, 185 valuations, four native buckets and both USD totals. Both deliberately conflicting replays rolled back. The isolated database used temporary tables and was stopped after verification.

The release streaming example converted `asdb/asdb-in.xml` from the ZIP into 79,080 unique transaction occurrences in 414 activities. The source SHA-256 was `81a5931f60709e51c1c6b8e627b66374f8ef19abc557c72d3078a3b17798d414`. The final native run took 0.276 s and peaked at 17,264 KiB. A 256-byte truncation failed without leaving an output file. Separate tests covered 12-place signed amounts, rejected excess precision and range, and a two-country by three-sector allocation with exact residual reconciliation.
