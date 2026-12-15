"""Eager and lazy Polars, plus optional disposable PostgreSQL replay."""

import sys
from decimal import Decimal
from pathlib import Path

import polars as pl

root = Path(sys.argv[1])
key = ["snapshot", "dataset", "record_ordinal"]
node_key = key + ["node_id"]


def read(table):
    path = str(root / ("*-" + table + ".parquet"))
    df = pl.read_parquet(path)
    assert df.equals(pl.scan_parquet(path).collect())
    return df


nodes, fields, money = map(read, ("nodes", "fields", "money"))
assert not nodes.select(node_key).is_duplicated().any()
assert not money.select(key + ["field_id"]).is_duplicated().any()
assert money.schema["amount"] == pl.Decimal(38, 12)
actual = money.filter((pl.col("kind") == "transaction") & (pl.col("type_code") == "3"))
assert actual.height == 2 and actual["type_label"].to_list() == ["Disbursement"] * 2
assert (
    actual["value_date"][0] == "2019-12-31"
    and actual["transaction_date"][0] == "2020-01-03"
)
assert dict(actual.group_by("currency").agg(pl.col("amount").sum()).rows()) == {
    "GBP": 100,
    "USD": -20,
}
assert dict(
    money.filter(pl.col("kind") != "transaction")
    .group_by("kind")
    .agg(pl.col("amount").sum())
    .rows()
) == {
    "budget": 1000,
    "planned-disbursement": 175,
    "total-budget": 2000,
    "recipient-country-budget": 900,
    "budget-line": 2000,
    "total-expenditure": 800,
    "expense-line": 800,
}
children = nodes.join(fields, on=node_key, how="inner", validate="1:m")
sectors = children.filter(
    pl.col("schema_path") == "/iati-activities/iati-activity/sector"
)
codes = sectors.filter(pl.col("attribute") == "code")
assert codes.height == 2 and codes["label"].null_count() == 0
assert actual.join(codes, on=key, how="semi").height == 2
assert nodes.filter(pl.col("kind") == "location").height == 2
assert nodes.filter(pl.col("kind") == "indicator").height == 1
assert (
    children.filter(
        (pl.col("language") == "fr") & (pl.col("raw") == "Éducation")
    ).height
    == 1
)
# Only a single percentage partition may participate in a weighted join.
weights = sectors.filter(pl.col("attribute") == "percentage").select(key + ["raw"])
assert sum(map(Decimal, weights["raw"])) == 100
for row in actual.iter_rows(named=True):
    match = weights.filter(pl.all_horizontal([pl.col(k) == row[k] for k in key]))
    parts = [row["amount"] * Decimal(raw) / 100 for raw in match["raw"]]
    assert sum(parts) == row["amount"]
print(
    "Polars v3",
    nodes.height,
    "nodes",
    fields.height,
    "fields",
    money.height,
    "monetary rows",
)
if len(sys.argv) == 2:
    sys.exit()
import psycopg



def load(conn, data):
    from replay import load_model

    load_model(conn, data)


with psycopg.connect(sys.argv[2], autocommit=True) as conn:
    conn.execute(Path(__file__).with_name("relational.sql").read_text())
    for _ in range(2):
        load(conn, (nodes, fields, money))
    for changed in [
        (nodes, fields, money.with_columns((pl.col("amount") + 1).alias("amount"))),
        (nodes, fields.slice(1), money),
    ]:
        try:
            load(conn, changed)
        except ValueError:
            pass
        else:
            raise AssertionError("conflict committed")
    assert dict(conn.execute("TABLE by_sector_example").fetchall()) == {
        "GBP": 100,
        "USD": -20,
    }
    assert conn.execute("SELECT count(*) FROM iati_money").fetchone() == (money.height,)
    print("PostgreSQL v3 replay, conflict rollback and sector totals passed")
