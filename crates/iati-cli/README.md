# iati-cli

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-cli on crates.io](https://img.shields.io/crates/v/iati-cli)](https://crates.io/crates/iati-cli) [![iati-cli downloads](https://img.shields.io/crates/d/iati-cli)](https://crates.io/crates/iati-cli) [![iati-cli docs.rs](https://img.shields.io/docsrs/iati-cli)](https://docs.rs/iati-cli/)
<!-- /iati:badges -->

**Answer questions about IATI publications and export them to Parquet from a terminal.** The `iati` command needs no database, no Python and no Rust knowledge.

```sh
iati sample demo
iati totals demo --type 3
```

```text
type  period  currency  transactions  amount
3     2017    CNY                  2  350070
3     2017    GBP                  1     800
3     2019    USD                  1      75
3     2020    GBP                  2     200
3     2020    USD                  3     460
```

The sample is synthetic and ships inside the command, so the first answer needs no download. Counts and coverage go to standard error. The table, CSV or JSON on standard output is the answer.

## Install

**With Rust 1.95 or later**, install the released package from crates.io.

```sh
cargo install --locked iati-cli
```

**Without Rust**, the [iati-cli 0.3.0 release](https://github.com/codywallace/iati-crates/releases/tag/iati-cli-v0.3.0) has one archive for each platform. Download yours with the checksums, check it and unpack it. The program is a single file. This example is for a Mac with Apple silicon.

```sh
base=https://github.com/codywallace/iati-crates/releases/download/iati-cli-v0.3.0
curl -fLO "$base/iati-0.3.0-aarch64-apple-darwin.tar.gz"
curl -fLO "$base/SHA256SUMS"
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf iati-0.3.0-aarch64-apple-darwin.tar.gz
./iati-0.3.0-aarch64-apple-darwin/iati --version
```

| Platform | Archive |
| --- | --- |
| Linux, x86-64 | `iati-0.3.0-x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM64 | `iati-0.3.0-aarch64-unknown-linux-musl.tar.gz` |
| macOS, Apple silicon | `iati-0.3.0-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `iati-0.3.0-x86_64-apple-darwin.tar.gz` |
| Windows, x86-64 | `iati-0.3.0-x86_64-pc-windows-msvc.zip` |

On Linux the check is `sha256sum -c SHA256SUMS --ignore-missing`. On Windows compare the SHA-256 of the zip with its line in `SHA256SUMS`, unpack it with `tar -xf` and run `iati.exe`. Put the program in a directory on your search path to run it as `iati`.

**With Python tools**, the same release has a wheel for each platform that carries the program. The wheels are on no package index, and the name `iati-cli` is not registered on PyPI, so install and upgrade by address. The release page lists the wheel for each platform.

```sh
pip install "$base/iati_cli-0.3.0-py3-none-macosx_11_0_arm64.whl"
uvx --from "$base/iati_cli-0.3.0-py3-none-macosx_11_0_arm64.whl" iati sample demo
```

**To check where a file came from**, `gh attestation verify FILE --repo codywallace/iati-crates` confirms that this repository's workflow built it from the release commit. The files carry checksums and build provenance and no vendor code signature, so macOS and Windows may warn before running a program downloaded with a browser.

The [benchmark report](https://github.com/codywallace/iati-crates/blob/main/docs/benchmarks.md#from-the-public-030-release) times each of these routes on Linux, macOS and Windows. The downloads took under eight seconds to a first answer. `cargo install` took from 33 seconds to seven minutes, depending on the machine. From a checkout of the repository, `cargo install --locked --path crates/iati-cli` builds the same command.

`iati --version` prints the version and the build, for example `iati 0.3.0 (commit:…)`. A dataset records both, so you can always tell which program wrote it.

## Ask a question

| Question | Command |
| --- | --- |
| Disbursements by year and currency | `iati totals DIR --type 3` |
| The same by quarter, as CSV | `iati totals DIR --type 3 --period quarter --format csv` |
| Divided among recipient countries and regions | `iati totals DIR --type 3 --by recipient` |
| Divided among sectors | `iati totals DIR --type 3 --by sector` |
| In one currency, priced at each value date | `iati totals DIR --type 3 --to USD --rates rates.json` |

`DIR` can be files or directories. Directories are searched for `.xml` files, and a directory reached through a symbolic link is left out. Periods come from the transaction date. Conversion uses the value date and a pinned [monthly rate snapshot](https://github.com/codywallace/iati-crates/tree/main/crates/iati-fx). A transaction that cannot be priced is counted under its reason and left out of the converted total. Add `--require-complete` in a pipeline to fail with exit code 5 when that happens, or when a selected transaction declares no currency.

`--by` divides each transaction once. A recipient or sector on the transaction takes the whole amount. Otherwise the activity's percentages apply when they total exactly 100. Anything else stays whole under `(undeclared)` or `(unresolved)`. Pass `--tolerance 0.01` to accept totals within that distance of 100.

A code is totalled within its own code list. The `vocabulary` column names the list of a sector or region code, and `1` stands for the default list when the publisher names none. Countries have no list. The `transactions` column counts each transaction once in a group, even when two of its parts fall there.

CSV and JSON keep published text exactly. A CSV field that begins or ends with white space, or holds a comma, a quote or a line break, is quoted. An absent value is an empty field. With `--by` the columns are `type`, the period, `recipient` or `sector`, `vocabulary`, `basis`, `currency`, `transactions` and `amount`. `basis` holds `undeclared` or `unresolved` for an amount without a code. The table and the diagnostics are for reading: a control character from a publication or a file name is shown as an escape such as `\u{9b}`, so it cannot drive the terminal. Take care when opening the CSV in a spreadsheet, because a published code can begin with `=` and the file keeps it as written.

### White space in codes

Some publications carry `<transaction-type code="3 "/>`. That is not the code `3`, so `--type 3` does not select it. The command never hides this. It shows the code in quotes, counts the affected transactions on standard error and in JSON, and reads them as you ask.

```sh
iati totals DIR --codes as-published    # the default: "3 " is a group of its own
iati totals DIR --codes trimmed         # "3 " counts as 3, and the count is still reported
```

Run both to see what the white space changes. The same option on `iati export` decides what the dataset stores.

## Export for SQL and dataframes

```sh
iati export demo --out iati-data
```

The result is one Parquet file per publication for each table, and a `manifest.json` that lists the files of the current export.

```text
iati-data/
  manifest.json
  data/activities/education.09f6ac3b5e5302f5.parquet
  data/transactions/education.0d9d6140a6ed7049.parquet
  data/allocations/…  data/recipients/…  data/sectors/…
```

A file never changes once it is written, and its name carries a digest of its content. A later export adds files, replaces the manifest in one step and removes the files it no longer lists after a retention time. So always let the command name the files. A pattern such as `data/transactions/*.parquet` can also match files of an earlier export and count their amounts twice.

**DuckDB.** One command writes a view for each table over the listed files.

```sh
iati sql iati-data --totals --type 3 | duckdb       # the views, then the first question
iati sql iati-data | duckdb iati.duckdb             # or keep the views in a database file
```

```sql
SELECT year(transaction_date) AS year, currency, count(*) AS transactions, sum(amount) AS amount
FROM transactions
WHERE type_code = '3'
GROUP BY ALL ORDER BY ALL;
```

**PostgreSQL.** The same command writes a load script for `psql`: tables with exact types, every row copied, one transaction.

```sh
iati sql iati-data --dialect postgres --keys | psql --dbname analysis
```

**Polars, PyArrow and others.** `iati files` prints the paths of one table.

```python
import subprocess
import polars as pl

files = subprocess.run(
    ["iati", "files", "iati-data", "transactions"], check=True, capture_output=True, text=True
).stdout.splitlines()
totals = (
    pl.scan_parquet(files)
    .filter(pl.col("type_code") == "3")
    .group_by(pl.col("transaction_date").dt.year().alias("year"), "currency")
    .agg(pl.len().alias("transactions"), pl.col("amount").sum())
    .sort("year", "currency")
    .collect()
)
```

| Command | What it gives |
| --- | --- |
| `iati sql DIR` | DuckDB views over the files of the current export. `--totals` adds a totals question with the options of `iati totals` |
| `iati sql DIR --dialect postgres` | A `psql` script that loads every table in one transaction. `--schema NAME` chooses the schema, `--keys` adds keys and indexes |
| `iati files DIR [TABLE]` | Absolute paths, one to a line. `--format json` adds schema identifiers, row counts and the manifest's SHA-256 |
| `iati rows DIR TABLE` | One table as CSV with exact decimals, for engines that load text |
| `iati schema` | Every table and column. `--markdown` prints the reference in the dataset guide |
| `iati verify DIR` | Recomputes every checksum without reading any XML |

`--pin SHA256` on `files` and `rows` makes a step fail with exit code 4 when the dataset has been exported again since the manifest with that SHA-256 was read. The PostgreSQL script pins every copy this way.

The [dataset guide](https://github.com/codywallace/iati-crates/blob/main/docs/dataset.md) gives every table, the manifest and the rules in full. Add `--full` for the full-model `nodes`, `fields` and `money` tables. Add `--to USD --rates FILE` for converted amounts and a `valuations` table.

## What a run guarantees

- **One export at a time is visible.** Files are staged, moved into `data` and only then named by a new manifest, which replaces the old one in one step. A reader that takes its file list from the manifest sees one whole export and never a mixture.
- **Readers of the previous export can finish.** Files the new manifest no longer lists stay for `--retain`, one hour by default, and are removed by a later export. `--retain 0` removes them at once.
- **Safe replay.** A publication is identified by the SHA-256 of its bytes. Running the same export again writes nothing. A changed publication gets new files, so stale rows disappear and nothing is counted twice.
- **Refused inputs stop the run.** By default one refused input leaves the destination untouched and exits with 3. With `--skip-refused` the other publications are published, a previously accepted copy is kept and marked `stale`, and the manifest says `"complete": false`. The exit code is still 3.
- **A failure is not a refusal.** An input that cannot be read, a file that changes while it is read and a destination that cannot be written end the run without a verdict on the publication. The previous export stays in place.
- **One policy and one build per dataset.** A run with other settings, or by another build of the command, reads every publication again, including every one that was refused before. It exits with 4 unless it names them all or is given `--prune`.
- **One writer.** A second export to the same directory exits with 4 instead of interleaving files.
- **Checkable and repairable.** `iati verify DIR` recomputes every checksum. `iati export … --rebuild` reads the named publications again and replaces a damaged file.

The manifest also carries per-publication counts, totals by type and currency, the program that wrote it and the reason for every refusal.

| Exit code | Meaning |
| ---: | --- |
| 0 | Success |
| 1 | Reading or writing failed |
| 2 | The command line cannot be carried out |
| 3 | At least one input was refused for what it contains, or records were left out |
| 4 | The destination was refused or failed verification |
| 5 | `--require-complete` was given and a selected transaction has no currency or no rate |

## What is read

The command reads IATI 2.01 to 2.03 activity files with the workspace's [financial reader](https://github.com/codywallace/iati-crates/tree/main/crates/iati-xml). Organisation files are accepted and add no transaction rows. Files are read as UTF-8, or as UTF-16 when they begin with a byte order mark. Version 1 files and other encodings are refused by name.

Published data has blemishes that do not change a payment. They are reported instead of costing the publication:

- An amount with more than twelve decimal places is rounded half to even. The published text stays in `exact_amount` and the count appears in the manifest.
- A sector or recipient without a code, or with a percentage outside 0 to 100, leaves the transaction whole and `unresolved`.
- A transaction without a currency keeps an empty `currency` and is totalled apart.
- A code with white space around it is kept as published and counted, as described above.
- A collection with no activities is an empty publication.

`--strict` refuses each of these. A missing value date, an invalid date or currency, and malformed XML always refuse the publication.

### Leave out single records

One faulty record normally refuses its whole publication, because a total that silently lacks a record is worse than no total. When the rest of the publication is still wanted, say so:

```sh
iati totals DIR --skip-invalid-records
iati export DIR --out iati-data --skip-invalid-records
```

Each record that cannot be accepted is then left out, named on standard error with its position and reason, and counted. The answer is marked incomplete, the manifest says `"complete": false` with the reasons under the publication, and the exit code is 3. A document that is not well formed, or that ends early, is still refused whole: its record boundaries cannot be trusted.

## The library in this package

The package also builds the `iati_cli` library that the command is made of. It serves the command and its tests and makes no promise of stability. Build your own programs on [`iati-crates`](https://crates.io/crates/iati-crates), which holds the reader, the totals, the shares policy and the Arrow tables that the command uses.
