# Reproduce the analytical workflow

See [organisation budgets](../docs/organisation-budgets.md) for the distinction between country budget headers and lines and reconciliation through Parquet. Project code uses [AGPL-3.0-only](../docs/legal/LICENSING.md). Preserve [attribution and separate data terms](../docs/legal/THIRD-PARTY-NOTICES.md).

Run these commands in the repository root. The example writes a new file and refuses to overwrite an existing result. Python dependencies are isolated from Rust library users. Use an ordinary Python interpreter with assertions enabled.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install 'polars==2.2.0' 'psycopg[binary]==3.3.10'
mkdir -p target/review
cargo run --locked -p iati-arrow --features parquet --example export -- \
    crates/iati-crates/tests/data target/review/reference.parquet
.venv/bin/python analytics/check.py target/review/reference.parquet
```

The two synthetic scenarios produce 201 transactions, 185 selected disbursements, 16 unpriced expenditures and four signed native buckets. The check compares eager and lazy Polars results, null handling, decimal scale and both USD totals. It independently reads every source transaction and recomputes each priced row from the original rate strings using Python decimal arithmetic. The export includes rate direction and the valuation identity alongside the quote and series. Valuation strings retain all 28 places until final reporting.

For an optional PostgreSQL check use a disposable database with permission to create temporary tables. Set `PGSERVICE` or the standard libpq environment variables and use a connection string without credentials on the command line.

```sh
.venv/bin/python analytics/check.py target/review/reference.parquet 'application_name=iati_check'
```

[stage.sql](stage.sql) defines the temporary tables. [merge.sql](merge.sql) checks existing occurrence and valuation keys for conflicting content. The script loads the same file in two transactions, compares the rows with Polars and verifies 201 flows and 185 valuations after each load. Two deliberately conflicting replays test rollback for an altered native amount and an altered valuation. PostgreSQL removes the temporary tables at disconnect. A production loader should retain source manifests, use immutable snapshot IDs and commit only verified complete files.

## Query a dataset from the command

The [`iati` command](../crates/iati-cli/README.md) writes the [dataset format](../docs/dataset.md): immutable Parquet files, one per publication for each table, and a manifest that names the files of the current export. The commands below build it from this checkout. The checks need `duckdb`, `polars` and `pyarrow`. Add `psycopg[binary]` for PostgreSQL.

```sh
cargo run --release --locked -p iati-cli -- sample target/review/demo
cargo run --release --locked -p iati-cli -- export target/review/demo --out target/review/iati-data
.venv/bin/python -m pip install 'duckdb==2.0.1' 'pyarrow==27.0.0'
.venv/bin/python analytics/dataset.py target/review/iati-data --sample
```

[dataset.py](dataset.py) takes the file lists from the manifest's `tables` entry and asks one question three ways: how much moved, by transaction type, year and currency? DuckDB runs [dataset.sql](dataset.sql) over views of those files, Polars scans lazily and PyArrow reads the Arrow tables directly. The run fails unless all three return identical counts and exact signed sums, the manifest's own totals agree, and every transaction's recipient and sector shares add up to its amount. `--sample` also requires the bundled sample's known answers, including the two pound payments behind the 2020 total.

| Option | Use |
| --- | --- |
| `--expect FILE` | Compare with CSV from `iati totals --format csv`, so Rust and the engines must agree |
| `--postgres DSN` | Load every table into temporary PostgreSQL tables, one publication per transaction. Require the same answer after loading again, after replacing every publication and after an interrupted load. |
| `--schema NAME` | Keep the PostgreSQL tables in a schema of that name instead |
| `--jobs N` | With `--schema`, load that many publications at once on separate connections |
| `--engines LIST` | Run only some of `duckdb`, `polars` and `pyarrow` |
| `--repeat N`, `--json FILE` | Time the first and repeated queries and save the timings |

The PostgreSQL loader creates each table from the Arrow schema with its occurrence key from the `iati.key` metadata. It records what it stored for each publication. An unchanged publication is skipped, a changed one has its rows deleted and replaced in one transaction, and one that left the dataset is removed. Use a disposable database and keep credentials out of the command line.

Without Python, the command writes the statements itself. `iati sql DIR | duckdb` creates the views that [dataset.sql](dataset.sql) reads, and `iati sql DIR --dialect postgres --keys | psql` loads every table in one transaction. [engines.py](../scripts/engines.py) checks both against answers calculated from the XML by separate code.

```sh
(target/release/iati sql target/review/iati-data; cat analytics/dataset.sql) | duckdb
```

## Data Commons observations

[datacommons.py](datacommons.py) is an experimental prototype. It turns the same dataset into country and year observations in the Data Commons shape and joins one pinned observation offline. It uploads nothing. See the [mapping and its limits](../docs/datacommons.md).

## Export a large XML file

Use the native streaming example for a local, verified source. Choose a real immutable snapshot ID and stable dataset ID. The example emits bounded batches and promotes the temporary output after the XML reader and Parquet writer both finish.

```sh
cargo run --release --locked -p iati-arrow --features parquet --example stream -- \
    activities.xml target/review/native.parquet "$SNAPSHOT_ID" "$DATASET_ID"
```

This example exports native amounts. The separate `export` example intentionally uses only the two small historical fixtures. Keep allocation tables separate until applying a reconciled percentage split to a single dimension.

## Full-model tables and SQL

Use a new directory for the [relational example](../crates/iati-crates/examples/relational.rs). It writes three Parquet files per dataset for a synthetic activity and a synthetic organisation. Both XML inputs pass the 2.03 schemas. The Python environment above covers both workflows.

```sh
cargo run --locked -p iati-crates --features analytics --example relational -- target/review/full
.venv/bin/python analytics/relational.py target/review/full
.venv/bin/python analytics/relational.py target/review/full 'application_name=iati_check'
```

[The Polars example](relational.py) compares eager and lazy frames. [The SQL](relational.sql) uses temporary tables and deferrable parent references. Every key begins with the immutable snapshot, dataset and one-based source record ordinal. A node ID identifies an occurrence within that record. Keep repeated text, attributes, indicators, narratives and locations on the field and node side. Preserve the raw code beside any translated label. Attach v1 valuations only to transactions using the same source ordinals.

The example yields 80 nodes, 96 fields and 10 monetary rows. Two transactions remain after the sector existence filter, GBP 100 and USD −20. The two sector shares reconcile independently to each flow. A budget line can explain a total, and a recipient budget can overlap an annual budget. Summing every amount would count some funds more than once. Filter by `kind` first.

```sql
SELECT currency, sum(amount) AS native_net
FROM actual_disbursements
GROUP BY currency;
```

The PostgreSQL check loads the same occurrences twice and verifies rollback on an altered amount and an omitted field. For production imports, stage each complete record set, check both the file digest and clean EOF, and commit the data and checkpoint together. These examples create no permanent tables.

## Published and local quality data

Run these commands from the repository root with new output paths. The example uses clearly synthetic service-shaped reports on local fixture identities. The financial scenarios have required schema fields. Local rule diagnostics remain independent of the synthetic service findings.

```sh
cargo run --locked -p iati-arrow --features parquet --example export -- crates/iati-crates/tests/data target/reference.parquet
cargo run --locked -p iati-crates --features analytics --example relational -- target/model
cargo run --locked -p iati-crates --features quality --example quality -- target/quality
python3 -B analytics/quality.py target/quality target/reference.parquet --relational target/model
```

For PostgreSQL, start a disposable instance and set libpq's connection environment to that instance. Add `application_name=iati_quality` as the third positional argument before `--relational`. The script creates only session-local tables and views. It checks a second identical load and rejects changed occurrences or missing children in a complete demonstration batch. Adapt the staging boundary to your own batch IDs before incremental ingestion.

| Table | Key | Interpretation |
| --- | --- | --- |
| `documents` | Response SHA-256 | Original report and envelope flags, integrity, counts, API, rules and codelist revisions |
| `issues` | Response digest and one-based issue ordinal | One message, preserving original severity, category, rule, codelist, group and file scope |
| `contexts` | Issue key and one-based context ordinal | Location, line, column and context text |
| `records` | Snapshot, dataset and one-based XML record ordinal | Source, publisher, report link, occurrence evidence, schema flag, selection, missing evidence and local totals |
| `local` | Record key and diagnostic ordinal | Local layer, rule or codelist code, severity, path, offset and occurrence |

One snapshot here identifies one source and policy run. Use a separate run key when comparing multiple policies on the same bytes. An unconfirmed identifier match carries no exact issue group link. A document can have multiple response digests across API versions, detail levels or validations. Do not collapse them by URL. Use `quality::reports` for standalone document display and `quality::Tables::new` for full record batches. Across batches, merge immutable report tables by response digest and compare existing content before accepting a replay.

[Quality SQL](quality.sql) defines publisher summaries, occurrence-level issue predicates and changes between independently evidenced revisions. The [loader](quality.py) keeps native facts at transaction grain, restricts USD valuations to one policy and rejects multiple selected valuations per occurrence. It checks the four native buckets and both signed USD totals before and after enrichment. A country or sector predicate uses a semi-join against the full-model dimension rows. An activity with two sectors or several issue contexts contributes each transaction once. For local versus official analysis, compare the `records` counts with `local` and `issues` separately. A missing report, omitted diagnostic or unchecked rule cannot stand for a zero error count.

## Replaying an immutable import

The relational v3 and validation v2 examples share [the batch loader](replay.py). Each set of temporary tables represents a single complete input, including empty tables. One transaction locks the completion marker, stages all columns with key constraints and compares both directions with `EXCEPT ALL` on replay. A new snapshot needs a new destination. In a shared sink use a durable per-snapshot marker and serialize writers before checking the batch. Never point these examples at a production database.

Use `cargo run --locked -p iati-crates --features analytics --example relational -- NEW_DIR crates/iati-crates/tests/data/loan.xml` to inspect eight money facts. The record key and `field_id` identify each [monetary value](../docs/monetary-paths.tsv). A forecast has its own year. Loan balances and interest are separate from the five transaction values.

For a controlled failure case run `cargo run --locked -p iati-crates --features quality --example quality -- NEW_DIR critical exclude`. Substitute `unresolved keep` or `unresolved abort` to examine missing evidence. The mutation precedes assessment. The selected `NoErrors` gate keeps 198 of 201 flows in the ordinary scenario, zero for all critical, zero for unresolved with exclusion, and 201 unknowns with retention. [The regression script](adversarial.py) requires a fresh private Unix socket, TCP disabled, and separate export directories named model, loans, quality, critical, unresolved and keep, alongside reference.parquet.
