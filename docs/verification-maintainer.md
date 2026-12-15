# M15–M17 verification record

**Historical M15–M17 evidence.** These receipts and original input values predate the [final candidate checks](verification-final.md). Do not use them to verify newer archives.

**14 December 2026 · local candidate 0.2.0 · eleven workspace members.** These results come from the actual M14 working tree with the maintainer changes. The transfer's stand-in tests are excluded. See the [release matrix and historical audit](release-readiness.md) and [owner acceptance checklist](maintainers.md#owner-acceptance-checklist).

| Milestone | Verified locally | Remaining evidence |
| --- | --- | --- |
| M15 · onboarding | Root and eleven package guides, installation and Rust programs, country analysis, metadata, badges, links and measured workloads | Live rendering of the new revision on GitHub, crates.io and docs.rs after distribution |
| M16 · contribution and CI | Developer commands, compiler matrix, evidence checks, configuration schemas, pinned actions and proposed governance | Hosted runs, effective protections and a real owner self-merge remain unverified |
| M17 · release preparation | Eleven package audits, ordered offline rehearsals, consumer checks, public registry and tag review | Approved clean release commit, rights review, published dependency availability and registry acceptance |

## Review basis

The starting commit was `e6b4dce990fdc3711b101f931962ea00581bbe65` with substantial local changes already present. The new transfer had SHA-256 `b44c80f7632c67c1076d6566390294a2883266249c072ab296c31ec54e6cd089`. All 39 entries in its checksum manifest matched after fresh extraction. Both instructions and verification notes were reviewed in full. The overlay was integrated selectively. The [imf-fx project](https://github.com/codywallace/imf-fx) informed the badge placement and first example.

The review retained M14's technical notes, evidence jobs and package checks. It added runnable examples for every package, a check for unintended XML submission features, independent decimal pricing and protections against incomplete release graphs, stale archives and owner review deadlocks. The repository lockfile remained byte-identical to the starting copy, SHA-256 `e8178a46ed17f0bd83172e9c06ac4f360d4d4fb161cb4f74c73780113fe3ab28`. No Rust library code, public type, feature default or dependency version changed in this phase.

## Rust and downstream verification

The following are passed tests per Cargo configuration, including doctests. The columns overlap. The second stable build used a fresh disposable checkout of the proposed files with an empty target directory, a primed dependency cache, CI profile settings and no local handoffs or environment files.

| Build | Default | Minimal | All features | Packages | Local + packaged README programs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust 1.95.0 | 115 | 113 | 156 | 11 | 12 + 12 |
| Stable 1.100.1 | 115 | 113 | 156 | 11 | 12 + 12 |
| Disposable stable checkout | 115 | 113 | 156 | 11 | 12 + 12 |

- Both compilers passed the [workspace checks](../scripts/check.sh), including locked metadata and builds, rustfmt, all-target all-feature Clippy and rustdoc with warnings denied, feature isolation, dependency identity and offline boundaries. Local mock servers used loopback. Cargo package verification, unpacked consumers, all-feature accessors and the isolated report consumer passed.
- On each compiler nextest 0.9.152 ran **131 tests, all passed**, with four skipped. Cargo ran 25 all-feature doctests separately on each. Hosted CI is configured to add nextest to stable. The ignored large XML limit test passed separately in release mode on both compilers. The other three opt-in checks use live IMF, Datastore and Validator paths. Their [M14 results](verification-validator.md#authenticated-reads) remain historical. No authenticated call or XML submission was made.
- All seven [offline example commands](../scripts/examples.sh) passed. The [README harness](../scripts/readme_check.py) used the actual dependency and program blocks, including the facade alias in the root guide. Additional network examples are compile-only where marked.
- The [ordered rehearsal](../scripts/rehearse.py) ran twice, once per compiler. Each of 11 isolated exact-version clients matched its package checksum and ran with only earlier siblings available. The [stable](verification-maintainer-stable.sha256) and [1.95](verification-maintainer-ms.sha256) receipts matched the corresponding workspace builds. All 11 stable checksums reproduced in the disposable checkout. Only three packages resolved alone without simulating unpublished siblings. See the [per-package results](release-readiness.md#publication-and-tagging-order).
- The last warm full runs took 128.59 s on 1.95 and 115.38 s on stable. The fresh stable build took 239.71 s and its target directory occupied 2.8 GiB after evidence checks. Allow extra space for temporary package builds. Other local workloads shared the machine. These times exclude the separate evidence job and ordered rehearsal. Hosted Linux duration remains unknown.

## Repository and governance checks

- All five developer commands ran successfully. The final two full runs included the independent Python pricing check. The disposable checkout repeated its offline examples after that addition. Rendering the twelve README files a second time produced no changes. Local links and anchors were checked against the proposed checkout, including canonical GitHub source URLs for files still awaiting merge. Public checks covered the badges, published package and documentation pages and upstream references. The live workflow badge indicated no status. One historical IATI Connect notice returned HTTP 403. The [validation guide](validation.md) identifies the access restriction and alternative sources. Issue creation links were checked against local form names only.
- The 19 repository and release tests passed. [Ownership tests](../scripts/test_workspace.py) exercised 20 unsafe policy changes, including missing or widened review exceptions, overlapping approvals, loss of CI binding, expanded main or tag bypass and loss of history protection. The actual aggregate shell condition passed only the success/success case across all 16 combinations of success, failure, cancellation and skip.
- actionlint 1.7.12 and ShellCheck 0.12.0 passed. [Configuration checks](../scripts/check_config.py) validated four REST request bodies and five YAML documents against pinned GitHub and SchemaStore schemas. Checkout v7.0.1, setup-python v7.1.0 and setup-node v7.2.0 matched their upstream commits. Downloaded Linux nextest and actionlint SHA-256 values matched CI.
- Public read-only GitHub queries showed `protected: false` on main, empty effective branch rules and an empty public ruleset list including inherited rules. An existing workflow had no reported main run. Administrative classic protection inspection required authentication. **No new rule is confirmed active.** The individual PR-only review exception applies to the person merging. Reserve it for Cody's own work. The separate integrity ruleset has no bypass. Verify actual GitHub outcomes using the [owner procedure](maintainers.md#owner-acceptance-checklist).

## Financial, validation and standards controls

[Independent Python verification](../scripts/references.py) compared all 403 projected rows in source order with the original hashed XML. It also reruns offline without the ZIP. It uses 90-digit Decimal precision, 189 unique monthly observations in currency units per USD, signed code 3 values, value-date pricing and half-even rounding to 28 fractional places per converted amount. Display rounding occurs after addition.

| Extract | Disbursements | Other flows | USD |
| --- | ---: | ---: | ---: |
| USAID Bolivia | 202 | 0 | 28,183,938.00 |
| WWF UK | 3 | 0 | 928,766.78 |
| Malaria Consortium | 182 | 16 | 459,429.00 |

The [Rust controls](../crates/iati-crates/tests/references.rs) retained the 18 empty USAID activities and reconciled amounts before and after annotation. The [arithmetic suite](../crates/iati-transform/tests/valuation.rs) reran all 4,407 cases. The synthetic [Zambia example](../crates/iati-crates/examples/country.rs) produced USD 111.31 for 2020 after a reversal. A shared USD 500.00 remained pending allocation. An earlier value date controlled pricing while the transaction date determined the year.

The [mixed publication test](../crates/iati-validator/tests/policy.rs) retained **1,000** on annotation, **985** under activity-level NoCritical and **zero** under document-level NoCritical. Report reuse needed one lookup. Default acquisition made none. Unresolved identity or evidence remains distinct from a pass.

Fresh public source verification and offline replay matched 666, 803 and 990 schema paths for 2.01, 2.02 and 2.03. Six positive and 42 negative controls matched the XSD oracle. The new Zambia fixture also passed XSD validation. Codelist row counts were 5,640, 5,643 and 5,645 with 81, 98 and 124 mappings. The rule comparison covered 88 inputs, 446 batches and 130 upstream findings with zero differing sets. The 18 Validator and service source pins, 27 fixture hashes and four Validator hashes passed. Regenerated synthetic Datastore fixtures were byte-identical. The [coverage matrix](coverage.md) describes unimplemented rule and vocabulary boundaries.

## Archive replay

Fresh offline runs used the 803,052,187-byte Bulk Data Service ZIP from 14 December 2026 at 04:26:17 UTC, SHA-256 `0356be13e31db50b9f74c752613c180a1b01e8543014fa8fc1b7908f4db50116`. Of 13,830 registrations, 13,034 bodies were available, including 138 stale copies. The other 796 were unavailable. There were 369 available files outside the enabled versions. The inventory and strict replay both matched M14 byte for byte.

- Strict parsing accepted 12,343 of 12,665 in-scope files. It returned 850,218 activities, 1,733 organisations and 11,220,250 transactions. The remaining 322 files contributed no strict rows.
- Explicit inspection completed for 255 rejected files including 193 mixed files. Individual XSD validation agreed on 12,424 accepted and 879 rejected records. The other 67 files failed inspection. No partial file was promoted to a successful strict import.
- The readers both accepted 12,262 files. Of the rest, 81 passed structure alone, 203 passed financial projection alone and 119 failed both. The [284-entry ledger](financial-structural-differences.json) matched after JSON decoding. Across 848,455 records and **11,180,229 transactions** there were zero differences in financial or other compared fields.

A timing wrapper initially lacked access to system counters. Repeats with working counters confirmed identical output. Single runs of the release binaries took 85.08 s for inventory, 39.42 s for strict replay and 152.81 s for comparison. These timings include reading the local ZIP. [Reproduction commands](verification-validator.md#reproduction) are unchanged for the offline archive steps.

## Analytical integration and performance

Fresh Arrow and Parquet exports were read by Polars 2.2.0 and loaded with psycopg 3.3.10 into a disposable PostgreSQL 16.2 instance on a private Unix socket. Replays, conflict rollback, country and sector joins and snapshot comparisons passed. The full model produced 80 nodes, 96 fields and 10 monetary rows. Financial results reconciled for 201 transactions, 185 disbursements, four native buckets and both USD totals. Six record occurrences, five synthetic reports, eight issues, twelve contexts and thirteen local diagnostics preserved the unfiltered amounts. The issue predicate selected three rows and explicit NoErrors retained 198. The database was stopped after testing.

Apple M6, macOS arm64, Rust 1.100.1 release builds, Python 3.12.16 and a warm filesystem cache. Times are medians of five iterations. Memory is peak process RSS. These synthetic workloads vary in record shape, exclude service latency and do not predict the resources needed for every publisher.

| Workload | Time | Peak MiB |
| --- | ---: | ---: |
| XML projection, stream 100,000 records | 86.413 ms | 2.30 |
| Same XML, collect 100,000 | 93.153 ms | 166.30 |
| JSON projection, stream 100,000 | 50.943 ms | 2.12 |
| Full XML, stream 100,000 two-transaction records | 1.511 s | 2.55 |
| Full XML, one record of 100,000 transactions | 129.841 ms | 190.84 |
| 1,000 report lookups, 208,199-byte response | 1.800 ms | 12.53 |
| 100,000 lookups against the same report | 13.444 ms | 12.55 |
| Inspect 100,000 records | 1.591 s | 2.58 |

The disposable schema benchmark initially resolved a newer XML dependency. The harness now seeds the workspace lockfile. The results above use quick-xml 0.38.3 and memchr 2.7.6. At the exact configured boundary one record was delivered. Exceeding either the byte or node limit delivered zero. A large individual record can still dominate memory.

## Repeat the checks

Use the [contribution prerequisites](../.github/CONTRIBUTING.md) and the [CI evidence job](../.github/workflows/ci.yml) for pinned tools and source acquisition. The registry command performs unauthenticated public reads. The other release steps below can run after priming Cargo's cache.

```sh
bash scripts/dev.sh repo
bash scripts/dev.sh quick
RUSTUP_TOOLCHAIN=1.95.0 bash scripts/dev.sh full
RUSTUP_TOOLCHAIN=stable bash scripts/dev.sh full
RUSTUP_TOOLCHAIN=1.95.0 bash scripts/dev.sh nextest
RUSTUP_TOOLCHAIN=stable bash scripts/dev.sh nextest
python3 -B scripts/links.py
actionlint
shellcheck scripts/*.sh
python3 -B scripts/workspace.py plan
python3 -B scripts/release_check.py archives target/package
python3 -B scripts/release_check.py registry
RUSTUP_TOOLCHAIN=1.95.0 python3 -B scripts/rehearse.py
RUSTUP_TOOLCHAIN=stable python3 -B scripts/rehearse.py
python3 -B scripts/references.py
python3 -B scripts/memory.py
python3 -B scripts/schema_memory.py --limits
python3 -B scripts/validation_memory.py
```

No release action, registry ownership change, remote configuration change or production operation was performed. Rebuild from an approved clean revision before using the [release procedure](releasing.md).
