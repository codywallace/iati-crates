# 0.2.0 candidate verification

15 December 2026 UTC, Apple silicon macOS. The package receipts describe the local candidate before its first commit. The archives include the parent revision and a dirty VCS marker. Rebuild and record fresh checksums for a clean release revision. See the [release matrix](release-readiness.md), [migration](migration.md), [organisation example](organisation-budgets.md) and [earlier controls](verification-final.md). No live Validator, Datastore, IMF, submission, signature, hosting or publication test is implied.

## Software terms and archives

Cody Wallace confirmed clearance. All eleven packages inherit `AGPL-3.0-only`. The owner offers separate negotiated [proprietary terms](legal/LICENSING.md) for specified versions and components personally. [CLA 1.0](legal/CLA.md) is required for new outside contributions. Contributors retain copyright. The [manual evidence checks](assurance.md) and the pending hosted controls are distinct. No signed agreement was created by verification.

| Reviewed input | SHA-256 |
| --- | --- |
| Unmodified GNU AGPL v3 text | `0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0` |
| CLA 1.0 | `48e8f1ece0151859d73ab25357269f67d484528a1b7ac0835d472c0164a2dc33` |

Checked workspace and member declarations, effective metadata, original and normalized manifests, the intact GNU text, attribution, source and exclusions. The [notices](legal/THIRD-PARTY-NOTICES.md) in each package now include the complete earlier grants. Verified the original bytes inside the document and removed the two standalone copies per archive. Each compiler produced eleven archives and 302 file entries. The ordered downstream rehearsal matched the workspace hashes. [Stable](verification-owner-stable.sha256) and [1.95.0](verification-owner-ms.sha256) receipts also agreed across compilers. Only codelists, types and validator packaged individually against the ordinary offline index. The other eight require preceding 0.2.0 siblings. Repeat from an approved clean release revision and verify the real registry bytes separately.

## Regression matrix

Use separate target directories and prepared dependency caches. Run `bash scripts/dev.sh repo`, `quick`, `full` and `nextest` with `RUSTUP_TOOLCHAIN` set to each compiler. Then run the ignored XML release boundary, `python3 -B scripts/rehearse.py` and `python3 -B scripts/release_check.py archives "$CARGO_TARGET_DIR/package"`. See [the contribution guide](../.github/CONTRIBUTING.md) for the separate schema, lint and pinned source commands.

| Run | Rust 1.95.0 | Stable 1.100.1 |
| --- | ---: | ---: |
| Default | 93 passed, 1 ignored | 93 passed, 1 ignored |
| Minimal | 91 passed, 1 ignored | 91 passed, 1 ignored |
| All features | 141 passed, 4 ignored | 141 passed, 4 ignored |
| Nextest, all features | 141 passed, 4 skipped | 141 passed, 4 skipped |
| Cargo doctests per configuration | 26 passed | 26 passed |
| Separate XML release boundary | 1 passed | 1 passed |
| Each of source and packaged README programs | 12 passed | 12 passed |
| Organisation command in a standalone consumer | Source and package | Source and package |

Counts overlap. Three live tests remained disabled. The strict XML boundary ran separately. Formatting, denied Clippy and rustdoc warnings, feature isolation and downstream package identity checks passed. Offline governance tests, actionlint, ShellCheck, pinned configuration schemas and mutation tests exercised both workflows. Only hosted rollout can establish actual protections.

## Reconciliation

- Independent original archive comparison and Rust pricing preserved USAID Bolivia USD 28,183,938.00, WWF UK USD 928,766.78 and Malaria Consortium USD 459,429.00. The public synthetic examples intentionally yield USD 20,010.00, 51,014.00 and 979.00. All 4,407 historical and 1,800 additional rational pricing comparisons agreed at 28 places and cents.
- Annotation, activity and document `NoCritical` retained 1,000, 985 and zero. A verified mixed organisation fixture retained two, one and zero respectively. Stale evidence left two annotated and two unresolved. Explicit exclusion retained zero under either policy. Default acquisition requested no report. A changed catalogue and severity for the same XML preserved the original pinned report on replay. A failed refresh supplied no verdict.
- `python3 -B scripts/money.py --exercise` checked the 14, 18 and 18 monetary paths and reconciled all eight Zambia values across two revisions through Arrow, Parquet and eager and lazy Polars. Temporary PostgreSQL tests exercised duplicate and incomplete loads, rollback and retry. The quality gates selected 198 normal, zero critical and zero unresolved transactions with explicit exclusion. Keeping unresolved records retained 201.
- The earlier full replay of the [pinned archive](verification-archive.json) yielded 12,343 structural accepts and 322 rejections. Exact status and difference files matched the preceding run. The two readers agreed on 11,180,229 intersecting transactions. Their 284 one-reader cases remain. Inspection compared 13,303 records against the local XSDs and found 67 fatal documents outside recovery. A second XML implementation reconciled all [organisation counts](organisation-budgets.md) independently. The example also matched a native amount on a real verified 2.03 publication. The restructuring changed no Rust implementation or financial inputs. No archive freshness or official verdict is inferred.

## Earlier upstream observation

The initial [watch preview](upstream-watch.md) found 336 watched entries on 23 repository branches. All 18 pinned revisions agreed. Verified 111 active standard, mapping, codelist and rule inputs, 18 service files and three CSVs against Git blob identities. The local preview used anonymous Git metadata after the expanded anonymous REST scan hit its quota. The hosted token path has only offline simulations. There is no accepted watch inventory yet.

[Tracker revision c16db112](https://github.com/IATI/validator-rule-tracker/tree/c16db112e35e7e0e9a43c853f81e4b3a1fd78ff8) was captured at 2026-12-15 04:01:45 UTC with parser 1. Two downloads of this revision agreed. There is no prior reviewed tracker snapshot for a historical diff.

| CSV | Data rows | SHA-256 |
| --- | ---: | --- |
| application | 5 | `afaca68bb114c801a235188a2920dc0fb9311732b6dbbfec191fc935c37da2a9` |
| codelists | 303 | `511dc7022a1df50a31650cbd19ccc2d8b3d50a91c3c711cf61f80098176fb456` |
| rulesets | 285 | `515dcefcee87477783a34440e2e6e8588022663f0d3348d1360bee06d8443f3a` |

The application rows contain four `all` and one `N/A` version. Codelist rows split 81 / 98 / 124. Ruleset rows split 89 / 89 / 107. There are 25 repeated family/version/ID keys. Preserve row multiplicity, including repeated rules and the distinct 2.03 sector and transaction paths for `9.129.1`. All 303 codelist name cells carry trailing spaces. Retain them verbatim.

Compared ID, category, severity, message and path multisets against the pinned standard rules and Validator codelist mappings at [2.01](https://github.com/IATI/IATI-Validator-Codelists/tree/c514dd0c9c8aca4bcfb8ce72d24ba0d68045bbe6), [2.02](https://github.com/IATI/IATI-Validator-Codelists/tree/d11db021dc693af99d12e19bdbf51455d45e6c2d) and [2.03](https://github.com/IATI/IATI-Validator-Codelists/tree/6d04ff7646c60cde88acac6cc1761dab278f5c86). The XML stores its conditions separately. Reconstructing predicates in the comparison explained 13 / 14 / 21 apparent path differences. All compared fields then agreed. The JSON rule ID and severity multisets and allowed code sets for 46 / 51 / 56 referenced lists matched the corresponding sources. The executable oracle rerun with cached inputs compared 446 batches across 88 files with 130 findings and zero rule-ID set differences. This does not cover all application, registry, publisher or production behaviour.

## Earlier resource observations

The existing release-mode synthetic harnesses use fresh processes and report local median time and peak resident memory. At 100,000 records XML streaming measured 114 ms and 2.31 MiB, collection 132 ms and 166.31 MiB, JSON streaming 55 ms and 2.11 MiB. Full reading of 200,000 transactions in 100,000 records measured 1.65 s and 2.58 MiB. One 100,000-transaction record used 190.8 MiB. Byte and node overflow trials delivered zero. The report harness measured 100,000 hits in 13.8 ms and 12.56 MiB on a 208,199-byte response. These observations depend on hardware and input shape and exclude live service latency. Reproduce with [memory.py](../scripts/memory.py), [schema_memory.py](../scripts/schema_memory.py) with `--limits` and [validation_memory.py](../scripts/validation_memory.py).
