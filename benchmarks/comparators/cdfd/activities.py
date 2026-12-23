"""Compare CDFD's rows with IATI Crates' transactions, one activity at a time.

    python3 -I activities.py EXPORT_DIR RUN_DIR

EXPORT_DIR is an `iati export` of the same publications. RUN_DIR is the directory
that run.sh wrote. Needs DuckDB.

CDFD writes rows only for an activity it can place in a country or region, so
totals over a whole corpus differ for a reason that has nothing to do with
arithmetic. This script separates the two questions. For every activity that both
tools report it compares the sum of each transaction type, year and currency. Then
it counts the activities CDFD left out and says what they declare.
"""

import json
import pathlib
import sys

import duckdb

TOLERANCE = "0.000001"


def main():
    export, run = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    # The files of one export, from the manifest. A directory listing could show another.
    tables = json.loads((export / "manifest.json").read_text())["tables"]
    listed = {name: [str(export / path) for path in table["files"]] for name, table in tables.items()}
    summary = json.loads((run / "flatten-summary.json").read_text())
    abandoned = [
        pathlib.PurePosixPath(p["package"]).stem for p in summary["input"]["packages_with_exception"]
    ]
    con = duckdb.connect()
    con.execute("CREATE TABLE abandoned AS SELECT unnest(?::VARCHAR[]) AS dataset", [abandoned])
    con.execute(
        """
        CREATE TABLE ours AS
          SELECT activity_id AS id, dataset, activity_ordinal, type_code AS type,
                 CAST(year(transaction_date) AS VARCHAR) AS year, currency,
                 count(*) AS transactions, sum(amount) AS amount
          FROM read_parquet(?) WHERE type_code IN ('1', '2', '3', '4') GROUP BY ALL
        """,
        [listed["transactions"]],
    )
    con.execute(
        """
        CREATE TABLE theirs AS
          SELECT iati_identifier AS id, split_part(transaction_type, ' ', 1) AS type,
                 substr(transaction_date, 1, 4) AS year, currency_original AS currency,
                 sum(CAST(value_original AS DECIMAL(38, 12))) AS amount
          FROM read_csv(?, all_varchar = true, union_by_name = true) GROUP BY ALL
        """,
        [str(run / "output/csv/transaction-*.csv")],
    )
    con.execute(
        """
        CREATE TABLE declared AS
          SELECT dataset, activity_ordinal,
                 count(*) FILTER (dimension = 'recipient-country' AND transaction_ordinal IS NULL) AS countries,
                 count(*) FILTER (dimension = 'recipient-region' AND transaction_ordinal IS NULL) AS regions
          FROM read_parquet(?) GROUP BY ALL
        """,
        [listed["allocations"]],
    )
    one = lambda sql: con.execute(sql).fetchone()
    both, kept = one("SELECT count(DISTINCT id), sum(transactions) FROM ours"), one(
        "SELECT count(DISTINCT id), sum(transactions) FROM ours WHERE id IN (SELECT id FROM theirs)"
    )
    print(f"activities with a transaction of type 1 to 4: {both[0]}, with {both[1]} transactions")
    print(f"activities CDFD wrote rows for: {kept[0]}, with {kept[1]} transactions")
    cells = one(
        f"""
        SELECT count(*),
               count(*) FILTER (o.amount IS NOT NULL AND t.amount IS NOT NULL AND abs(o.amount - t.amount) <= {TOLERANCE}),
               count(*) FILTER (o.amount IS NOT NULL AND t.amount IS NOT NULL AND abs(o.amount - t.amount) > {TOLERANCE}),
               count(*) FILTER (t.amount IS NULL), count(*) FILTER (o.amount IS NULL)
        FROM (SELECT id, type, year, currency, sum(amount) AS amount FROM ours
              WHERE id IN (SELECT id FROM theirs) GROUP BY ALL) AS o
        FULL JOIN theirs AS t USING (id, type, year, currency)
        """
    )
    print(
        f"sums by activity, type, year and currency in those activities: {cells[0]}. "
        f"Equal within {TOLERANCE}: {cells[1]}. Different: {cells[2]}. "
        f"Only in IATI Crates: {cells[3]}. Only in CDFD: {cells[4]}"
    )
    print("activities CDFD left out, by what they declare:")
    rows = con.execute(
        """
        SELECT CASE WHEN o.dataset IN (SELECT dataset FROM abandoned) THEN 'in a publication CDFD abandoned'
                    WHEN coalesce(d.countries, 0) > 0 THEN 'a recipient country'
                    WHEN coalesce(d.regions, 0) > 0 THEN 'a recipient region and no country'
                    ELSE 'no recipient on the activity' END AS declares,
               count(DISTINCT o.id), sum(o.transactions)
        FROM ours AS o LEFT JOIN declared AS d USING (dataset, activity_ordinal)
        WHERE o.id NOT IN (SELECT id FROM theirs) GROUP BY 1 ORDER BY 2 DESC
        """
    ).fetchall()
    for declares, activities, transactions in rows:
        print(f"  {declares}: {activities} activities, {transactions} transactions")
    for package in summary["input"]["packages_with_exception"]:
        name, reason = pathlib.PurePosixPath(package["package"]).name, str(package["exception"])
        print(f"abandoned: {name[:80]!r}: {reason[:160]!r}")


if __name__ == "__main__":
    main()
