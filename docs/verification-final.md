# Final local checks for 0.2.0

**Historical pre-migration verification.** See [the current candidate](verification-owner.md) for the updated package receipts, tests, licence and contributor policy.

14–15 December 2026 UTC, Apple silicon macOS, Rust 1.95.0 and stable 1.100.1. See the [release matrix](release-readiness.md), [migration](migration.md) and [previous results](verification-maintainer.md). These are development builds of an uncommitted candidate. Distribution and hosted assurance remain pending.

## Reproduce locally

Use `bash scripts/dev.sh quick` and then `repo`, `full` and `nextest` on each toolchain. Use separate external target directories, a prepared offline cache and no service credentials. Run the ignored release boundary only with `cargo test --locked --release -p iati-xml --test stream -- --ignored`. Run `python3 -B scripts/rehearse.py` to resolve version-only clients in order.

| Per compiler | Passed | Ignored |
| --- | ---: | ---: |
| Default workspace tests | 93 | 1 |
| Minimal workspace tests | 91 | 1 |
| All features | 137 | 4 |
| All-feature nextest | 137 | 4 |
| All-feature Cargo doctests | 26 | 0 |
| Separate release XML boundary | 1 | 0 |

Suites overlap. Never add these rows to count unique tests. Live IMF, Datastore and Validator tests remained disabled. Formatting, Clippy and rustdoc with warnings denied, locked builds, feature boundaries, all twelve README programs against source and archives, typed consumers and eleven independent ordered packages passed. [Stable](verification-final-stable.sha256) and [MSRV](verification-final-ms.sha256) hashes each matched their separate ordered rehearsal. Eight ordinary standalone resolutions await sibling versions. Verify from each compiler’s package directory with `shasum -a 256 -c PATH_TO_RECEIPT`.

## Controls and denominators

- Public synthetic examples preserve the 403-row workload with different data and valuation IDs. Separately, private source comparison reconciled 202 USAID Bolivia, three WWF UK and 198 Malaria Consortium rows with 16 expenditures excluded. The USD totals were 28,183,938.00, 928,766.78 and 459,429.00. Removing January 2016 CNY exposes 382,219 and blocks a complete result. An independent rational oracle matched 4,407 grid and 1,800 seeded results at 28 places and cents.
- The mixed publication retained 1,000 / 985 / 0 under annotation, activity and document `NoCritical`. The small end-to-end comparison retained 2 / 1 / 0 activities and 5 / 4 / 0 transaction rows. With the original private quote, 2020 disbursements were USD 611.31 / 111.31 / no group. The public country example uses a synthetic quote and preserves the displayed 111.31 with 500 pending.
- All 50 monetary paths passed exact-value export. The loan example produced seven plus one facts including five transactions. A thirteenth significant fractional place failed. PostgreSQL 16.2 on an isolated socket and eager and lazy Polars agreed on keys and scope. `NoErrors` with unknown excluded retained 198 / 0 / 0 of 201 under ordinary, all-critical and unavailable evidence. Explicit retention kept 201 unknowns. Both SQL loaders rejected changed replays and duplicate keys atomically. Native export matched 79,080 distinct transaction occurrences in 414 activities. Truncation left no final output.
- On the [pinned archive](verification-archive.json), 12,343 of 12,665 eligible files passed structural reading, 322 failed. Among 12,262 jointly accepted files, 848,455 records and 11,180,229 transactions had zero compared field differences. The 81 structural-only, 203 projection-only and 119 jointly rejected files retained their decisions. Three rejected files reported earlier syntax diagnostics. An independent XML parser rejected all three. XSD comparison covered 13,303 records from 255 completed inspections. The other 67 failed before completed inspection.
- Pinned schema, codelist, rules and report audits and offline workflow mutation tests passed. This exercise establishes no hosted enforcement. [Independent check deployment](assurance.md) and title review remain open.

## Resource observations

The release-mode [stream](../scripts/memory.py), [schema](../scripts/schema_memory.py) and [report](../scripts/validation_memory.py) harnesses use synthetic repeated inputs, fresh child processes and five runs. At 100,000 records, light XML streaming took 162 ms at 2.31 MiB peak RSS, collection 156 ms at 166.36 MiB and JSON streaming 73 ms at 2.14 MiB. Full XML streaming took 2.54 s at 2.69 MiB for 200,000 transactions in 100,000 records. A single 100,000-transaction record used 190.8 MiB. A 208,199-byte report with 100,000 indexed hits took 24 ms at 12.75 MiB. Node and byte overflow trials delivered zero records. These are local measurements with concurrent build activity. Parser, allocation, IO and input shapes vary. Bounded streaming still scales with the largest admitted record.

Review [the source notices](legal/THIRD-PARTY-NOTICES.md) before distributing any material.
