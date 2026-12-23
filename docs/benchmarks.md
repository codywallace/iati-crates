# Benchmark report

Measured on 22 December 2026 against the source that followed the 0.2.0 release, before the changes that became 0.3.0. The [benchmark suite](../benchmarks/README.md) reproduces every table here, and [benchmarks/results](../benchmarks/results) holds the raw results.

**Read these figures as a record of that earlier build.** It wrote stable file names, refused UTF-16 input and had no recovery for single records. The 0.3.0 release build is measured again once it is published, and each section then says which build it describes.

This report compares IATI Crates with [IATI Tables](https://github.com/IATI/iati-tables), the [Country Development Finance Data](https://github.com/iati-data-access/data-backend) flattener and [IATI.cloud](https://github.com/zimmerman-team/IATI.cloud). Each tool read the same files and had its answer checked against independently calculated totals before any time was compared.

## What the measurements show

- **Every answer was checked before any time was compared.** On synthetic publications with independently calculated totals, all four tools gave the expected answer at 100,000 and at 1,000,000 transactions. IATI Crates and IATI Tables matched to the last digit.
- **IATI Crates did the comparable job with far less processor time.** The table gives the two sizes. Elapsed times are in the sections below.

| Same job | Against | Processor time, 100,000 transactions | Processor time, 1,000,000 transactions |
| --- | --- | ---: | ---: |
| XML into typed PostgreSQL tables | IATI Tables | 8.0 times less | 8.3 times less |
| XML into analysis files with US dollars by recipient and sector | CDFD flattener | 18 times less | 15 times less |
| XML into a running query server | IATI.cloud | 22 times less | 23 times less |

- **Elapsed time depends on the route.** Writing files was 118 to 150 times faster than the flattener, mostly because IATI Crates used twelve cores. Loading PostgreSQL was 3.5 to 4.1 times faster than IATI Tables, and that figure moved with the machine, because the database does most of the waiting.
- **Without a database the first answer is immediate.** `iati totals` read a million transactions of XML in 0.27 s and a real 12 GB snapshot in about 9 s with 209 MB of memory. An unchanged dataset is recognised by checksum, in 0.1 s for a million transactions and 3.3 s for the snapshot, and nothing is counted twice.
- **On real publications the tools agree where they read the same records.** On a 327-publication sample, IATI Tables matched IATI Crates on all 365,419 transactions in the 314 files both accepted. The flattener matched on every activity it wrote. The differences were about which records each tool accepts.
- **IATI Crates is behind in several ways.** Its PostgreSQL tables are about six times larger than IATI Tables'. IATI.cloud's index answers a repeated server query faster than those tables. It refuses 4% of real publications whole, mostly version 1 files that IATI Tables and IATI.cloud read. It has no hosted service. It has no released executable, so a first answer costs a compile. [The list](#where-iati-crates-is-behind) is longer.
- **A first correct answer took 39 to 45 s from a machine without Rust**, against a target of five minutes. With a built executable it took 0.13 to 0.16 s, which is the route to one minute on any machine.
- **Two builds were measured.** The 100,000 transaction run, the real snapshot and the real-publication sample used the final build. The 1,000,000 transaction run and the first-query journeys used the build before the last review fixes. Run side by side on the regression workloads, the final build used 1 to 3% more processor time than that one.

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

## Real publications: do the tools agree?

Real data has no independently calculated answer, so this section shows agreement and not correctness. It gives no speed ratio, because the tools did not accept the same publications.

[agree.sh](../benchmarks/agree.sh) ran each tool once on 327 publications from the snapshot, 344 MB of XML: every fortieth publication that IATI Crates accepted and every fortieth that it refused, in publisher and file order. IATI Crates read 314 of them and refused 13: eleven version 1 files, one UTF-16 file and one with no version. [files.txt](../benchmarks/results/real/files.txt) lists the sample with checksums and [agreement.txt](../benchmarks/results/real/agreement.txt) is the script's output.

| Compared with `iati totals` | Scope | Compared | Result |
| --- | --- | ---: | --- |
| IATI Tables | The 314 publications both accepted | 748 groups | Every count equal, 365,419 transactions. 734 sums identical and 14 within 7 × 10⁻¹⁰ |
| IATI Tables | All 327 | 770 groups | 730 identical. 4 groups and 22 more groups hold 447 transactions from files IATI Crates refused |
| CDFD flattener, types 1 to 4 | The 20,841 activities it wrote rows for | 77,653 sums by activity, type, year and currency | All equal within 10⁻⁶ |
| CDFD flattener, types 1 to 4 | All 23,231 activities | 585 groups | 362 equal within 10⁻⁶, 118 different and 105 absent, because it left out 2,390 activities with 15,648 transactions |
| IATI.cloud, disbursements | All 327 | 175 groups | 174 equal in count and within 10⁻¹² of the amount. One holds three transactions from a file IATI Crates refused |

- **Where two tools read the same record, they agree.** No difference in this sample comes from arithmetic on a shared record. Every difference is about which records a tool accepts.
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
| IATI Crates | One 9.3 MB executable. No server. An analyst adds DuckDB or Polars if they want SQL or dataframes. |
| IATI Tables | A Python environment of 65 packages and a PostgreSQL server |
| CDFD flattener | A Python environment of 58 packages and a local copy of its reference data |
| IATI.cloud | A Python environment of 78 packages, Solr, a Java runtime and MongoDB. Its servers held about 2.2 GB of memory between runs. |

These are the local installations the suite built. Each of the three projects also runs a hosted service, and **for someone who only needs an answer from a service they trust, a hosted site needs no installation at all**. This report measures running the tools yourself.

## Where IATI Crates is behind

- **PostgreSQL footprint.** 544 MB against 95 MB for IATI Tables at 100,000 transactions, and 5.5 GB against 0.9 GB at a million. The generic full-model tables are the cause.
- **PostgreSQL loading is its slowest step** and far slower than its own Parquet export. At a million transactions it took 51 of the route's 53 seconds. At 100,000 its elapsed time ranged from 2.2 to 9.6 s between runs on this machine. Most people querying files will never need it.
- **Memory during export.** It parses twelve files at once and used 242 MB where the single-process flattener used 148 MB. `--jobs` trades time for memory.
- **Repeated queries on a server.** IATI.cloud's Solr index answered in 7.1 ms against 15.8 ms for the PostgreSQL rows IATI Crates loaded, and in 67 ms against 241 ms at a million transactions. The Parquet files answered faster than either server at both sizes, but only after a session had opened them.
- **Strictness on real data.** A publication with one unusable record is refused whole. 4% of a real snapshot is left out, and each file is named with its reason. On a sample the other tools loaded 447 transactions, 0.12%, that IATI Crates left out.
- **UTF-16.** The reader refuses 53 real files that are valid UTF-16. They hold 246 activities and no transactions.
- **White space in codes.** A type code published as `3 ` is kept apart from `3`. 280 real transactions are affected.
- **No hosted service, search or dashboard.** The other three projects each provide one.
- **No released executable.** Until there is one, the first answer costs a Rust install and a compile.
- **Tested on one platform.**

## Time to first successful query

The flagship onboarding measure is the time from starting an installation in an empty environment to a **correct** answer to one question: total disbursements by year and currency. The target is five minutes, and later one minute.

[ttfsq.py](../benchmarks/ttfsq.py) runs each journey in a new directory that holds its own home, package caches, toolchain and build output, so nothing left by an earlier run can help. The answer is compared with the sample's known rows, and a wrong answer fails the journey.

- **Already on the machine:** Apple clang 21.0.0 for linking, `curl` and `uv` 0.13.12. Nothing else was reused.
- **Downloaded during the run:** the Rust installer and toolchain, crates from crates.io, Python 3.12 and the DuckDB and Polars wheels. Download time depends on the network and is included.
- **Not timed:** getting the source for the command, and downloading an executable. Neither is in a release yet.
- **Two complete runs** were made, one before and one after the optimisation work. Both are shown. The load average was 7 when each began. Both ran before the later review fixes to the command, which changed no step of these journeys.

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

### Against the targets

| Starting point | Route | To a correct first answer | Five minutes | One minute |
| --- | --- | ---: | :---: | :---: |
| No Rust | Install Rust, build the command | 39 to 45 s | Met | Met on this machine |
| No Rust | The same, with the build limited to four jobs | about 70 s | Met | Missed |
| No Rust | Install Rust, new project with the released crate | 17.7 to 18.6 s | Met | Met |
| Nothing | A downloaded executable | 0.13 to 0.16 s after the download | Not available | Not available |

- **Clean and repeat use differ by four orders of magnitude.** The first answer costs 26 to 32 s because of one compile. Every later answer costs 5 to 7 ms.
- **The compile is the cost.** It took 22 to 29 s of the journey and 187 s of processor time on twelve cores. With four jobs the same build took 54.6 s. A slower laptop will not reach one minute by compiling.
- **The executable is the route to one minute everywhere.** It is 9.3 MB, links only system libraries, needs no configuration and carries its own sample. It removes the Rust toolchain for people who should never need one.
- **Disclosure.** The four-job figure combines one measured build with the measured install and download steps. It was not run as one journey.

### What reaching the targets needs

| Step | Effect on the first answer | Status |
| --- | --- | --- |
| A built-in sample and `iati totals` straight from XML | No data to find, no export before the first answer | Done |
| Replay by checksum | A rerun costs milliseconds and cannot double count | Done |
| Release executables for macOS, Linux and Windows | Under one second after a 9 MB download, with no toolchain | Needs a release decision |
| A Python wheel that carries the executable | `pip install` or `uvx` for analysts | Not started |
| Publish the command | `cargo install iati-cli` without a checkout | Needs a release decision |

The [adoption review](adoption.md) covers what each kind of user meets on the way, and the [architecture record](architecture.md#distribution) compares the distribution routes.

## Limits

- **One machine and one operating system.** Everything ran on macOS on Apple silicon. Linux and Windows are untested.
- **A busy machine.** Other work ran during every measurement. Medians and ranges absorb some of it. A quiet machine would give tighter ranges and may change close comparisons.
- **A tidy corpus.** Every ratio comes from synthetic files that are valid and regular. On a real snapshot IATI Crates refused 520 of 13,057 publications whole, mostly version 1 files and UTF-16 text. A tool that reads those files answers more of the real corpus: on the sample, 447 more transactions, which is 0.12%.
- **Real data was compared once, on a sample.** 327 of 13,057 publications, one run of each tool, for agreement only. The whole snapshot was read by IATI Crates alone.
- **Two builds.** The 1,000,000 transaction run and the first-query journeys were not repeated on the final build. The regression workloads put the two builds within 3% of each other.
- **Local stand-ins for hosted services.** IATI.cloud ran from a virtual environment against a local Solr and MongoDB, not from its Docker images, and with default settings. IATI Tables ran against a local registry copy. A tuned production deployment may behave differently.
- **One question.** The comparison is about totals by type, year and currency, and their division by recipient. Search, hosted downloads, dashboards and codelist mapping are things the other tools provide and this suite does not measure.
- **Sampling.** Server processor time is sampled five times a second, so short server work is under-counted. Process tree memory can count shared pages twice.
- **Small samples.** Five rounds at 100,000 transactions and three at one million. The ranges are wide where a server was involved.
