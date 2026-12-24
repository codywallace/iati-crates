# Benchmark report

Measured from 22 to 24 December 2026. The [benchmark suite](../benchmarks/README.md) reproduces every table here, and [benchmarks/results](../benchmarks/results) holds the raw results.

**Each section says which build it describes.** The measurements of 22 December used the source that followed the 0.2.0 release, before the changes that became 0.3.0. That build wrote stable file names, refused UTF-16 input and had no recovery for single records. On 23 December the one-million-transaction comparison, the real snapshot and the first-answer journeys were repeated with 0.3.0, the journeys from the published packages and executables.

This report compares IATI Crates with [IATI Tables](https://github.com/IATI/iati-tables), the [Country Development Finance Data](https://github.com/iati-data-access/data-backend) flattener and [IATI.cloud](https://github.com/zimmerman-team/IATI.cloud). Each tool read the same files and had its answer checked against independently calculated totals before any time was compared.

## What the measurements show

- **Every answer was checked before any time was compared.** On synthetic publications with independently calculated totals, all four tools gave the expected answer at 100,000 and at 1,000,000 transactions. IATI Crates and IATI Tables matched to the last digit.
- **IATI Crates did the comparable job with far less processor time.** The table gives the two sizes. Elapsed times are in the sections below.

| Same job | Against | Processor time, 100,000 transactions | Processor time, 1,000,000 transactions | The same with 0.3.0 |
| --- | --- | ---: | ---: | ---: |
| XML into typed PostgreSQL tables | IATI Tables | 8.0 times less | 8.3 times less | 7.1 times less |
| XML into analysis files with US dollars by recipient and sector | CDFD flattener | 18 times less | 15 times less | 12 times less |
| XML into a running query server | IATI.cloud | 22 times less | 23 times less | 25 times less |

- **The ratios move with the machine.** A second 0.3.0 run under heavy load gave 8.1, 20 and 20. The comparators' processor time rose with the load and IATI Crates' did not. Read each ratio as a range: 7 to 8, 12 to 20 and 20 to 25.
- **Elapsed time depends on the route.** Writing files was 118 to 150 times faster than the flattener, and 121 times with 0.3.0, mostly because IATI Crates used twelve cores. Loading PostgreSQL was 3.5 to 4.1 times faster than IATI Tables, and 3.1 times with 0.3.0. That figure moves most, because the database does most of the waiting.
- **0.3.0 costs what the earlier build cost.** On the same million transactions each command that needs no server used between 0.97 and 1.02 times the earlier build's processor time. The released executable and a local build of the same source wrote identical files.
- **Without a database the first answer is immediate.** `iati totals` read a million transactions of XML in 0.27 s, 0.22 s with 0.3.0, and a real 12 GB snapshot in about 9 s with 209 MB of memory. An unchanged dataset is recognised by checksum, in 0.1 s for a million transactions and 3.3 s for the snapshot, and nothing is counted twice.
- **On real publications the grouped answers agree where the tools read the same files.** On a 327-publication sample, IATI Tables and IATI Crates counted the same 365,419 transactions in the 314 files both accepted, group by group across 748 groups of type, year and currency. 734 of those sums were identical and 14 differed by at most 7 × 10⁻¹⁰. IATI Tables and IATI.cloud also loaded 447 transactions from files that IATI Crates refused. The flattener's sums matched for every activity it wrote. These compare grouped counts and sums. None of them compares one transaction with another.
- **IATI Crates is behind in several ways.** Its PostgreSQL tables are about six times larger than IATI Tables'. IATI.cloud's index answers a repeated server query faster than those tables. It refuses 3.6% of real publications whole, mostly version 1 files that IATI Tables and IATI.cloud read. It has no hosted service. Its executables carry no vendor signature and its wheels are on no package index. [The list](#where-iati-crates-is-behind) is longer.
- **From the public 0.3.0 release, a first correct answer took under eight seconds without a compiler** on Linux, macOS and Windows: 0.3 to 2.0 s from the archive, 2.0 to 7.7 s with pip and 0.3 to 1.5 s with uvx, each including the download and its checksum. The targets are five minutes and, later, one minute.
- **`cargo install iati-cli` is the slow route.** It took 33 and 43 s on the laptop used here and 59 to 415 s on GitHub's hosted runners. It met five minutes on four of the five runner types and missed it on the Intel macOS runner in all three runs.
- **Three builds were measured.** With the source before 0.3.0, the 100,000 transaction run, the first real snapshot table and the real-publication sample used the final build of 22 December, and the first 1,000,000 transaction run and the first-query journeys used the build before its last review fixes. Run side by side on the regression workloads, those two differed by 1 to 3% in processor time. Everything dated 23 December used 0.3.0.

## How to read the numbers

- **One laptop, in use.** An Apple M6 with 12 cores and 32 GB, macOS 27.3, Rust 1.100.1. Other programs were running throughout, and each table gives the load average. Treat every figure as one machine's result. The ranges show how much the runs moved.
- **Median and range.** Each command ran once unmeasured, then in rotating order for the stated number of rounds. Tables give the median elapsed time and the fastest and slowest run.
- **Processor seconds** add a command's own processes to the servers that did part of its work. They are the fairer measure of work done, because elapsed time rewards using more cores.
- **Memory** is the largest single process. Servers are listed apart because their processes share pages.
- **Synthetic input.** The corpus is valid, tidy IATI 2.03 from [synthetic.py](../benchmarks/synthetic.py). Real publications are messier. See [limits](#limits).

## What each tool was asked to do

A ratio means something only when two tools did the same job. This table says what each timed command read and wrote, and what was checked.

| Command | Reads | Leaves behind | Answer checked against the generator's totals |
| --- | --- | --- | --- |
| `crates-totals` | XML | Totals by type, year and currency on standard output | Counts and sums exact |
| `crates-export` | XML | Five Parquet tables and a manifest | DuckDB, Polars and PyArrow agree with the manifest and with `crates-totals` |
| `crates-export-priced` | XML and monthly rates | The same, with US dollar amounts and a valuation for every transaction | Converted totals and converted shares by recipient |
| `crates-export-full` | XML and monthly rates | The priced tables and the full-model `nodes`, `fields` and `money` | |
| `crates-postgres` | XML and monthly rates | The priced full export, then every table in PostgreSQL with its key | Counts and sums exact in SQL |
| `crates-replay` | Unchanged XML | Nothing rewritten | |
| `crates-refresh` | One changed publication of the corpus | That publication's files replaced | Revised totals exact, files verified |
| `iati-tables` | The same XML through a local registry copy | Its PostgreSQL tables | Counts and sums exact in SQL |
| `cdfd-flatten` | XML and the same rates in its own format | CSV files by country with US dollar columns | Sums for types 1 to 4. Its rows cannot count transactions. |
| `iati-cloud-index` | XML | Solr documents for activities and transactions | Disbursement counts exact, sums within floating point error |
| `iati-cloud-refresh` | One changed publication | That dataset indexed again | The same, after the change |

Three pairs do comparable work and have matching, validated answers. Only those get a ratio.

| Work | IATI Crates command | Comparator |
| --- | --- | --- |
| XML into typed PostgreSQL tables that answer the question | `crates-postgres` | `iati-tables` |
| XML into analysis files with US dollar amounts divided by recipient and sector | `crates-export-priced` | `cdfd-flatten` |
| XML into a running query server | `crates-postgres` | `iati-cloud-index` |

`crates-postgres` does more than either comparator it is paired with: it prices every transaction and loads the complete model. The ratios against it are therefore on the cautious side. No ratio is given for a refresh, because replacing files and reindexing a search server are different jobs.

## 100,000 transactions

Twenty publications, 5,000 activities and 21.2 MB of XML. Five measured rounds after one warm-up. The load average was 10.4 before and 12.6 after.

| Command | Median s | Range s | Processor s | Processor s per million | Peak process MB | Process tree MB | Servers MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `crates-totals` | 0.040 | 0.036 to 0.053 | 0.27 | 2.7 | 40 |  |  |
| `crates-export` | 0.075 | 0.073 to 0.096 | 0.55 | 5.5 | 192 |  |  |
| `crates-export-priced` | 0.112 | 0.100 to 0.122 | 0.85 | 8.5 | 242 |  |  |
| `crates-export-full` | 0.224 | 0.221 to 0.247 | 1.73 | 17.3 | 296 | 296 |  |
| `crates-postgres` | 5.344 | 2.205 to 9.618 | 5.53 | 55.3 | 331 | 332 | 854 |
| `crates-replay` | 0.016 | 0.014 to 0.034 | 0.06 | 0.6 | 21 |  |  |
| `crates-refresh` | 0.029 | 0.028 to 0.052 | 0.08 | 0.8 | 36 |  |  |
| `iati-tables` | 18.710 | 18.420 to 47.752 | 44.43 | 444.3 | 193 | 651 | 1,111 |
| `cdfd-flatten` | 13.178 | 12.752 to 24.806 | 15.41 | 154.1 | 148 | 150 |  |
| `iati-cloud-index` | 21.827 | 17.822 to 22.831 | 123.88 | 1238.8 | 163 | 4,278 | 2,756 |
| `iati-cloud-refresh` | 4.408 | 3.448 to 5.808 | 4.68 | 46.8 | 156 | 426 | 2,764 |

### Like for like

| Work | IATI Crates | Comparator | Elapsed | Processor time |
| --- | ---: | ---: | ---: | ---: |
| XML into typed PostgreSQL tables | 5.34 s | IATI Tables, 18.7 s | 3.5 times faster | 5.5 s against 44.4 s, 8.0 times less |
| XML into analysis files with US dollars by recipient and sector | 0.112 s | CDFD flattener, 13.2 s | 118 times faster | 0.85 s against 15.4 s, 18 times less |
| XML into a running query server | 5.34 s | IATI.cloud, 21.8 s | 4.1 times faster | 5.5 s against 124 s, 22 times less |

- **Processor time is the like-for-like figure.** Elapsed time flatters IATI Crates in the second row, because it used twelve cores and the flattener ran as one process: 18 times less work, not 118.
- **The elapsed time of the PostgreSQL route is not stable.** Its five runs took 9.6, 5.3, 2.3, 2.2 and 7.2 s, in that order. IATI Tables took 47.8 s in the first round and 18.4 to 22.3 s afterwards, so the machine was disturbed at the start. An earlier run of this suite, on the build before the review fixes, had a median of 2.37 s for the same 5.4 processor seconds. The command itself takes 0.2 s of the route. The rest is PostgreSQL writing 1.8 million rows, which waits on the disk and on whatever else the machine is doing. Read the first and third rows as 8 and 22 times less processor time, and as several times faster in elapsed time.

### Every answer was checked first

| Output | Groups | Transaction counts | Largest difference in any amount |
| --- | ---: | --- | ---: |
| `iati totals` from XML | 450 | Exact | 0 |
| `iati totals --by recipient` | 11,807 | Not in the expectation | 0 |
| `iati totals --to USD` | 45 | Exact | 3.8 × 10⁻¹¹ |
| `iati totals --by recipient --to USD` | 1,395 | Not in the expectation | 3.4 × 10⁻¹⁰ |
| Exported Parquet in DuckDB, Polars and PyArrow | 450 | Exact in each | 0 |
| The same rows in PostgreSQL | 450 | Exact | 0 |
| After one publication changed | 450 | Exact | 0 |
| IATI Tables, by SQL | 450 | Exact | 0 |
| CDFD flattener, types 1 to 4 | 360 | Cannot be counted | 4.4 × 10⁻¹⁰ |
| CDFD flattener, US dollars by recipient | 1,116 | Cannot be counted | 1.6 × 10⁻¹⁰ |
| IATI.cloud, disbursements | 90 | Exact | 4.4 × 10⁻⁸ |
| IATI.cloud after one publication changed | 90 | Exact | 4.0 × 10⁻⁸ |

- **Exact means exact.** Native-currency sums from IATI Crates and IATI Tables matched the generator to the last digit.
- **Converted amounts** are stored at twelve decimal places, so sums differ from the generator's 28-digit arithmetic in the tenth place.
- **The flattener splits a transaction into rows** by country and sector and keeps no transaction key, so its rows can be summed and not counted. It reports types 1 to 4.
- **IATI.cloud stores amounts as floating point**, which accounts for its differences. It was asked for disbursements only.
- **IATI Tables needed a join** in the checking query to apply each activity's default currency.

### Asking the question afterwards

| Where the data sits | First query | Repeat, median of 20 |
| --- | ---: | ---: |
| Parquet files, DuckDB 2.0.1 | 98 ms | 2.2 ms |
| Parquet files, Polars 2.2.0 | 129 ms | 1.6 ms |
| Parquet files, PyArrow 27.0.0 | 75 ms | 2.5 ms |
| PostgreSQL 16.2, loaded by IATI Crates | 26 ms | 15.8 ms |
| PostgreSQL 16.2, loaded by IATI Tables | | 23.1 ms |
| Solr 9.8.1, indexed by IATI.cloud, disbursements only | 13.7 ms | 7.1 ms |

The first query over Parquet includes listing and opening the files in a new session. The servers were already running. Every route is interactive at this size, and **IATI.cloud's index answers a repeated server query fastest**.

### What is stored

| Output | On disk |
| --- | ---: |
| The XML corpus | 22.8 MB |
| IATI Crates Parquet, five tables | 7.2 MB |
| The same with US dollar amounts and valuations | 15.2 MB |
| The same with the full model | 21.0 MB |
| IATI Crates rows in PostgreSQL, 1,798,764 rows | 544 MB |
| IATI Tables in PostgreSQL, about 475,000 rows | 95 MB |
| CDFD flattener CSV | 273 MB |
| IATI.cloud Solr index | 136 MB |

**IATI Crates is the largest in PostgreSQL by a wide margin.** Its full-model `nodes` and `fields` tables hold one row for every element and value, where IATI Tables writes purpose-built columns. The row count for IATI Tables is PostgreSQL's own statistic. The Solr figure depends on when the index last merged its segments. An earlier run measured 95 MB.

### After one publication changes

| Command | Elapsed | What happened |
| --- | ---: | --- |
| `crates-replay`, nothing changed | 0.016 s | Twenty checksums matched. Nothing was rewritten. |
| `crates-refresh` | 0.029 s | One publication's files replaced, nineteen left alone. Revised totals exact. |
| `iati-cloud-refresh` | 4.4 s, from 3.4 to 5.8 | The changed dataset indexed again. Revised totals within 4 × 10⁻⁸. |

IATI.cloud's own helper for local files names a dataset by a hash of its content, so a changed file was indexed beside its old copy and counted twice. The wrapper gives each dataset a stable name, as a registry identifier would. The suite found no incremental mode in the IATI Tables and flattener stages it runs, so no refresh is timed for them. Loading the refreshed files into PostgreSQL is not timed either.

## 1,000,000 transactions

Two hundred publications, 50,000 activities and 212 MB of XML. Three measured rounds after one warm-up. The load average was 24.4 before and 24.3 after, so the machine was busier than for the smaller run. This run used the build before the last review fixes, which the regression workloads put within 3% of the final one.

| Command | Median s | Range s | Processor s | Processor s per million | Peak process MB | Process tree MB | Servers MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `crates-totals` | 0.271 | 0.239 to 0.279 | 2.39 | 2.4 | 46 | 46 |  |
| `crates-export` | 0.562 | 0.515 to 0.569 | 5.20 | 5.2 | 245 | 245 |  |
| `crates-export-priced` | 0.839 | 0.826 to 0.912 | 8.36 | 8.4 | 288 | 288 |  |
| `crates-export-full` | 1.762 | 1.538 to 1.767 | 16.69 | 16.7 | 360 | 360 |  |
| `crates-postgres` | 52.590 | 35.049 to 62.625 | 57.50 | 57.5 | 637 | 638 | 962 |
| `crates-replay` | 0.102 | 0.088 to 0.163 | 0.56 | 0.6 | 32 |  |  |
| `crates-refresh` | 0.079 | 0.076 to 0.142 | 0.56 | 0.6 | 52 |  |  |
| `iati-tables` | 217.248 | 159.258 to 242.690 | 475.75 | 475.8 | 191 | 679 | 1,592 |
| `cdfd-flatten` | 125.483 | 110.235 to 160.052 | 121.82 | 121.8 | 148 | 150 |  |
| `iati-cloud-index` | 251.356 | 241.349 to 288.563 | 1351.01 | 1351.0 | 166 | 4,374 | 3,106 |
| `iati-cloud-refresh` | 5.991 | 4.525 to 10.613 | 4.86 | 4.9 | 156 | 428 | 2,980 |

### Like for like at this size

| Work | IATI Crates | Comparator | Elapsed | Processor time |
| --- | ---: | ---: | ---: | ---: |
| XML into typed PostgreSQL tables | 52.6 s | IATI Tables, 217 s | 4.1 times faster | 57.5 s against 476 s, 8.3 times less |
| XML into analysis files with US dollars by recipient and sector | 0.84 s | CDFD flattener, 125 s | 150 times faster | 8.4 s against 122 s, 15 times less |
| XML into a running query server | 52.6 s | IATI.cloud, 251 s | 4.8 times faster | 57.5 s against 1,351 s, 23 times less |

- **Processor time per transaction held steady** for every tool between the two sizes. IATI Crates used 2.4 to 2.7 processor seconds per million transactions for totals and 5.2 to 5.5 for the export.
- **The database sets the pace of the PostgreSQL route.** Reading XML and writing Parquet took under two seconds of the 52.6. The rest was PostgreSQL copying 18 million rows, most of them the full model, and that step ran close to one core's pace. The elapsed lead over IATI Tables was 4.1 times here. At 100,000 transactions it was 3.5 times in the run above and 8.5 times in an earlier one. The processor-time lead was 8 times in all three.
- **Memory stayed bounded.** The export peaked at 245 MB for ten times the input that needed 192 MB.

### The checks at this size

| Output | Groups | Transaction counts | Largest difference in any amount |
| --- | ---: | --- | ---: |
| `iati totals` from XML | 450 | Exact | 0 |
| `iati totals --by recipient` | 13,878 | Not in the expectation | 0 |
| `iati totals --to USD` | 45 | Exact | 1.3 × 10⁻¹⁰ |
| `iati totals --by recipient --to USD` | 1,395 | Not in the expectation | 3.3 × 10⁻⁹ |
| Exported Parquet in DuckDB, Polars and PyArrow | 450 | Exact in each | 0 |
| The same rows in PostgreSQL | 450 | Exact | 0 |
| After one publication changed | 450 | Exact | 0 |
| IATI Tables, by SQL | 450 | Exact | 0 |
| CDFD flattener, types 1 to 4 | 360 | Cannot be counted | 3.3 × 10⁻⁹ |
| CDFD flattener, US dollars by recipient | 1,116 | Cannot be counted | 1.2 × 10⁻⁹ |
| IATI.cloud, disbursements | 90 | Exact | 1.1 × 10⁻⁶ |
| IATI.cloud after one publication changed | 90 | Exact | 1.3 × 10⁻⁶ |

**One check failed on the first pass, and the fault was in the check.** Two of IATI.cloud's 90 sums differed from the expectation by 1.4 × 10⁻⁶ on totals near 240 million, against a limit of 10⁻⁶. That is the sixteenth significant digit, where binary floating point ends. The limit had been chosen for the smaller corpus and did not grow with the sums. Every synthetic amount has two decimal places, so one wrong transaction moves a sum by at least 0.01. The limit for a floating point store is now 0.001, a tenth of that. The checks were repeated on the stored outputs and IATI.cloud's index was built again. Nothing was timed again. Every count was exact both times.

### Asking the question at this size

| Where the data sits | First query | Repeat, median of 20 |
| --- | ---: | ---: |
| Parquet files, DuckDB 2.0.1 | 140 ms | 11.7 ms |
| Parquet files, Polars 2.2.0 | 138 ms | 7.3 ms |
| Parquet files, PyArrow 27.0.0 | 161 ms | 20.7 ms |
| PostgreSQL 16.2, loaded by IATI Crates | 352 ms | 241 ms |
| PostgreSQL 16.2, loaded by IATI Tables | | 265 ms |
| Solr 9.8.1, indexed by IATI.cloud, disbursements only | 88 ms | 67 ms |

Ten times the data cost the Parquet readers three to seven times the repeat time. Both PostgreSQL routes slowed to a quarter of a second, and Solr to 67 ms. **At this size a query over the Parquet files is the fastest route**, and it needs no server.

### What is stored at this size

| Output | On disk |
| --- | ---: |
| The XML corpus | 215 MB |
| IATI Crates Parquet, five tables | 72 MB |
| The same with US dollar amounts and valuations | 152 MB |
| The same with the full model | 210 MB |
| IATI Crates rows in PostgreSQL, 17,984,475 rows | 5.5 GB |
| IATI Tables in PostgreSQL, about 4,750,000 rows | 932 MB |
| CDFD flattener CSV | 2.9 GB |
| IATI.cloud Solr index | 828 MB |

### A refresh at this size

| Command | Elapsed | What happened |
| --- | ---: | --- |
| `crates-replay`, nothing changed | 0.10 s | Two hundred checksums matched. Nothing was rewritten. |
| `crates-refresh` | 0.08 s | One publication's files replaced, 199 left alone. Revised totals exact. `iati verify` matched 1,000 files and 4,687,641 rows. |
| `iati-cloud-refresh` | 6.0 s, from 4.5 to 10.6 | The changed dataset indexed again. Revised totals within 1.3 × 10⁻⁶. |

## 1,000,000 transactions with 0.3.0

The same two hundred publications, measured again on 23 December 2026 with a `dist` build of the 0.3.0 release source made on this machine. Three measured rounds after one warm-up. Everything above this section describes the earlier build.

**The comparison was run twice, and both runs are kept.** During the first, another workload held the load average between 16 and 20, and most elapsed times roughly doubled. The second began at a load average of 3.3 and is the one tabulated here. [M-0.3.0](../benchmarks/results/M-0.3.0) holds its raw results and [M-0.3.0-loaded](../benchmarks/results/M-0.3.0-loaded) holds the first run's.

| Command | Median s | Range s | Processor s | Processor s per million | Peak process MB | Process tree MB | Servers MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `crates-totals` | 0.223 | 0.220 to 0.263 | 2.38 | 2.4 | 50 | 50 |  |
| `crates-export` | 0.559 | 0.524 to 0.599 | 5.18 | 5.2 | 230 | 230 |  |
| `crates-export-priced` | 0.839 | 0.812 to 0.886 | 8.29 | 8.3 | 281 | 281 |  |
| `crates-export-full` | 1.629 | 1.615 to 1.655 | 16.96 | 17.0 | 365 | 363 |  |
| `crates-postgres` | 49.346 | 33.156 to 50.788 | 52.96 | 53.0 | 618 | 615 | 965 |
| `crates-replay` | 0.078 | 0.071 to 0.093 | 0.54 | 0.5 | 33 |  |  |
| `crates-refresh` | 0.082 | 0.081 to 0.090 | 0.55 | 0.6 | 54 |  |  |
| `iati-tables` | 155.224 | 139.388 to 193.318 | 374.07 | 374.1 | 192 | 670 | 1,436 |
| `cdfd-flatten` | 101.299 | 100.338 to 144.123 | 103.52 | 103.5 | 148 | 151 |  |
| `iati-cloud-index` | 201.885 | 190.917 to 253.492 | 1314.41 | 1314.4 | 164 | 4,387 | 3,267 |
| `iati-cloud-refresh` | 4.436 | 3.406 to 5.893 | 4.62 | 4.6 | 156 | 427 | 3,221 |

The load average was 3.3 before and 17.7 after. Sampled each minute, it was between 3 and 13 for most of the run and rose to between 19 and 36 once in each round, while IATI.cloud indexed with twelve workers.

### Like for like with 0.3.0

| Work | IATI Crates | Comparator | Elapsed | Processor time | In the loaded run |
| --- | ---: | ---: | ---: | ---: | ---: |
| XML into typed PostgreSQL tables | 49.3 s | IATI Tables, 155 s | 3.1 times faster | 53.0 s against 374 s, 7.1 times less | 2.7 times faster, 8.1 times less |
| XML into analysis files with US dollars by recipient and sector | 0.84 s | CDFD flattener, 101 s | 121 times faster | 8.3 s against 104 s, 12 times less | 204 times faster, 20 times less |
| XML into a running query server | 49.3 s | IATI.cloud, 202 s | 4.1 times faster | 53.0 s against 1,314 s, 25 times less | 2.3 times faster, 20 times less |

- **Every answer was checked again in both runs, and every check passed.** The groups and counts are those of [the checks above](#the-checks-at-this-size). The largest differences were 0 for IATI Crates from XML, in the three engines and in PostgreSQL, and for IATI Tables. They were 1.3 × 10⁻¹⁰ and 3.3 × 10⁻⁹ for the converted totals, 3.3 × 10⁻⁹ for the flattener, and 1.6 × 10⁻⁶ for IATI.cloud's sums on exact counts, 1.7 × 10⁻⁶ after the changed publication.
- **0.3.0 costs what the earlier build cost.** Each IATI Crates command that needs no server used between 0.97 and 1.02 times the processor time of the first one-million-transaction run, and between 0.96 and 1.08 times in the loaded run. Median elapsed times were 0.22 s against 0.27 s for totals, 0.56 s for the export in both, 0.84 s for the priced export in both and 1.63 s against 1.76 s with the full model.
- **Load moved the comparators' processor time as well as everyone's elapsed time.** IATI Tables used 374 processor seconds in this run and 554 in the loaded one, the flattener 104 and 167, and IATI.cloud 1,314 and 1,379. The priced export used 8.3 and 8.2. The suite does not show why. Across the three one-million-transaction runs in this report the processor-time ratios were 7.1 to 8.3 for PostgreSQL tables, 12 to 20 for analysis files and 20 to 25 for a query server.
- **The elapsed lead over IATI Tables was 3.1 times, where the earlier run showed 4.1.** Both tools were faster on the quieter machine, and IATI Tables gained more: 155 s against 217 s, where the PostgreSQL route took 49 s against 53 s. The database still sets the pace of that route. Reading the XML and writing the files took under two seconds of the 49.
- **A refresh costs the same.** An unchanged dataset was recognised in 0.08 s. With one publication changed, its files were replaced in 0.08 s and 199 publications were left alone. IATI.cloud indexed the changed dataset again in 4.4 s.

### Scope, processes and storage

The tools were timed doing their own whole job. They do not answer the same range of questions, use the same number of processes or keep the same things.

| Timed command | Processes | Question checked | Left on disk |
| --- | --- | --- | ---: |
| `crates-export` and its priced and full variants | One process on twelve threads | Every transaction type with counts: 450 groups of type, year and currency | 72 MB, 152 MB priced, 210 MB with the full model |
| `crates-postgres` | The same export, then a loader on four connections | The same 450 groups, in SQL | 5.5 GB in 17,984,475 rows |
| `iati-tables` | Five processes, its default, and PostgreSQL | The same 450 groups, in SQL | 0.93 GB in about 4,750,000 rows |
| `cdfd-flatten` | One process | Types 1 to 4, sums only: 360 groups. Its rows cannot count transactions | 2.4 GB of CSV |
| `iati-cloud-index` | Twelve workers, Solr and MongoDB | Disbursements only: 90 groups | 0.8 to 1.0 GB of index |

- **Only two tools answered the whole question.** IATI Crates and IATI Tables gave every transaction type with counts. The flattener's check covers four types and cannot count. IATI.cloud's covers disbursements. No tool was asked to do less work because its check read less.
- **Elapsed time rewards processes and processor time does not.** The flattener's one process is why the elapsed ratio against it is ten times its processor-time ratio. Both columns are given for that reason.
- **The PostgreSQL route trades disk space for the complete model.** Of its 5.5 GB, 2.6 GB is the full model in `nodes`, `fields` and `money`: one row for every element and value, which IATI Tables does not keep in that form. The other tables hold 2.9 GB, of which 1.4 GB is the index on each row's key. Without the full model the rows are still three times the size of IATI Tables' 0.93 GB, because every share of a transaction by sector and by recipient is a keyed row of its own. Someone who needs totals should read the 72 MB of Parquet and load nothing.
- **The flattener's CSV holds 2.42 GB in every run.** The 2.9 GB in the earlier table was the space the file system had allocated when that run was measured. The same files took 2.4 GB when measured again a day later.

### Asking the question with 0.3.0

The same engines and servers as [above](#asking-the-question-at-this-size).

| Where the data sits | First query | Repeat, median of 20 | Repeat in the loaded run |
| --- | ---: | ---: | ---: |
| Parquet files, DuckDB | 139 ms | 11.2 ms | 13.9 ms |
| Parquet files, Polars | 152 ms | 6.6 ms | 8.5 ms |
| Parquet files, PyArrow | 198 ms | 19.2 ms | 26.4 ms |
| PostgreSQL, loaded by IATI Crates | 291 ms | 216 ms | 453 ms |
| PostgreSQL, loaded by IATI Tables | | 264 ms | 793 ms |
| Solr, indexed by IATI.cloud, disbursements only | 91 ms | 47.5 ms | 61.9 ms |

The order is unchanged. The Parquet files answer fastest and need no server, and Solr answers a repeated server query faster than the PostgreSQL rows that IATI Crates loaded. Under load the PostgreSQL queries slowed two to three times and the others by a quarter to two fifths.

### The released executable on the same corpus

The comparison used a local build, so the released Apple silicon executable was run beside it afterwards. [M-0.3.0-released](../benchmarks/results/M-0.3.0-released) holds five rounds in rotating order, at a load average of 7 to 17.

| Command | Released executable | Local build | Processor s, released and local |
| --- | ---: | ---: | ---: |
| `iati totals` | 0.235 s | 0.231 s | 2.42 and 2.38 |
| `iati export` | 0.587 s | 0.581 s | 5.14 and 5.24 |
| The same, priced | 0.906 s | 0.883 s | 8.29 and 8.31 |
| The same, with the full model | 1.783 s | 1.744 s | 16.97 and 17.02 |

Both wrote the same totals, byte for byte, and the same content-named files in each export. [The regression check](#a-regression-check), run on the released executable, gave 0.97 to 1.02 times the baseline's processor time and 1.01 to 1.07 times its memory.

## A real snapshot

The [Bulk Data Service](https://bulk-data.iatistandard.org/) snapshot used here holds 13,057 publications in 12 GB of XML. Its archive, `iati-data.zip`, was last modified on 22 December 2026 at 05:35 UTC, is 792,714,756 bytes and has the SHA-256 `ba0f7170043f319e0c9d25db3fa46aaec52b5244c53d335797b5fd762c365ecc`. Only IATI Crates was run on all of it, so this section contains no comparison. The [next section](#real-publications-do-the-tools-agree) runs all four tools on a sample of it.

| Command | Elapsed | Processor time | Peak memory | Result |
| --- | ---: | ---: | ---: | --- |
| `iati totals SNAPSHOT --skip-refused` | 9.2 and 8.3 s | 92 and 94 s | 209 MB | 11,606,856 transactions in 870,753 activities, 3,093 groups |
| `iati totals SNAPSHOT --type 3 --by recipient --skip-refused` | 8.7 s | 99 s | 282 MB | 3,834,505 disbursements in 31,187 groups |
| `iati export SNAPSHOT --out DIR --skip-refused` | 19.8 s | 167 s | 600 MB | 55,985,958 rows in 52,635 files, 859 MB |
| The same export again, nothing changed | 3.3 s | 31 s | 196 MB | 12,537 publications recognised by checksum, none rewritten |
| `iati verify DIR` | 0.55 s | 4.7 s | 94 MB | 52,635 files match the manifest |

- **One run of each on the final build**, two for the first row. The load average rose from 7 to 18 while they ran.
- **520 publications, 4.0%, were refused whole** and named with a reason: 363 are version 1 files, 53 are UTF-16, which the reader does not decode, and 48 lack a required date. The UTF-16 files hold 246 activities and no transactions. The manifest says `"complete": false`. Nothing from a refused file reaches a total.
- **987 amounts** were published with more than twelve decimal places. They are rounded half to even, counted, and their published text is kept.
- **Three transactions** declare no currency. They are totalled apart and never added to a currency.
- **280 transactions carry a type code with a trailing space**, such as `3 `. The code is kept as published, so they form their own groups and `--type 3` does not select them. `--strict` refuses the publication. The [adoption review](adoption.md) records the decision that followed: such a code is shown in quotes and counted, and `--codes trimmed` reads it as `3`.
- **DuckDB, Polars and PyArrow agreed** with the command and with each other on all 3,093 groups, with identical counts and exact sums. First query: 0.73 s, 0.47 s and 0.93 s. Repeat: 0.34 s, 0.22 s and 0.65 s. These engine timings were taken on an earlier export of the same rows.
- **The export is reproducible.** Two builds wrote all 52,635 files with the same checksums.
- **Real files cost more per transaction than the synthetic ones**: about 8 processor seconds per million against 2.5. A real activity carries about 1 KB of XML for each transaction, five times the synthetic corpus.

**Why the other tools were not run on all of it.** Time, on a laptop that was in use. On the sample below IATI Tables took 223 and 287 s in two runs, and IATI.cloud 335 and 421 s, for 344 MB. The whole snapshot is 35 times that, so each would run for two to four hours if it scaled evenly. That is an extrapolation and not a measurement. One command runs all four and compares them:

```sh
bash benchmarks/agree.sh SNAPSHOT_DIR full
```

### The same snapshot with 0.3.0

These runs used the 0.3.0 source on 23 December 2026, one run of each command. The load average rose from 5 to 20 while they ran. The table above describes the earlier build.

| Command | Elapsed | Processor time | Peak memory | Result |
| --- | ---: | ---: | ---: | --- |
| `iati totals SNAPSHOT --skip-refused` | 9.6 s | 96 s | 211 MB | 11,606,873 transactions in 871,009 activities, 3,093 groups |
| The same with `--codes trimmed` | 8.6 s | 97 s | 204 MB | The same transactions in 3,073 groups |
| The same with `--skip-invalid-records` | 9.2 s | 105 s | 210 MB | 11,650,249 transactions in 874,459 activities, 3,133 groups |
| `iati totals SNAPSHOT --type 3 --by recipient --skip-refused` | 8.6 s | 97 s | 307 MB | 3,834,505 disbursements in 31,248 rows |
| `iati export SNAPSHOT --out DIR --skip-refused` | 20.7 s | 167 s | 633 MB | 55,986,630 rows in 52,746 files, 862 MB |
| The same export again, nothing changed | 3.6 s | 31 s | 262 MB | 12,591 publications recognised by checksum, none rewritten |
| `iati verify DIR` | 0.95 s | 4.5 s | 158 MB | 52,746 files match the manifest |

- **466 publications are refused, 3.6%, where the earlier build refused 520.** The 54 now read are 53 UTF-16 files and one whose declaration spells its encoding `utf8`. They add 256 activities and 17 transactions, all of them expenditure in US dollars. Of the 466, 363 are version 1 files and 48 lack a required date.
- **The published 0.2.0 libraries and this source give the same answers.** [versions.sh](../benchmarks/versions.sh) compiles one small program against each and compares them publication by publication. With the legacy option both read the same 10,826 activity publications and agreed on every count and on every strict and lenient total by type, year and currency, for 11,617,103 transactions. This source read the 54 more and refused none that 0.2.0 read. The program reads activities with the library's defaults, so it accepts a slightly different set of publications from the command.
- **987 amounts are rounded and three transactions declare no currency**, as before.
- **The 280 transactions with white space in their type code are now reported.** They are 117 of `1 `, 25 of `2 `, 85 of `3 ` and 53 of `4 `. By default they stay apart in 20 groups, shown in quotes, and the run states the count. With `--codes trimmed` those groups join types 1 to 4. Disbursements gain 85 transactions and EUR 25,503,322.24, and no other figure changes. 202 sector and recipient declarations carry white space in their code and are counted in the same way.
- **`--skip-invalid-records` leaves out 323 records and reads 84 more publications in part.** 382 are still refused. The totals gain 3,450 activities and 43,376 transactions. The command exits with 3, and an export records `omitted_records: 323` and stays `"complete": false`.
- **By recipient, the amounts equal an earlier build's.** Added over code list and basis, all 30,932 groups by type, year, recipient and currency carry the same amounts as that build wrote. The 31,248 rows are 61 more than the table above reports. In 61 pairs of year and currency, payments with no declared recipient and payments whose recipients could not be resolved now have a row each, named in the `basis` column.
- **The export costs a little more than before.** Each export now writes files under new names and lists them in the manifest, which is 32 MB for this snapshot. Recognising an unchanged dataset took 3.6 s against 3.3 s, and verifying took 0.95 s against 0.55 s. Both read that manifest.
- **The released executable reproduces these answers.** The public Apple silicon executable wrote the same bytes as this table's four `iati totals` rows and named the same refused publications. Its export has the same 52,746 files, each with the same name, checksum and row count. The totals took 9.0 to 9.4 s each and the export 24.0 s, at a load average of 6 to 22.

## Real publications: do the tools agree?

Real data has no independently calculated answer, so this section shows agreement and not correctness. It gives no speed ratio, because the tools did not accept the same publications.

[agree.sh](../benchmarks/agree.sh) ran each tool once on 327 publications from the snapshot, 344 MB of XML: every fortieth publication that IATI Crates accepted and every fortieth that it refused, in publisher and file order. IATI Crates read 314 of them and refused 13: eleven version 1 files, one UTF-16 file and one with no version. [files.txt](../benchmarks/results/real/files.txt) lists the sample with checksums and [agreement.txt](../benchmarks/results/real/agreement.txt) is the script's output.

| Compared with `iati totals` | Scope | Compared | Result |
| --- | --- | ---: | --- |
| IATI Tables | The 314 publications both accepted | 748 groups | Every count equal, 365,419 transactions. 734 sums identical and 14 within 7 × 10⁻¹⁰ |
| IATI Tables | All 327 | 770 groups | 730 identical and 14 with the small differences in the row above. 4 shared groups and 22 further groups hold 447 transactions from files IATI Crates refused |
| CDFD flattener, types 1 to 4 | The 20,841 activities it wrote rows for | 77,653 sums by activity, type, year and currency | All equal within 10⁻⁶ |
| CDFD flattener, types 1 to 4 | All 23,231 activities | 585 groups | 362 equal within 10⁻⁶, 118 different and 105 absent, because it left out 2,390 activities with 15,648 transactions |
| IATI.cloud, disbursements | All 327 | 175 groups | 174 equal in count and within 10⁻¹² of the amount. One holds three transactions from a file IATI Crates refused |

- **Three results, kept apart.** *Counts:* for the 314 publications both tools accepted, each of the 748 groups holds the same number of transactions in IATI Tables and in IATI Crates, 365,419 in all. *Sums:* 734 of those groups have identical sums and 14 differ by at most 7 × 10⁻¹⁰, because the two tools keep different digits of the same published amounts, as described below. *Coverage:* 447 further transactions are in files that IATI Crates refused and the other two tools loaded. Equal counts and sums for a group do not show that each transaction in it was read identically, and no transaction was compared with its counterpart.
- **IATI Crates answers less of the corpus, and says so.** IATI Tables and IATI.cloud each loaded 447 transactions from eight of the thirteen refused files. Seven are version 1 and one has no version attribute. IATI Tables translated their type codes and shows 396 without a currency and 45 without a type or a date. IATI.cloud kept the version 1 codes, such as `D` for a disbursement, so a query for type 3 does not find them.
- **The flattener answers a narrower question.** It writes rows for activities it can place. It left out 1,299 activities in one publication that it abandoned on a currency its rates do not hold (`MRO`), 719 with no recipient on the activity, 360 with a region and no country, and 12 others. IATI Crates totals all of them and reports the unplaced ones as `(undeclared)` under `--by recipient`.
- **IATI Crates keeps the published digits.** Eleven of the fourteen small differences come from one publication with 53 amounts such as `1190600.6799999999`. IATI Crates sums the text as published. IATI Tables stores `1190600.68`. The other three come from IATI Crates rounding to twelve decimal places, where it keeps the published text in `exact_amount`.
- **IATI.cloud did not index every dataset in full.** It reported 270 of 327 as indexed, 7 version 1 files as not indexed and 50 as holding no data: 47 organisation files and 3 empty activity files. Its transaction index still held 365,866 transactions, the same number as IATI Tables.
- **One run of each, for scale only:** 0.26 s for `iati totals`, 223 s for IATI Tables, 49 s for the flattener and 335 s for IATI.cloud. An earlier run of the script took 0.32, 287, 60 and 421 s. The work differs as the table shows, so no ratio is drawn.

## Profile, improve, repeat

Each cycle started from a measurement, changed one thing and measured again with the old and new builds interleaved. Outputs had to stay identical.

| Cycle | What the profile showed | Change | Before | After |
| --- | --- | --- | ---: | ---: |
| 1. PostgreSQL load | Every publication deleted by dataset name in every table, on one connection | Record what is stored, skip unchanged publications, delete through the key index, load four publications at once | 3.67 s | 1.73 s |
| 2. `iati totals`, time | 58% reading XML, 34% building all six tables, 15% of it dividing shares with big integers | Build only the tables the question reads. Divide in 128-bit integers when the product fits. | 2.16 s | 1.44 s |
| 2. `iati totals`, memory | One result kept for every publication until the end | Fold each publication in as it finishes | 129 MB | 42 MB |
| 3. `iati export` | 37% reading XML, 33% writing Parquet, 14% SHA-256, 12% building tables | The division and a single-pass XML name check | 3.66 s | 3.26 s |

- **Cycle 1** is 1.8 million rows from the 100,000 transaction dataset, three interleaved rounds. In the suite runs made before and after it, the median of `crates-postgres` fell from 4.31 s to 2.37 s. The final run reported above was more disturbed and is not a third point in that series.
- **Cycles 2 and 3** are one million synthetic transactions on one thread, five interleaved rounds, medians. On twelve threads `iati totals` went from 0.32 s to 0.22 s. Dividing by sector on one thread went from 219 MB to 24 MB.
- **Identical output.** The totals were the same bytes before and after. So were all 1,000 exported Parquet files.
- **On the real snapshot** the same build used 12% less processor time and 42% less memory for totals.

What the profiles say is left:

| Cost | Share of a one-thread export | What would reduce it |
| --- | ---: | --- |
| Reading XML | 37% | Nothing cheap. The profile is flat: tokenising, attribute checks and allocation. |
| Writing Parquet | 33% | Fewer dictionary lookups and statistics on repetitive key columns. Needs care, because the statistics are what lets an engine skip files. |
| SHA-256 | 14% | `sha2` 0.10 hashes in software on ARM. It measured 589 MB/s here against 3,300 MB/s for 0.11. The upgrade touches five released crates, so it is left as a recommendation. |

### A regression check

[regression.py](../benchmarks/regression.py) guards these gains. It checks the command's answer, then runs five workloads on one thread and compares the least-disturbed processor time and the peak memory with [baseline.json](../benchmarks/baseline.json). Processor time is enforced only on the processor that recorded the baseline, with a tolerance of 1.5. Memory is enforced on the same operating system and architecture, with a tolerance of 1.3.

```sh
cargo build --locked --profile dist -p iati-cli
python3 -B benchmarks/regression.py            # compare with the recorded baseline
python3 -B benchmarks/regression.py --update   # record this machine
```

It is not part of `scripts/dev.sh`, because a timing check on a shared machine would fail for reasons that are not regressions.

## What each tool needs to run

| Tool | To run it yourself |
| --- | --- |
| IATI Crates | One executable of 11 to 15 MB, a 4 MB download. No server. An analyst adds DuckDB or Polars if they want SQL or dataframes. |
| IATI Tables | A Python environment of 65 packages and a PostgreSQL server |
| CDFD flattener | A Python environment of 58 packages and a local copy of its reference data |
| IATI.cloud | A Python environment of 78 packages, Solr, a Java runtime and MongoDB. Its servers held about 2.2 GB of memory between runs. |

These are the local installations the suite built. Each of the three projects also runs a hosted service, and **for someone who only needs an answer from a service they trust, a hosted site needs no installation at all**. This report measures running the tools yourself.

## Where IATI Crates is behind

- **PostgreSQL footprint.** 544 MB against 95 MB for IATI Tables at 100,000 transactions, and 5.5 GB against 0.9 GB at a million. The full-model tables are 2.6 GB of that, and the rest is still three times IATI Tables' size.
- **PostgreSQL loading is its slowest step** and far slower than its own Parquet export. At a million transactions it took 48 to 51 of the route's 49 to 53 seconds. At 100,000 its elapsed time ranged from 2.2 to 9.6 s between runs on this machine. Most people querying files will never need it.
- **Memory during export.** It parses twelve files at once and used 242 MB where the single-process flattener used 148 MB. `--jobs` trades time for memory.
- **Repeated queries on a server.** IATI.cloud's Solr index answered in 7.1 ms against 15.8 ms for the PostgreSQL rows IATI Crates loaded, and in 48 to 67 ms against 216 to 453 ms at a million transactions. The Parquet files answered faster than either server at both sizes, but only after a session had opened them.
- **Strictness on real data.** A publication with one unusable record is refused whole unless `--skip-invalid-records` is given. With 0.3.0, 3.6% of a real snapshot is left out by default and 2.9% with that option, and each file is named with its reason. On a sample the other tools loaded 447 transactions, 0.12%, that IATI Crates left out.
- **Version 1 files.** 363 of the 466 refused publications are version 1, which IATI Tables and IATI.cloud read.
- **White space in codes.** A type code published as `3 ` stays apart from `3` unless `--codes trimmed` is given. The run reports how many: 280 transactions on the real snapshot.
- **No hosted service, search or dashboard.** The other three projects each provide one.
- **No signed executable and no package index.** The released programs carry checksums and build provenance and no vendor code signature, so macOS and Windows may warn about a file downloaded with a browser. The wheels are installed by address, because no package index holds them.
- **`cargo install` is slow on a small machine.** It took 59 to 415 s on hosted runners, and over five minutes on the Intel macOS runner all three times.
- **The comparison ran on one platform.** The command is tested, installed and timed in CI on Linux, macOS and Windows. Its speed against the other tools was measured on one Apple silicon laptop.

## Time to first successful query

The flagship onboarding measure is the time from starting an installation in an empty environment to a **correct** answer to one question: total disbursements by year and currency. The target is five minutes, and later one minute.

[ttfsq.py](../benchmarks/ttfsq.py) runs each journey in a new directory that holds its own home, package caches, toolchain and build output, so nothing left by an earlier run can help. The answer is compared with the sample's known rows, and a wrong answer fails the journey.

Two sets of measurements follow. The first was made from a checkout before the release. The second times [the public release](#from-the-public-030-release) with its downloads, and is the one to read for 0.3.0.

### From a checkout, before 0.3.0

- **Already on the machine:** Apple clang 21.0.0 for linking, `curl` and `uv` 0.13.12. Nothing else was reused.
- **Downloaded during the run:** the Rust installer and toolchain, crates from crates.io, Python 3.12 and the DuckDB and Polars wheels. Download time depends on the network and is included.
- **Not timed:** getting the source for the command, and downloading an executable. Neither was in a release when these runs were made.
- **Two complete runs** were made, one before and one after the optimisation work. Both are shown. The load average was 7 when each began. Both ran with the source before 0.3.0, and before the later review fixes to the command, which changed no step of these journeys.

| Journey | Step | Run 1 s | Run 2 s |
| --- | --- | ---: | ---: |
| **Install Rust** | Download the installer | 0.16 | 0.16 |
| | Install the toolchain, minimal profile | 12.21 | 12.71 |
| **Build the command** | `cargo install --locked --path crates/iati-cli`, 121 packages | 32.27 | 25.91 |
| | `iati sample demo` | 0.16 | 0.17 |
| | `iati totals demo --type 3`, the first answer | 0.007 | 0.007 |
| | **First answer, three typed commands** | **32.4** | **26.1** |
| | First Parquet export | 0.009 | 0.009 |
| | Export again, nothing rewritten | 0.006 | 0.006 |
| | Repeat the answer | 0.005 | 0.005 |
| **Released crate in a new Rust project** | `cargo new` | 0.15 | 0.13 |
| | Download dependencies | 2.78 | 2.65 |
| | `cargo run`, the first answer | 3.32 | 2.10 |
| | **First answer, two commands and three file edits** | **6.3** | **4.9** |
| | Repeat the answer | 0.11 | 0.11 |
| | Answer after editing the program | 0.24 | 0.25 |
| **Built executable in an empty directory** | First start | 0.12 | 0.15 |
| | `iati sample demo` | 0.007 | 0.010 |
| | `iati totals demo --type 3`, the first answer | 0.007 | 0.008 |
| | **First answer, two typed commands** | **0.13** | **0.16** |
| **New Python environment over the exported files** | Install Python 3.12 | 2.46 | 2.48 |
| | Create the environment | 0.24 | 0.24 |
| | Install DuckDB 2.0.1 and Polars 2.2.0 | 7.90 | 5.77 |
| | First answer in SQL | 0.87 | 0.65 |
| | **First answer, four typed commands** | **11.5** | **9.1** |
| | Repeat the answer in SQL | 0.10 | 0.06 |
| | The same answer as a lazy dataframe | 1.49 | 1.26 |

### From the public 0.3.0 release

Measured on 23 and 24 December 2026, after the release. [onboard.sh](../scripts/onboard.sh) starts its clock in a new, empty directory. It downloads the file and `SHA256SUMS` from the release's public address, checks the file against the list, installs it, writes the sample and asks the first question. The clock stops when the answer equals the five rows calculated independently from the sample's XML. Outside the clock it confirms the version the program reports and that an export of the sample verifies. Every line below came from a program that reported the release commit.

| Machine | Archive: download, check, unpack | Wheel with pip in a new environment | Wheel with uvx, cold cache | `cargo install iati-cli` |
| --- | ---: | ---: | ---: | ---: |
| Linux x86-64, `ubuntu-24.04` runner | 0.27 to 0.82 s | 1.95 to 3.12 s | 0.30 to 0.69 s | 72, 77 and 91 s |
| Linux ARM64, `ubuntu-24.04-arm` runner | 0.33 to 0.75 s | 2.19 to 3.04 s | 0.39 to 0.62 s | 59, 82 and 82 s |
| macOS Apple silicon, `macos-26` runner | 0.53 to 1.47 s | 3.05 to 4.35 s | 0.73 to 0.95 s | 136, 140 and 171 s |
| macOS Intel, `macos-15-intel` runner | 0.45 to 1.21 s | 4.94 to 7.55 s | 0.76 to 1.26 s | 314, 379 and 415 s |
| Windows x86-64, `windows-2025` runner | 0.83 to 1.97 s | 6.48 to 7.70 s | 1.16 to 1.30 s | 204 and 226 s |
| The laptop used for this report, in use | 1.07 to 1.37 s | 2.02 to 2.38 s | 1.19 to 1.48 s | 33 and 43 s |

- **How many runs.** The archive, pip and uvx routes ran three times in each workflow run, and `cargo install` once. Each runner type has three workflow runs, except Windows, which has two because its job stopped early in the first. The third ran from `main` once the corrected script was there. The laptop ran each of the three routes three times and `cargo install` twice. [onboarding-0.3.0](../benchmarks/results/onboarding-0.3.0) holds every line.
- **Already on the machine, and not timed:** a shell with `curl`, `tar` and a checksum tool for the archive, Python 3.12 for pip, uv 0.13.12 for uvx, and a Rust toolchain for `cargo install`. Cargo's caches were as each machine had them.
- **Every file is checked before it runs.** A download that fails or does not match `SHA256SUMS` stops the route.
- **These are scripted measurements.** No person was timed. A person also reads the instructions, picks the file for their platform and may meet a security prompt for an unsigned program. None of that is in these figures.
- **Windows needed a fix to the script, not to the release.** The first run failed on Windows before any download: the script looked for `curl` on a search path it had already narrowed. The Windows row comes from the two runs of the corrected script. The correction changes nothing that the other machines measure.

The journeys of [ttfsq.py](../benchmarks/ttfsq.py) were also repeated on the laptop with the published package, twice, each in a new directory with its own toolchain and empty caches. The load average was 3 and 13 when they began. [ttfsq-0.3.0-1.json](../benchmarks/results/ttfsq-0.3.0-1.json) and [ttfsq-0.3.0-2.json](../benchmarks/results/ttfsq-0.3.0-2.json) hold every step.

| Journey | Step | Run 1 s | Run 2 s |
| --- | --- | ---: | ---: |
| **Install Rust** | Download the installer and install the toolchain, minimal profile | 13.02 | 18.58 |
| **Install the command** | `cargo install --locked iati-cli` from crates.io | 27.58 | 28.40 |
| | `iati sample demo` | 0.21 | 0.19 |
| | `iati totals demo --type 3`, the first answer | 0.005 | 0.005 |
| | **First answer, three typed commands** | **27.8** | **28.6** |
| **Released crate in a new Rust project** | **First answer, two commands and three file edits** | **4.9** | **4.3** |
| **Released executable in an empty directory** | **First answer, two typed commands** | **0.11** | **0.11** |
| **New Python environment over the exported files** | **First answer in SQL, four typed commands** | **15.5** | **10.3** |

### Against the targets

The target is a correct first answer within five minutes. The later target is one minute.

| Starting point | Route | To a correct first answer | Five minutes | One minute |
| --- | --- | ---: | :---: | :---: |
| A shell | Download the archive, check it, unpack it | 0.3 to 2.0 s on six machines | Met | Met |
| Python | pip, from the wheel's address | 2.0 to 7.7 s on six machines | Met | Met |
| uv | uvx, from the wheel's address | 0.3 to 1.5 s on six machines | Met | Met |
| Rust | `cargo install --locked iati-cli` | 33 and 43 s on the laptop | Met | Met |
| Rust | The same on hosted runners | 59 to 226 s on four runner types | Met | Missed, except one Linux ARM64 run at 59 s |
| Rust | The same on the Intel macOS runner | 314, 379 and 415 s | Missed | Missed |
| No Rust, on the laptop | Install Rust, then `cargo install` | 40.8 and 47.2 s | Met | Met on this machine |
| No Rust, on the laptop | Install Rust, new project with the released crate | 17.9 and 22.9 s | Met | Met |

- **The executable reaches one minute everywhere it was tried**, with at least fifty seconds to spare. It is a 4 MB download of one file that needs nothing else installed and no configuration, and it carries its own sample.
- **The compile is the cost of the Rust route.** The compile alone took 23 to 24 s on the laptop's twelve cores, and the whole route took one to seven minutes on the hosted runners. Someone who does not need to build should not.
- **The cost is paid once.** After any install, each later answer on the sample takes about 5 ms.
- **Earlier figures, for comparison.** Before 0.3.0 the first answer took 39 to 45 s from a machine without Rust, with a checkout already present, and 0.13 to 0.16 s from an executable already on the disk. The figures above include obtaining the package or the file.

### What reaching the targets needs

| Step | Effect on the first answer | Status |
| --- | --- | --- |
| A built-in sample and `iati totals` straight from XML | No data to find, no export before the first answer | Done |
| Replay by checksum | A rerun costs milliseconds and cannot double count | Done |
| Release executables for macOS, Linux and Windows | Two seconds or less after a 4 MB download, with no toolchain | Done in 0.3.0 |
| A Python wheel that carries the executable | `pip install` or `uvx` for analysts | Done in 0.3.0, by address |
| Publish the command | `cargo install iati-cli` without a checkout | Done in 0.3.0 |
| A package index name for the wheel | `pip install iati-cli`, and upgrades by name | Open. The name is unregistered |
| A code signature | No warning for a program downloaded with a browser | Open |

The [adoption review](adoption.md) covers what each kind of user meets on the way, and the [architecture record](architecture.md#distribution) compares the distribution routes.

## Limits

- **One machine for the comparison.** The comparison, the real snapshot and the profiles ran on macOS on Apple silicon. Only the command's own tests, its install checks and the first-answer timings also ran on Linux, Windows and Intel macOS, in CI. The other tools were not run there.
- **A busy machine.** Other work ran during every measurement. Medians and ranges absorb some of it. A quiet machine would give tighter ranges and may change close comparisons.
- **A tidy corpus.** Every ratio comes from synthetic files that are valid and regular. On a real snapshot IATI Crates 0.3.0 refused 466 of 13,057 publications whole, mostly version 1 files. A tool that reads those files answers more of the real corpus: on the sample, 447 more transactions, which is 0.12%.
- **Real data was compared once, on a sample.** 327 of 13,057 publications, one run of each tool, for agreement only. The whole snapshot was read by IATI Crates alone.
- **Earlier builds.** The 100,000 transaction run, the real-publication sample and the profiles were not repeated with 0.3.0. They describe the source before it. The one-million-transaction run put 0.3.0 within 3% of that source's processor time.
- **A local build for the comparison.** The 0.3.0 comparison timed a build made on this machine from the release source. The released executable was run beside it afterwards and not through the whole comparison.
- **Hosted runners.** The first-answer timings come from two or three workflow runs on shared hosted runners. Between the runs on one runner type, the slowest `cargo install` took 11% to 40% longer than the fastest.
- **Local stand-ins for hosted services.** IATI.cloud ran from a virtual environment against a local Solr and MongoDB, not from its Docker images, and with default settings. IATI Tables ran against a local registry copy. A tuned production deployment may behave differently.
- **One question.** The comparison is about totals by type, year and currency, and their division by recipient. Search, hosted downloads, dashboards and codelist mapping are things the other tools provide and this suite does not measure.
- **Sampling.** Server processor time is sampled five times a second, so short server work is under-counted. Process tree memory can count shared pages twice.
- **Small samples.** Five rounds at 100,000 transactions and three at one million. The ranges are wide where a server was involved.
