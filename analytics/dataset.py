"""Ask one question of an `iati export` dataset in SQL, dataframes and Arrow, then compare the answers.

    python analytics/dataset.py iati-data
    python analytics/dataset.py iati-data --expect totals.csv --sample
    python analytics/dataset.py iati-data --postgres 'application_name=iati_check'

Needs no Rust. Install any of duckdb, polars and pyarrow. Each installed engine
reads the Parquet files that manifest.json lists for a table and totals signed
amounts by transaction type, reporting year and currency. The answers must be
identical: the same groups, the same counts and the same exact decimal sums.
Amounts that declare no currency stay in a group of their own.

The lists are the ones `iati files` prints. They are read here from the
manifest's own `tables` entry, so the check runs where the command is not
installed. One reading of the manifest gives one whole export.

  --expect FILE   compare with `iati totals --format csv`, the Rust reader's answer from the XML
  --sample        also require the known answers for the bundled sample
  --postgres DSN  copy every table into session-local PostgreSQL tables and require the same answer
                  after loading again, after replacing every publication and after an interrupted load
  --schema NAME   with --postgres, keep the tables in this new schema. An existing schema is refused
  --jobs N        with --schema, load N publications at once on separate connections
  --engines LIST  comma separated subset of duckdb, polars and pyarrow that must run
  --repeat N      time N further runs of the query in each engine
  --json FILE     write the timings and the totals
"""

import argparse
import csv
import io
import json
import re
import statistics
import sys
import threading
import time
from decimal import Decimal
from pathlib import Path

TABLES = ("transactions", "allocations", "recipients", "sectors")
# Disbursements in the bundled sample, worked out by hand from its four files.
SAMPLE = [
    ("3", 2017, "CNY", 2, Decimal("350070")),
    ("3", 2017, "GBP", 1, Decimal("800")),
    ("3", 2019, "USD", 1, Decimal("75")),
    ("3", 2020, "GBP", 2, Decimal("200")),
    ("3", 2020, "USD", 3, Decimal("460")),
]
# Two of its three activities declare both education sectors. Each payment still counts once.
SAMPLE_EDUCATION = [
    (2019, "USD", 1, Decimal("75")),
    (2020, "GBP", 2, Decimal("200")),
    (2020, "USD", 3, Decimal("460")),
]


def manifest(root):
    if not (root / "manifest.json").is_file():
        sys.exit(f"{root}: no manifest.json. Give the directory written by iati export")
    found = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    if found.get("format") == "iati-dataset/v1":
        sys.exit(f"{root}: a prototype dataset. Export it into a new directory with iati 0.3 or later")
    if found.get("format") != "iati-dataset/v2":
        sys.exit(f"{root}: manifest.json is not an iati-dataset/v2 manifest")
    return found


def stored(found, root, table):
    """The files of one table in the export this manifest describes.

    Never list the directories instead. They also hold files of earlier exports,
    kept for a while for readers that started before the last one.
    """
    listing = found["tables"].get(table) or {"files": []}
    return [str(root / path) for path in listing["files"]]


def tidy(rows):
    rows = [(str(t), int(y), c or None, int(n), Decimal(a)) for t, y, c, n, a in rows]
    return sorted(rows, key=lambda r: (r[0], r[1], r[2] is None, r[2] or ""))


def statements():
    text = Path(__file__).with_name("dataset.sql").read_text(encoding="utf-8")
    parts = re.split(r"^-- name: (\w+)\n", text, flags=re.MULTILINE)
    return dict(zip(parts[1::2], parts[2::2]))


def start_duckdb(paths):
    import duckdb

    con = duckdb.connect(":memory:")
    for table, files in paths.items():
        if files:  # `iati sql DIR` writes these statements, and a typed empty view for a table without files.
            listed = ", ".join("'" + f.replace("'", "''") + "'" for f in files)
            con.execute(f"CREATE VIEW {table} AS FROM read_parquet([{listed}])")
    text = statements()
    return lambda name="totals": con.execute(text[name]).fetchall()


def start_polars(paths):
    import polars as pl

    def totals(name="totals"):
        return (
            pl.scan_parquet(paths["transactions"])
            .group_by("type_code", pl.col("transaction_date").dt.year().alias("year"), "currency")
            .agg(pl.len().alias("transactions"), pl.col("amount").sum())
            .collect()
            .rows()
        )

    return totals


def start_pyarrow(paths):
    import pyarrow.compute as pc
    import pyarrow.dataset as ds

    def totals(name="totals"):
        columns = ["type_code", "transaction_date", "currency", "amount"]
        table = ds.dataset(paths["transactions"], format="parquet").to_table(columns=columns)
        table = table.append_column("year", pc.year(table["transaction_date"]))
        grouped = table.group_by(["type_code", "year", "currency"]).aggregate(
            [("amount", "count"), ("amount", "sum")]
        )
        names = ("type_code", "year", "currency", "amount_count", "amount_sum")
        return list(zip(*(grouped[name].to_pylist() for name in names)))

    return totals


def postgres(dsn, root, found, schema=None, jobs=1):
    """Copy each publication in its own transaction.

    A publication whose stored files are unchanged is skipped. A changed one replaces
    exactly its own rows, and one that left the dataset is removed. With a schema and
    several jobs, publications load on separate connections at the same time.
    """
    import concurrent.futures
    import hashlib

    import psycopg
    import pyarrow as pa
    import pyarrow.csv
    import pyarrow.parquet as pq
    from psycopg import sql

    def column(field):
        kind = field.type
        if pa.types.is_decimal(kind):
            name = f"numeric({kind.precision},{kind.scale})"
        elif pa.types.is_date(kind):
            name = "date"
        elif pa.types.is_boolean(kind):
            name = "boolean"
        else:
            name = "bigint" if pa.types.is_integer(kind) else "text"
        return sql.SQL("{} {}{}").format(
            sql.Identifier(field.name), sql.SQL(name), sql.SQL("" if field.nullable else " NOT NULL")
        )

    tables = {}
    for publication in found["publications"]:
        for table, file in (publication.get("files") or {}).items():
            tables.setdefault(table, pq.read_schema(root / file["path"]))
    began = time.perf_counter()
    conn = psycopg.connect(dsn, autocommit=True)
    if schema:
        conn.execute(sql.SQL("CREATE SCHEMA {}").format(sql.Identifier(schema)))
    home = schema or "pg_temp"
    kind = sql.SQL("" if schema else "TEMP")

    def named(table):
        return sql.Identifier(home, "iati_" + table)

    def created(table):  # A temporary table is created without a schema name.
        return sql.Identifier(schema, "iati_" + table) if schema else sql.Identifier("iati_" + table)

    for table, layout in tables.items():
        parts = [column(field) for field in layout]
        key = (layout.metadata or {}).get(b"iati.key")
        if key:  # An activity-level declaration has no transaction ordinal, so nulls must compare equal.
            names = sql.SQL(", ").join(map(sql.Identifier, key.decode().split(",")))
            parts.append(sql.SQL("UNIQUE NULLS NOT DISTINCT ({})").format(names))
        conn.execute(
            sql.SQL("CREATE {} TABLE {} ({})").format(kind, created(table), sql.SQL(", ").join(parts))
        )
    # What is stored for each publication. It decides whether a load has anything to do.
    conn.execute(
        sql.SQL(
            "CREATE {} TABLE {} (dataset text PRIMARY KEY, snapshot text NOT NULL, files text NOT NULL)"
        ).format(kind, created("publications"))
    )

    def remove(cur, dataset, snapshot):
        for table in tables:
            cur.execute(
                sql.SQL("DELETE FROM {} WHERE snapshot = %s AND dataset = %s").format(named(table)),
                (snapshot, dataset),
            )

    def store(db, publication, force=False, fail=False):
        """Rows copied for one publication. Everything it does commits or rolls back together."""
        files = publication.get("files") or {}
        if not files:
            return 0
        listed = "".join(f"{table}:{files[table]['sha256']};" for table in sorted(files))
        identity = (publication["snapshot"], hashlib.sha256(listed.encode()).hexdigest())
        rows = 0
        with db.transaction(), db.cursor() as cur:
            cur.execute(
                sql.SQL("SELECT snapshot, files FROM {} WHERE dataset = %s FOR UPDATE").format(
                    named("publications")
                ),
                (publication["dataset"],),
            )
            before = cur.fetchone()
            if before == identity and not force:
                return 0
            if before:
                remove(cur, publication["dataset"], before[0])
            for table in tables:
                if table not in files:
                    continue
                copy = sql.SQL("COPY {} FROM STDIN (FORMAT csv)").format(named(table))
                with cur.copy(copy) as writer:
                    for batch in pq.ParquetFile(root / files[table]["path"]).iter_batches():
                        sink = io.BytesIO()
                        # A missing value is written bare and empty text in quotes. COPY reads
                        # the first as NULL and the second as text, so neither becomes the other.
                        options = pyarrow.csv.WriteOptions(include_header=False, quoting_style="needed")
                        pyarrow.csv.write_csv(batch, sink, options)
                        writer.write(sink.getvalue())
                        rows += batch.num_rows
                if fail:
                    raise InterruptedError("stopped on purpose after the first table")
            cur.execute(
                sql.SQL(
                    "INSERT INTO {} VALUES (%s, %s, %s) ON CONFLICT (dataset)"
                    " DO UPDATE SET snapshot = excluded.snapshot, files = excluded.files"
                ).format(named("publications")),
                (publication["dataset"], *identity),
            )
        return rows

    def load(force=False):
        """Bring the tables in step with the manifest and return the rows copied."""
        current = found["publications"]
        if schema and jobs > 1:
            local = threading.local()

            def one(publication):
                if not hasattr(local, "db"):
                    local.db = psycopg.connect(dsn, autocommit=True)
                    opened.append(local.db)
                return store(local.db, publication, force)

            opened = []
            try:
                with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
                    rows = sum(pool.map(one, current))
            finally:
                for db in opened:
                    db.close()
        else:
            rows = sum(store(conn, publication, force) for publication in current)
        # A publication that left the dataset takes its rows with it.
        kept = [p["dataset"] for p in current if p.get("files")]
        with conn.transaction(), conn.cursor() as cur:
            cur.execute(
                sql.SQL("SELECT dataset, snapshot FROM {} WHERE dataset <> ALL(%s)").format(
                    named("publications")
                ),
                (kept,),
            )
            for dataset, snapshot in cur.fetchall():
                remove(cur, dataset, snapshot)
                cur.execute(
                    sql.SQL("DELETE FROM {} WHERE dataset = %s").format(named("publications")),
                    (dataset,),
                )
        return rows

    def totals():
        return conn.execute(
            sql.SQL(
                "SELECT type_code, extract(year FROM transaction_date)::int, currency, count(*), sum(amount)"
                " FROM {} GROUP BY 1, 2, 3"
            ).format(named("transactions"))
        ).fetchall()

    def counts():
        return {
            table: conn.execute(sql.SQL("SELECT count(*) FROM {}").format(named(table))).fetchone()[0]
            for table in tables
        }

    def interrupted():
        """Replace one publication and stop halfway. True when nothing was left behind."""
        before = counts(), sorted(totals())
        try:
            store(conn, next(p for p in found["publications"] if p.get("files")), force=True, fail=True)
        except InterruptedError:
            pass
        return (counts(), sorted(totals())) == before

    rows = load()
    loaded = time.perf_counter() - began
    return conn, load, totals, rows, loaded, counts, interrupted


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("dataset", type=Path)
    parser.add_argument("--expect", type=Path)
    parser.add_argument("--sample", action="store_true")
    parser.add_argument("--postgres")
    parser.add_argument("--schema")
    parser.add_argument("--jobs", type=int, default=1)
    parser.add_argument("--engines")
    parser.add_argument("--repeat", type=int, default=0)
    parser.add_argument("--json", type=Path)
    args = parser.parse_args()
    root = args.dataset
    found = manifest(root)
    paths = {table: stored(found, root, table) for table in TABLES}
    if not paths["transactions"]:
        sys.exit(f"{root}: the dataset holds no transactions")
    if not found["complete"]:
        summary = found["summary"]
        print(
            f"The last run was incomplete: {summary['stale']} stale and "
            f"{summary['rejected']} rejected publications, {summary['omitted_records']} omitted "
            "records. Totals cover what is stored."
        )
    required = args.engines.split(",") if args.engines else []
    starters = {"duckdb": start_duckdb, "polars": start_polars, "pyarrow": start_pyarrow}
    if set(required) - starters.keys():
        sys.exit(f"Choose engines from {', '.join(starters)}")
    answers, report, run = {}, {}, {}
    for name in required or starters:
        began = time.perf_counter()
        try:
            run[name] = starters[name](paths)
        except ImportError:
            if required:
                sys.exit(f"{name} is not installed")
            print(f"{name:<10} not installed, skipped")
            continue
        try:
            answers[name] = tidy(run[name]())
        except Exception:
            if manifest(root) != found:
                sys.exit(
                    f"{root}: exported again while it was being read, and the earlier files are gone. "
                    "Run this again, or export with a longer --retain"
                )
            raise
        first = time.perf_counter() - began
        again = []
        for _ in range(args.repeat):
            began = time.perf_counter()
            run[name]()
            again.append(time.perf_counter() - began)
        report[name] = {"first_s": round(first, 4), "repeat_s": [round(s, 4) for s in again]}
        timing = f"first {first:.3f} s"
        if again:
            timing += f", then median {statistics.median(again):.4f} s over {len(again)} runs"
        print(f"{name:<10} {len(answers[name])} groups, {timing}")
    if not answers:
        sys.exit("Install duckdb, polars or pyarrow")
    reference = next(iter(answers.values()))
    for name, rows in answers.items():
        if rows != reference:
            sys.exit(f"{name} disagrees with {next(iter(answers))}")

    # The manifest was written by the exporter from the rows it stored.
    by_currency = {}
    for kind, _, currency, count, amount in reference:
        n, total = by_currency.get((kind, currency), (0, Decimal(0)))
        by_currency[(kind, currency)] = (n + count, total + amount)
    recorded = {
        (t["type_code"], t["currency"]): (t["transactions"], Decimal(t["amount"]))
        for t in found["totals"]
    }
    if by_currency != recorded:
        sys.exit("The query results differ from the totals recorded in manifest.json")
    # A later export changes nothing here: the files this manifest lists are never rewritten.
    transactions = sum(row[3] for row in reference)
    who = f"{len(answers)} engines agree on" if len(answers) > 1 else f"{next(iter(answers))} returns"
    checks = [f"{who} {len(reference)} groups and {transactions} transactions"]
    checks.append("manifest totals match")

    if args.expect:
        with open(args.expect, newline="", encoding="utf-8") as source:
            rust = tidy(
                (r["type"], r["period"], r["currency"], r["transactions"], r["amount"])
                for r in csv.DictReader(source)
            )
        if rust != reference:
            sys.exit(f"The query results differ from {args.expect}")
        checks.append(f"{args.expect.name} matches")

    if "duckdb" in run:
        for share in ("recipients", "sectors"):
            if paths[share] and run["duckdb"]("reconcile_" + share):
                sys.exit(f"A transaction's {share} parts do not add up to its amount")
        checks.append("every transaction's shares add up to its amount")
    if args.sample:
        if [row for row in reference if row[0] == "3"] != SAMPLE:
            sys.exit("Unexpected disbursements for the bundled sample")
        if "duckdb" in run:
            if run["duckdb"]("sector_filter") != SAMPLE_EDUCATION:
                sys.exit("Filtering by two sectors changed the payments")
            trace = run["duckdb"]("trace")
            if [(row[0], row[-1]) for row in trace] != [
                ("education", Decimal("100")),
                ("shared-countries", Decimal("100")),
            ]:
                sys.exit("Unexpected transactions behind the 2020 sterling total")
        checks.append("sample answers match")

    if args.postgres:
        conn, load, totals, rows, seconds, counts, interrupted = postgres(
            args.postgres, root, found, args.schema, args.jobs
        )
        with conn:
            first, held = tidy(totals()), counts()
            if first != reference:
                sys.exit("PostgreSQL disagrees with the Parquet engines")
            if sum(held.values()) != rows:
                sys.exit("PostgreSQL holds a different number of rows from the dataset")
            # An unchanged dataset has nothing to load. Loading it anyway replaces every row once.
            if load() != 0 or (tidy(totals()), counts()) != (first, held):
                sys.exit("Loading the dataset again changed PostgreSQL")
            if load(force=True) != rows or (tidy(totals()), counts()) != (first, held):
                sys.exit("Replacing every publication changed the PostgreSQL totals")
            if not interrupted():
                sys.exit("An interrupted load left a partial publication in PostgreSQL")
            again = []
            for _ in range(args.repeat):
                began = time.perf_counter()
                totals()
                again.append(time.perf_counter() - began)
        report["postgres"] = {
            "load_s": round(seconds, 4),
            "rows": rows,
            "repeat_s": [round(s, 4) for s in again],
        }
        print(f"postgres   {rows} rows copied in {seconds:.3f} s, replayed without change")
        checks.append("PostgreSQL matches after a repeated load")

    print(". ".join(check[0].upper() + check[1:] for check in checks) + ".")
    if args.json:
        report["totals"] = [
            {"type": t, "year": y, "currency": c, "transactions": n, "amount": format(a, "f")}
            for t, y, c, n, a in reference
        ]
        args.json.write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
