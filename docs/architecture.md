# Query and distribution architecture

This page records one decision: **how should people who do not write Rust query IATI data through these crates?** It compares three designs, says what was built and measured, and names the evidence that would change the choice. It was written on 22 December 2026 against the source that followed 0.2.0, and updated on 23 December 2026 for 0.3.0.

| Status | What |
| --- | --- |
| **Released in 0.2.0** | Eleven library crates, including the full-model Arrow and Parquet export |
| **Released in 0.3.0** | The `iati` command in `iati-cli`, the versioned [dataset format](dataset.md), the analyst tables in `iati_arrow::view`, the shares policy, and the typed request in `iati_transform::request` with its DuckDB and PostgreSQL text |
| **Attached to the 0.3.0 release** | Executables for five targets, Python wheels made from them, checksums and build provenance, attached to [the iati-cli release](https://github.com/codywallace/iati-crates/releases/tag/iati-cli-v0.3.0). CI builds them and the owner publishes them. |
| **Experiment** | An embedded DataFusion engine in [benchmarks/datafusion](../benchmarks/datafusion), outside the workspace |
| **Not started** | A query language of our own, a hosted service, `cargo binstall` metadata, a Homebrew tap |

## The decision

**Ship a precompiled exporter and make the Parquet dataset the contract. Let DuckDB, Polars, PyArrow and PostgreSQL do the querying. Keep an embedded engine as an optional, separate package, and add it only when the evidence below appears.**

```text
 XML publications ──► iati export ──► Parquet dataset + manifest ──► DuckDB · Polars · PyArrow · PostgreSQL
        │                                    ▲
        └──► iati totals (answers straight   └── optional: embedded engine, typed requests
             from XML, no dataset needed)
```

The reasoning is short. Parsing IATI correctly is the hard part, and it is where Rust pays: exact decimals, inherited currencies, occurrence keys, staged output. Querying flat Parquet is a solved problem, and the people we want to reach already know a tool that solves it.

## The three designs

### A. Exporter and external engines

This is what 0.3.0 implements.

- **Measured.** One command exported a 12 GB snapshot of 13,057 publications to 859 MB of Parquet in 20 seconds on a busy machine, using 167 processor seconds. DuckDB, Polars and PyArrow then returned identical counts and exact signed sums for all 3,093 type, year and currency groups over 11.6 million transactions. First query: 0.73 s in DuckDB, 0.47 s in Polars. Repeat: 0.34 s and 0.22 s.
- **Cost to us.** None in the libraries. The command is a separate package. Its 11 MB executable links only system libraries, and `scripts/check.sh` fails if it gains a network or engine dependency.
- **Cost to users.** They install their own engine, which most already have.
- **Weakness.** Rules such as "filter sectors with a semi-join" live in documentation and example SQL. An analyst can still write the join that doubles a payment.

The dataset reduces that weakness without an engine. Shares are precomputed, so the common breakdowns need no join. Every file names its key. The manifest carries totals to check against. Since 0.3.0 the command also writes the correct statement: `iati sql DIR --totals` renders the typed question for DuckDB or PostgreSQL, over views or tables that name exactly the files of one export.

### B. An embedded engine

[The experiment](../benchmarks/datafusion) links [Apache DataFusion](https://datafusion.apache.org/) 56.0.0. It was measured on the earlier layout, where it registered the table directories. It now registers the files the manifest lists and returns the same answers. It was built apart from the workspace and reads the files the released Parquet writer produced.

| Measure | `iati` command | Experiment with the engine |
| --- | --- | --- |
| Packages compiled | 121 | 219 |
| Cold release build, 12 cores | 29 s | 154 s, 1,600 processor seconds |
| Largest single compiler process, release build | 0.7 GB | 3.0 GB |
| Distribution build, with its largest process | 26 s | 141 s, 9.0 GB |
| Stripped executable | 11.1 MB in 0.3.0, 9.3 MB when the engine was measured | 76.8 MB |
| Arrow and Parquet version | 57.3.3 | 60.2.0 |
| Minimum Rust | 1.95 | 1.95.0 declared by the engine |

Both link only system libraries. All figures are from one Apple M6 laptop in ordinary use.

**Correctness.** The engine returned the same counts and exact sums as `iati totals` for all 3,093 type, year and currency groups of the 11.6 million transaction snapshot.

**Speed.** The query took 0.50 to 0.57 s inside the engine across five runs. That is the same range as DuckDB and Polars, not faster. The whole process took 1.5 to 1.7 s, because listing 52,635 small files in five tables costs more than the query. Peak memory was 575 MB.

**Pushdown works.** For disbursements since 2024 the executed plan read 4 of the 20 transaction columns. File statistics skipped 4,170 of 10,350 files and 1,050 of 6,170 row groups before any row was decoded, and 80 MB was read. Row-level filtering inside Parquet pages is off by default in this engine.

**The memory limit needs tuning.** Sorting all 11.6 million transactions took 1.6 s and 2.4 GB with no limit. With a 1,024 MB limit and four partitions it finished in 2.4 s after spilling 1,011 MB to disk in eight files. The process still peaked at 1.8 GB, because the limit covers tracked operators and not every allocation. Limits of 128, 256 and 512 MB failed with `ResourcesExhausted` in the merge step, and so did 1,536 MB at twelve partitions. A small limit stops the query. It does not slow it down gracefully.

**Version alignment.** The experiment reads files, so the two Arrow versions never meet. Passing batches in memory would need the same Arrow major version on both sides, three versions ahead of the workspace today.

What it would add: SQL from one executable with no Python or DuckDB, a memory limit with spilling, and a place to put domain functions. What it costs is in the table: five times the build, eight times the executable. The engine also ships breaking major versions several times a year, each tied to an Arrow version, so embedding it in the libraries would tie every crate's Arrow upgrade to the engine's.

### C. A query compiler for IATI

The idea is a small typed request, compiled to an engine's plan, so the domain rules are applied by construction.

| The request says | The compiler guarantees |
| --- | --- |
| Transaction type | Plans, budgets, disbursements and expenditure are never mixed |
| Period | Taken from the transaction date. The value date only selects a rate. |
| Break down by recipient or sector | Reads the shares table, so each payment is divided once |
| Keep activities in these sectors | A semi-join, so a payment with two matching sectors counts once |
| Native or converted | Currencies are never added together. Unpriced payments are counted, not dropped. |

The experiment's `totals` command is that compiler in about 100 lines. It builds a DataFusion logical plan from the request, runs it, and can also print the plan as DuckDB or PostgreSQL SQL.

| Check | Result |
| --- | --- |
| Sample, type 3 by year and currency | The five documented rows |
| Sample, keep sectors 11110 and 11120 | Three rows. Each payment counted once although one activity matches both codes. |
| Sample, by recipient, converted to USD | Kenya 2020 is USD 111.309417511424, the hand-checked value |
| Sample, by sector | Eight rows, each code within its code list |
| Full snapshot, type 3 by recipient | 31,187 groups, identical counts and sums to `iati totals --type 3 --by recipient` read from 12 GB of XML |
| Time for that request | 2.0 s inside the engine and 1.9 GB at peak. The XML route took 16.4 s and 274 MB on the same busy machine, and 8.7 s at a quieter moment. |
| Plan printed as DuckDB SQL, run in DuckDB 2.0.1 | The engine's rows for the sector filter and for both breakdowns |
| Plan printed as PostgreSQL SQL, run in PostgreSQL 16.2 | The engine's rows for all three |

Counting a payment once costs the engine most of that time and memory. A payment can have two parts in one group, so the plan first adds the parts of each transaction and then counts transactions. An earlier plan that counted parts answered in 0.56 s. The command does the same work in one pass, because a transaction's rows arrive together.

Two results argue for caution. With the type filter placed under the sector semi-join, the engine ran the plan correctly but version 56.0.0 printed SQL without that filter, and DuckDB returned an extra expenditure row. Moving the filter above the join fixed the printed text. The two-step breakdown met the same printer: it left the whole first step out and wrote SQL that names a column it never defines. Giving that step a name fixed the text. **Generated SQL is only as good as its tests.** A general plan printer is a convenience here and each rendered dialect needs the expected answers run against it.

The cross-check also found defects in the command. A real publication uses the recipient code `1027 - Eastern Africa, Regional`. The command's CSV wrote it without quotes, and gave undeclared and unresolved amounts the same key. Both are fixed and tested.

An independent review then found that the command and the experiment agreed on a wrong grouping. Both totalled a code without its code list, and on the full snapshot 243 of 30,932 recipient groups mixed codes from two lists. Both also counted the parts of a payment and called them transactions. The command, the experiment and the tests now group a code within its list and count a payment once. **Two implementations that agree can share a mistake.** The agreement that matters is with an answer worked out by hand, which is what the synthetic expectations provide.

The same request language already exists in the `iati totals` flags, which compile to a streaming pass over XML. So the valuable part of the idea is **the request type and its rules, not a new language or engine**.

0.3.0 acts on that. `iati_transform::request::Request` holds the question and its five rules. `Request::group` places each row as XML is read, and `Request::sql` writes the statement for DuckDB or PostgreSQL by hand, with no plan printer. [engines.py](../scripts/engines.py) calculates the expected answer from the XML with separate Python code and requires it of the XML reader, the DuckDB module, the DuckDB program and PostgreSQL: 48 questions on each of six datasets, including converted amounts, padded codes and an amount small enough to expose the division rule. A deliberately wrong rounding rule fails the check.

## Recommendation

1. **Done in 0.3.0.** Design A. The command is published and its executables are attached to the release. This moves the first-answer time for non-programmers from "install a compiler" to seconds: 0.3 to 2.0 s from the public download on the six machines tried.
2. **Done in 0.3.0.** The typed request is a small library type shared by `iati totals` and `iati sql`. It renders SQL text for DuckDB and PostgreSQL, so an analyst can ask for the correct query. This needs no engine dependency.
3. **Later, on evidence.** Offer the embedded engine as a separate optional package, for example `iati query`, built against the dataset files. Keep it out of the library crates and out of the default command.

### Boundaries

| Piece | Owns | Must not depend on |
| --- | --- | --- |
| `iati-types`, `iati-xml`, `iati-transform`, `iati-fx` | Reading, exact money, the shares policy, the typed request and its SQL text | Arrow, any engine |
| `iati-arrow` | Table schemas, keys, Arrow batches, Parquet writing | Any engine, `clap` |
| `iati-crates` | The convenient Rust API over the specialists, behind features | Anything by default beyond XML and totals |
| `iati-cli` | Files, staging, the manifest, replay, file lists and load scripts for engines, exit codes | Any engine |
| A future query package | An optional embedded engine | Nothing above needs it |

`iati-arrow` is the right shared schema layer. Its `view::Table` describes every column once, and the command, the documentation, the Parquet metadata and the PostgreSQL loader all read from it.

### What would change this

- **People without Python or DuckDB ask for ad hoc SQL.** A usability study or issues from researchers would justify the embedded engine.
- **Rules that SQL text cannot carry.** If correct answers need functions an external engine lacks, a domain function inside an engine becomes worth its cost.
- **A service or browser needs in-process queries.** Then the engine is a requirement and the size matters less.
- **Datasets outgrow memory in external engines.** The spill test above shows the embedded engine is not yet an easy answer to that either.
- **The engine's cost falls.** A much smaller build or a stable Arrow alignment would lower the bar.

## Inputs

The command reads local files. That keeps the first run offline and the answer reproducible.

- **Bulk Data Service snapshots.** `iati-bulk` already verifies an archive and syncs publications to a directory. The command can read that directory today. A future `iati fetch` could run the sync and record the index revision in the manifest. It should be an explicit step that needs the network.
- **Datastore JSON.** `iati-json` decodes the Datastore's nested rows into the same types. A page of results is not a complete publication, so an export from it must record the query and mark the dataset as a selection, not a snapshot.

Both reuse the same path after reading: occurrences into `view::Builder`, staged files, one manifest.

## Distribution

| Route | Reaches | State in 0.3.0 | Tested by |
| --- | --- | --- | --- |
| Executables attached to a GitHub release, for Linux on x86-64 and ARM, macOS on Apple silicon and Intel, and Windows on x86-64 | Everyone, with no toolchain | Attached to the 0.3.0 release. CI builds each one on its own platform. The Linux files are static, and the Windows file carries its C runtime. | `scripts/dist.py check` inspects how each file is linked and runs it. `scripts/onboard.sh archive` installs it on a second machine with no compiler on the path, and then from the public address on each of the five platforms. |
| `cargo install iati-cli` | Rust users | On crates.io since 0.3.0, published with the libraries | `scripts/rehearse.py` installs the packaged crate offline and checks its first answer. `scripts/onboard.sh crate` installs the published package and does the same. |
| A Python wheel that carries the executable | `pip` and `uvx` users, who are most analysts | Built from the same executables and attached to the 0.3.0 release. No package index carries it. | `scripts/onboard.sh wheel` and `uvx` from the public address on five platforms |
| `cargo binstall iati-cli` | Rust users who want the prebuilt file | Not started | |
| Homebrew tap, winget | Desktops | Not started | |

The executable started in 0.10 to 0.15 s the first time and under 0.01 s after that. It needs no configuration and writes its own sample. From the public 0.3.0 release, downloading it, checking it and reaching a first correct answer took 0.3 to 2.0 s. The [benchmark report](benchmarks.md#from-the-public-030-release) gives each platform and route.

**Publication stays with the owner.** The [workflow](../.github/workflows/cli.yml) builds, tests and can record build provenance for the owner's own request on `main`. It holds no registry or release credential. The owner downloads the set, runs `python3 -B scripts/dist.py verify`, and uploads it to the release for the `iati-cli` tag. [releasing.md](releasing.md) gives the steps.

Three limits remain. No code-signing identity for macOS or Windows is in use, so the files carry checksums and provenance and no vendor signature. The name `iati` on PyPI belongs to another project and `iati-cli` is unregistered there, so the wheels are installed from the release address and no index name is claimed. The static Linux build uses the musl allocator, whose cost under many threads has not been measured against a glibc build.
