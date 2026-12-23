# The IATI dataset format

`iati export` writes a directory of Parquet files and one `manifest.json`. This page describes format `iati-dataset/v2` for people who query it with SQL, dataframes or Arrow, and for people who run the export on a schedule.

```text
iati-data/
  manifest.json                                  the only pointer to the files of the current export
  data/
    activities/<publication>.<digest>.parquet
    transactions/<publication>.<digest>.parquet
    allocations/<publication>.<digest>.parquet
    recipients/<publication>.<digest>.parquet
    sectors/<publication>.<digest>.parquet
    valuations/<publication>.<digest>.parquet    with --to and --rates
    nodes/ fields/ money/                        with --full
  .staging/  .retired.json  .lock                the writer's own. Leave them alone.
```

Each publication is one input file. Its tables are stored separately, so a changed publication adds its own files and touches nothing else. A table with no rows for a publication has no file.

A publication is known by its name: the file name without `.xml`, or the `--dataset` label. Two files with the same name are the same publication, whichever directory they come from. One run refuses them. In separate runs the later one replaces the earlier. Names that differ only in letter case are refused, because some volumes would store them as one file.

Three rules hold the format together.

1. **A file never changes.** `<digest>` is the first sixteen hexadecimal digits of the SHA-256 of the file's content. New content always arrives under a new name, and the same rows written again have the same name.
2. **The manifest is the only pointer.** An export stages its files, moves them into `data` and then replaces `manifest.json` in one step. Until that step every reader has the previous export. After it every reader has the new one. There is no moment in between.
3. **Old files wait for their readers.** A file that the new manifest no longer lists stays for the retention time, one hour unless `--retain` says otherwise. A reader that began before the export finishes with the files it was given.

## Read one export

Take the list of files from the manifest, once, and read those files. Never list or glob the `data` directories: they also hold the files of earlier exports while those wait out their retention, and a pattern would add their amounts to the current ones.

The command does this for every engine, so no query has to parse the manifest.

**DuckDB.** `iati sql` writes one view for each table over the listed files. Nothing is imported.

```sh
iati sql iati-data | duckdb iati.duckdb            # keep the views in a database file
iati sql iati-data --totals --type 3 | duckdb       # or create them and ask the first question
```

```sql
SELECT year(transaction_date) AS year, currency, count(*) AS transactions, sum(amount) AS amount
FROM transactions
WHERE type_code = '3'
GROUP BY ALL ORDER BY ALL;
```

The views name the files of the export they were written for. Write them again after the next export: `iati sql iati-data | duckdb iati.duckdb` replaces them in one transaction. A table without rows becomes an empty view with the right columns, so a query over it returns nothing where a missing table would fail.

**PostgreSQL.** The same command writes a load script for `psql`. The script creates the tables with exact types, copies every row and commits once. Other sessions see the previous tables until then, and nothing changes when any step fails.

```sh
iati sql iati-data --dialect postgres --keys | psql --dbname analysis
```

Tables go into the schema `iati` unless `--schema` names another. Each `\copy` runs `iati rows` on the machine where `psql` runs and pins it to the manifest the script was written from, so a script that is older than the dataset stops before it copies a row. A table of the same name that the script did not create is never replaced. `--keys` adds primary keys and indexes after the rows are in.

**Polars, PyArrow and anything else.** `iati files` prints the absolute paths of one table, one to a line.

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

`pyarrow.dataset.dataset(files, format="parquet")` takes the same list. `iati files iati-data --format json` gives every table at once with its schema identifier, row count and the SHA-256 of the manifest it came from. Pass that value back as `--pin` to `iati files` or `iati rows` and a later step fails with exit code 4 when the dataset has been exported again in between.

**Without the command.** The same lists are in the manifest under `tables`. Each entry has `schema`, `rows` and `files`, with paths relative to the dataset directory. This entry is part of the format, and [dataset.py](../analytics/dataset.py) reads it with the standard library to run one question in DuckDB, Polars and PyArrow.

```python
import json
from pathlib import Path

root = Path("iati-data")
tables = json.loads((root / "manifest.json").read_text())["tables"]
files = [str(root / path) for path in tables["transactions"]["files"]]
```

Check `complete` before you report. It is `false` when the last run refused an input or left records out. `summary` then counts `stale` publications, whose last accepted copy is still stored, `rejected` ones with nothing stored, and `omitted_records`. Each entry under `publications` carries the reason.

## Join on occurrences

Published identifiers repeat. The same `iati-identifier` can appear twice in one file and in several files. Every table therefore carries an **occurrence key**.

| Level | Key columns |
| --- | --- |
| Publication | `snapshot`, `dataset` |
| Activity | `snapshot`, `dataset`, `activity_ordinal` |
| Transaction | `snapshot`, `dataset`, `activity_ordinal`, `transaction_ordinal` |

`snapshot` identifies the exact source bytes. By default it is the SHA-256 of the publication, so a changed file has a new value. `dataset` is the file name without `.xml`. The ordinals are one-based positions in the source, which is how you find a row again in the XML. A record that was left out keeps its position, so the ordinals of the others do not move. Each Parquet file also names its key columns in the `iati.key` metadata entry.

Join `transactions` to `activities` on the activity key. To filter by sector or recipient use `EXISTS` or a semi-join against `allocations`. A plain join to two matching sector rows returns each payment twice.

## Read the money

- **`amount`** is exact, signed and in the published currency. Negative values are refunds and corrections. Keep them in the sum.
- **`currency`** is the transaction's own currency, otherwise the activity default. It is empty when neither is published. `currency_source` says which applied. Group by currency before you add amounts.
- **`transaction_date`** sets the reporting period. **`value_date`** selects the exchange rate.
- **`converted_amount`** is filled only when the export was given a target currency and a rate snapshot. It stays empty when no rate applies. `valuations` records the outcome and the rate used for every transaction.
- **`exact_amount`** keeps the published text for the rare amount with more than twelve decimal places. `amount` is then rounded half to even.

Amounts are `decimal(38,12)`. DuckDB, Polars, PyArrow and PostgreSQL all keep them exact. Avoid casting to floating point before the final display.

## Read the codes

Some publishers put white space around a code. `<transaction-type code="3 "/>` is not the code `3`, and a query for disbursements does not find it. The export never changes this silently. It applies the policy it was given and counts the rows either way.

| `--codes` | Stored in `type_code` and in classification `code` and `vocabulary` | `published_type_code` |
| --- | --- | --- |
| `as-published`, the default | The text exactly as published, so `3 ` is a group of its own | Empty |
| `trimmed` | The text without the surrounding white space, so `3 ` counts as `3` | The published text, where trimming changed it |

`summary.padded_type_codes` and `summary.padded_classifications` count the affected transactions and declarations under both policies, in the manifest and for each publication. The policy is one of the dataset's `settings`: every row in a dataset follows the same one, and changing it rewrites every publication. `iati totals` accepts the same option, prints the counts and shows a padded code in quotes.

## Divide a payment once

`recipients` and `sectors` hold each transaction divided under one stated policy, `recipient-shares/v1` or `sector-shares/v1`.

1. A recipient or sector on the transaction takes the whole amount.
2. Otherwise the activity's declarations apply. One declaration takes the whole amount. Several apply only when their percentages total exactly 100, or fall within the tolerance given to the export.
3. Anything else stays whole, with `basis` set to `undeclared` or `unresolved` and the reason in `reason`.

The parts of a transaction always add up to its amount. Each part is cut off at the twelfth decimal place and the last part takes what is left. Summing `amount` over `recipients` gives the same total as summing `transactions`. Countries and regions are both recipients, so a filter on `dimension` selects one kind without changing the division. `allocations` keeps every declaration as published for a different policy of your own.

## The manifest

| Field | Meaning |
| --- | --- |
| `format` | `iati-dataset/v2` |
| `generator` | The writer: `name`, `version`, `build` and the versions of the libraries it was built from under `crates`. `build` is `commit:` and the source commit for a release, or `source:` and a digest of the source files for any other build |
| `complete` | `true` when every input of the last run was accepted whole |
| `settings` | Table schema identifiers, share tolerance, strict reading, the codes policy, whether invalid records may be left out, the snapshot label and the valuation. Every row in a dataset follows one setting |
| `summary` | Counts of publications by status, activities, transactions, transactions without a currency, rounded amounts, padded codes, omitted records, and shares and valuations by outcome |
| `totals` | Transaction count and exact signed sum for each type and currency, derived from the rows that were written |
| `tables` | For each table its `schema` identifier, its `rows` and the `files` of this export. Readers take their file lists from here |
| `publications` | One entry per publication: `status`, source path, size and SHA-256, `snapshot`, IATI version, counts, totals, omitted records with their reasons and the stored `files` with row count, size and SHA-256 |

`status` is `current`, `stale` or `rejected`. A refused publication has `refused` set to the reason, with the byte offset and element path of the fault. The manifest holds no clock time, so the same inputs, settings and build give the same manifest byte for byte.

A manifest is read as data. A dataset whose manifest names a file outside its own `data` directories, or under a name that does not match its recorded checksum, is refused with exit code 4, and nothing is read or removed.

## Refresh and replay

Run the same export again on a schedule.

- An unchanged publication is recognised by its SHA-256 and skipped. Its files stay listed as they are.
- A changed publication is written under new names. The manifest then lists the new files, and the old ones are retired.
- A publication absent from this run stays until you pass `--prune`.
- A refused input stops the run before anything is published. `--skip-refused` publishes the rest and keeps the last accepted copy of the refused one, marked `stale`. A publication with no accepted copy is `rejected` and has no rows.
- A refusal is remembered for the same bytes, the same settings and the same build. A broken file is then hashed and not parsed again.
- **Another build or other settings reuse nothing.** A newer reader may accept what an older one refused, and rows written under two policies cannot share a dataset. Such a run reads every publication again, including every refused one. It must name every publication or pass `--prune`. Otherwise it exits with code 4 and changes nothing.
- `--rebuild` reads every named publication again whatever the manifest says, and replaces a stored file whose content no longer matches its name.
- An input that cannot be read, a file that changes while it is being read and a destination that cannot be written each end the run with code 1. None is recorded as a refusal, and the previous export stays in place.

**Retention.** After the manifest is replaced, the export looks for Parquet files under `data` that it no longer lists. It records them in `.retired.json` with the time it first found them unlisted, and removes each one in the first export that runs after `--retain` has passed since then. The default is `1h`. Give a number of seconds or a number followed by `s`, `m`, `h` or `d`. `--retain 0` removes them at once and suits a dataset that nothing reads during an export. Choose a time longer than your slowest reader takes from reading the manifest to opening its last file.

A reader that still fails to find a listed file began before the retention time. It should read the manifest again and start over. `iati files --pin` and `iati rows --pin` make that check for you.

**Interrupted runs.** An export that stops early has changed nothing a reader can see, because the manifest was not replaced. Files it had already moved into `data` are unlisted, so the next export retires them like any others. `.staging` holds only unfinished work and is emptied when the next run starts. A first export that was interrupted leaves a directory without a manifest. Run the same command again and it continues there.

**One writer.** One export at a time may write to a destination. A second one exits with code 4. On Windows a program that holds `manifest.json` open can delay its replacement. The export retries for five seconds, then exits with code 4 and leaves the previous export in place. A reader that holds a retired file open only delays that file's removal.

`iati verify DIR` recomputes every checksum without reading any XML. It fails when a listed file is missing or differs, and notes retired files and unfinished work without failing.

## Format versions

`format` names the layout of the directory and of the manifest. It changes when a reader written for the previous layout would read the wrong files or misread the manifest. A new column or a changed meaning inside one table changes that table's schema identifier instead and leaves `format` alone.

The command reads and writes `iati-dataset/v2`. It does not convert other formats in place.

- **Prototype datasets.** Development builds of the command before 0.3.0 wrote `iati-dataset/v1`, with stable file names directly under each table directory. No release wrote that format. The command refuses such a directory with exit code 4 and changes nothing in it. Export the same inputs into a new directory, point your queries at it and remove the old directory. Replace any query that reads `iati-data/transactions/*.parquet` with one of the routes above.
- **A future format.** A command that meets a format it does not know stops with exit code 4 and names the format it reads. The same rule as for the prototype applies: export into a new directory.
- **Regenerating safely.** To rebuild a dataset from the same inputs without a gap for readers, export to the existing directory with the new build. Every publication is read again, the manifest is replaced once and the files of the previous build wait out the retention time. To change the layout, export to a new directory and switch readers over when `iati verify` passes.

## Tables

The tables below are generated by `iati schema --markdown`. A test keeps this section in step with the code.

<!-- iati:schema -->
### `activities`

One row for each activity occurrence. Schema `activities/v1`. Key: `snapshot, dataset, activity_ordinal`.

| Column | Type | Required | Meaning |
| --- | --- | --- | --- |
| `snapshot` | text | yes | Identity of the exact source bytes. A changed publication has a new value. |
| `dataset` | text | yes | Name of the publication within the snapshot. |
| `activity_ordinal` | uint64 | yes | One-based position of the activity in its publication. |
| `activity_id` | text | yes | The published iati-identifier. It can repeat. Join on the occurrence key. |
| `reporting_org` | text |  | Reference of the reporting organisation. |
| `title` | text |  | First title narrative. |
| `default_currency` | text |  | Currency inherited by amounts that declare none. |
| `activity_start` | date |  | Actual start date, or the planned start when no actual date is published. |
| `activity_end` | date |  | Actual end date, or the planned end when no actual date is published. |
| `transactions` | uint64 | yes | Number of transaction elements in the activity. |

### `transactions`

One row for each transaction occurrence. Sum this table for totals by type, period and currency. Schema `transactions/v3`. Key: `snapshot, dataset, activity_ordinal, transaction_ordinal`.

| Column | Type | Required | Meaning |
| --- | --- | --- | --- |
| `snapshot` | text | yes | Identity of the exact source bytes. A changed publication has a new value. |
| `dataset` | text | yes | Name of the publication within the snapshot. |
| `activity_ordinal` | uint64 | yes | One-based position of the activity in its publication. |
| `transaction_ordinal` | uint64 | yes | One-based position of the transaction in its activity. |
| `activity_id` | text | yes | The published iati-identifier. It can repeat. Join on the occurrence key. |
| `reporting_org` | text |  | Reference of the reporting organisation. |
| `transaction_ref` | text |  | Publisher reference for the transaction. It is optional and can repeat. |
| `type_code` | text | yes | Transaction type code. 2 is a commitment, 3 a disbursement and 4 an expenditure. As published unless the dataset trims codes. |
| `published_type_code` | text |  | The type code as published, when trimming changed it. Empty otherwise. |
| `transaction_date` | date | yes | Date the transaction took place. Report periods from this date. |
| `value_date` | date |  | Date for currency conversion. Price from this date. |
| `amount` | decimal(38,12) | yes | Signed amount in the source currency. A negative value is a refund or correction. |
| `exact_amount` | text |  | The amount as published when it has more than twelve decimal places. The amount column is then rounded half to even. |
| `currency` | text |  | Explicit currency, else the activity default. Empty when neither is published. |
| `currency_source` | text | yes | explicit, default-currency or missing. |
| `provider_org` | text |  | Reference of the organisation providing the funds. |
| `receiver_org` | text |  | Reference of the organisation receiving the funds. |
| `humanitarian` | boolean |  | Humanitarian flag declared on the transaction. |
| `converted_currency` | text |  | Target currency when a rate snapshot was supplied. |
| `converted_amount` | decimal(38,12) |  | Amount in the target currency. Empty without rates or when no rate applies. |

### `allocations`

Sectors and recipients exactly as published, for existence filters and custom policies. Schema `allocations/v1`. Key: `snapshot, dataset, activity_ordinal, transaction_ordinal, allocation_ordinal`.

| Column | Type | Required | Meaning |
| --- | --- | --- | --- |
| `snapshot` | text | yes | Identity of the exact source bytes. A changed publication has a new value. |
| `dataset` | text | yes | Name of the publication within the snapshot. |
| `activity_ordinal` | uint64 | yes | One-based position of the activity in its publication. |
| `transaction_ordinal` | uint64 |  | Position of the declaring transaction. Empty for an activity-level declaration. |
| `allocation_ordinal` | uint64 | yes | One-based position among the declarations of that activity or transaction. |
| `dimension` | text | yes | sector, recipient-country or recipient-region. |
| `vocabulary` | text |  | Published vocabulary. Empty means the default vocabulary. |
| `code` | text | yes | Published code. Empty text when the publisher gave none. |
| `percentage` | decimal(31,28) |  | Published percentage, also when it lies outside 0 to 100. Empty when none is given or when it is 1,000 or more in size. |

### `recipients`

Each transaction divided once among its recipient countries and regions. Schema `shares/v1`. Key: `snapshot, dataset, activity_ordinal, transaction_ordinal, share_ordinal`.

| Column | Type | Required | Meaning |
| --- | --- | --- | --- |
| `snapshot` | text | yes | Identity of the exact source bytes. A changed publication has a new value. |
| `dataset` | text | yes | Name of the publication within the snapshot. |
| `activity_ordinal` | uint64 | yes | One-based position of the activity in its publication. |
| `transaction_ordinal` | uint64 | yes | One-based position of the transaction in its activity. |
| `share_ordinal` | uint64 | yes | One-based position of this part within the transaction. |
| `activity_id` | text | yes | The published iati-identifier. It can repeat. Join on the occurrence key. |
| `type_code` | text | yes | Transaction type code, as in the transactions table. |
| `transaction_date` | date | yes | Date the transaction took place. Report periods from this date. |
| `currency` | text |  | Explicit currency, else the activity default. Empty when neither is published. |
| `dimension` | text |  | sector, recipient-country or recipient-region. Empty when nothing is attributed. |
| `vocabulary` | text |  | Vocabulary of the code. Empty means the default vocabulary. |
| `code` | text |  | Attributed code. Empty for an undeclared or unresolved amount. |
| `basis` | text | yes | transaction, activity, activity-percentage, activity-normalised, undeclared or unresolved. |
| `reason` | text |  | Why an unresolved amount was left whole. |
| `percentage` | decimal(31,28) |  | Share applied to the transaction. Empty when nothing is attributed. |
| `amount` | decimal(38,12) | yes | Part of the transaction amount. The parts of one transaction add up to its amount. |
| `converted_amount` | decimal(38,12) |  | Part of the converted amount, divided by the same shares. |

### `sectors`

Each transaction divided once among its sectors. Schema `shares/v1`. Key: `snapshot, dataset, activity_ordinal, transaction_ordinal, share_ordinal`.

| Column | Type | Required | Meaning |
| --- | --- | --- | --- |
| `snapshot` | text | yes | Identity of the exact source bytes. A changed publication has a new value. |
| `dataset` | text | yes | Name of the publication within the snapshot. |
| `activity_ordinal` | uint64 | yes | One-based position of the activity in its publication. |
| `transaction_ordinal` | uint64 | yes | One-based position of the transaction in its activity. |
| `share_ordinal` | uint64 | yes | One-based position of this part within the transaction. |
| `activity_id` | text | yes | The published iati-identifier. It can repeat. Join on the occurrence key. |
| `type_code` | text | yes | Transaction type code, as in the transactions table. |
| `transaction_date` | date | yes | Date the transaction took place. Report periods from this date. |
| `currency` | text |  | Explicit currency, else the activity default. Empty when neither is published. |
| `dimension` | text |  | sector, recipient-country or recipient-region. Empty when nothing is attributed. |
| `vocabulary` | text |  | Vocabulary of the code. Empty means the default vocabulary. |
| `code` | text |  | Attributed code. Empty for an undeclared or unresolved amount. |
| `basis` | text | yes | transaction, activity, activity-percentage, activity-normalised, undeclared or unresolved. |
| `reason` | text |  | Why an unresolved amount was left whole. |
| `percentage` | decimal(31,28) |  | Share applied to the transaction. Empty when nothing is attributed. |
| `amount` | decimal(38,12) | yes | Part of the transaction amount. The parts of one transaction add up to its amount. |
| `converted_amount` | decimal(38,12) |  | Part of the converted amount, divided by the same shares. |

### `valuations`

Conversion outcome and rate provenance for each transaction. Written only when rates are supplied. Schema `valuations/v1`. Key: `snapshot, dataset, activity_ordinal, transaction_ordinal`.

| Column | Type | Required | Meaning |
| --- | --- | --- | --- |
| `snapshot` | text | yes | Identity of the exact source bytes. A changed publication has a new value. |
| `dataset` | text | yes | Name of the publication within the snapshot. |
| `activity_ordinal` | uint64 | yes | One-based position of the activity in its publication. |
| `transaction_ordinal` | uint64 | yes | One-based position of the transaction in its activity. |
| `target` | text | yes | Target currency. |
| `status` | text | yes | converted, or the reason no amount could be priced. |
| `converted_amount` | decimal(38,12) |  | Converted amount rounded half-even to twelve places. |
| `converted_28` | text |  | Converted amount at the full twenty-eight places. |
| `rate_snapshot` | text | yes | Digest of the rate snapshot. |
| `valuation_id` | text | yes | Identity of the snapshot, target, policy, rounding and pricing code version. |
| `series_from` | text |  | Rate series for the source currency. |
| `quote_from` | text |  | Monthly quote for the source currency. |
| `direction_from` | text |  | Quotation direction for the source currency. |
| `series_to` | text |  | Rate series for the target currency. |
| `quote_to` | text |  | Monthly quote for the target currency. |
| `direction_to` | text |  | Quotation direction for the target currency. |

<!-- /iati:schema -->

## Full-model tables

`--full` adds `nodes`, `fields` and `money` for every element and attribute of each record, including organisation files. They use the `record_ordinal` key described in the [iati-arrow guide](../crates/iati-arrow/README.md). Use them for narratives, results, locations, budgets and organisation totals. `money` keeps budgets, planned disbursements and expenditure apart by `kind`, so filter on `kind` before you add amounts.

The full-model reader has no recovery for single records. With `--skip-invalid-records` it leaves out the records the first reading left out. A publication it still cannot accept is refused whole.

## Schema identifiers

A table's schema identifier is stored in its Parquet metadata as `iati.schema`, and for the whole dataset under `settings.tables` and `tables` in the manifest. A new column or a changed meaning gives a new identifier. Readers should check the identifier they were written for.

`transactions/v3` is the first released schema of that table and holds `published_type_code`. Its earlier identifiers were used only by development builds.
