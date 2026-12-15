"""Replay complete synthetic validation batches. Optional, temporary PostgreSQL objects only."""

import argparse
from decimal import Decimal, localcontext
from pathlib import Path

import polars as pl
from check import NATIVE, NETS, verify

parser = argparse.ArgumentParser()
parser.add_argument("quality", type=Path)
parser.add_argument("flows", type=Path)
parser.add_argument("dsn", nargs="?")
parser.add_argument("--relational", type=Path)
args = parser.parse_args()
root = args.quality
flows = pl.read_parquet(args.flows)
tables = {}
for name in ("documents", "issues", "contexts", "records", "local"):
    path = root / (name + ".parquet")
    frame = pl.read_parquet(path)
    assert frame.equals(pl.scan_parquet(path).collect())
    tables[name] = frame
docs, issues, contexts, records, local = tables.values()
assert [t.height for t in tables.values()][:4] == [5, 8, 12, 6]
assert local.filter(pl.col("layer") == "Codelist").height > 0
assert records.filter(pl.col("unavailable") == "Pending").height == 1
key = ["snapshot", "dataset", "record_ordinal"]
assert not records.select(key).is_duplicated().any()
assert (
    contexts.join(issues, on=["report_sha256", "issue_ordinal"], validate="m:1").height
    == 12
)
assert docs["report_sha256"].n_unique() == 5
review = records.filter(pl.col("kind") == "Activity").rename(
    {"record_ordinal": "activity_ordinal"}
)
link = ["snapshot", "dataset", "activity_ordinal"]
annotated = flows.join(
    review, on=link, how="left", validate="m:1", maintain_order="left"
)
assert annotated.select(flows.columns).equals(flows)
assert annotated["included"].all() and annotated["report_sha256"].null_count() == 0
verify(annotated.select(flows.columns))
matches = issues.filter((~pl.col("file_scope")) & (pl.col("severity") == "error"))
affected = annotated.filter(pl.col("established")).join(
    matches, on=["report_sha256", "group_ordinal"], how="semi"
)
assert affected.height == 3 and affected["dataset"].unique().to_list() == ["wwf"]
gate = ((pl.col("scope")=="Activity") & (pl.col("gate_policy")=="NoErrors")
        & (pl.col("unknown_disposition")=="Exclude") & pl.col("gate_included")
        & (pl.col("gate_decision")=="Pass"))
selected=annotated.filter(gate).select(flows.columns)
assert selected.equals(flows.filter(pl.col("dataset")=="malaria"))
assert selected.equals(annotated.lazy().filter(gate).select(flows.columns).collect())
print("Synthetic issue selection retained 3 rows. Explicit NoErrors retained 198.")
if args.relational:

    def read(name):
        return pl.read_parquet(args.relational / ("*-" + name + ".parquet"))

    dims = (
        read("nodes")
        .join(read("fields"), on=key + ["node_id"], validate="1:m")
        .filter(
            (pl.col("attribute") == "code")
            & pl.col("schema_path").is_in(
                [
                    "/iati-activities/iati-activity/sector",
                    "/iati-activities/iati-activity/recipient-country",
                ]
            )
        )
        .select(key + ["kind", "raw", "label"])
    )
    # Keep dimensional counts separate from monetary facts.
    eligible = records.filter(pl.col("established") & (pl.col("errors") > 0))
    by_dimension = dims.join(eligible, on=key, how="semi")
    assert set(by_dimension["raw"]) == {"11110", "11120", "KE"}
    assert by_dimension["label"].null_count() == 0
    assert by_dimension.select(key).unique().height == 1
    actual = read("money").filter(pl.col("kind") == "transaction")
    assert actual.join(by_dimension, on=key, how="semi").equals(actual)
    print("Country and sector predicates preserved both actual flows.")
if not args.dsn:
    raise SystemExit(0)
import psycopg
from psycopg import sql


def load(conn, batch):
    from replay import load_quality

    load_quality(conn, batch)


here = Path(__file__).parent
with psycopg.connect(args.dsn, autocommit=True) as conn:
    conn.execute((here / "quality.sql").read_text())
    with conn.transaction():
        conn.execute((here / "stage.sql").read_text())
        with conn.cursor().copy("COPY incoming FROM STDIN") as writer:
            for row in flows.iter_rows():
                writer.write_row(row)
        conn.execute((here / "merge.sql").read_text())

    def totals(relation):
        rows = conn.execute(
            sql.SQL(
                "SELECT dataset,currency,sum(amount),sum(converted_28::numeric) FROM {} WHERE type_code='3' GROUP BY 1,2"
            ).format(sql.Identifier(relation))
        ).fetchall()
        assert {(k, c): n for k, c, n, _ in rows} == NATIVE
        with localcontext() as ctx:
            ctx.prec = 90
            for k, net in NETS.items():
                assert (
                    sum(v for name, _, _, v in rows if name == k).quantize(
                        Decimal("0.01")
                    )
                    == net
                )
        return sorted(rows)

    # One explicitly selected USD valuation per transaction. Reject
    # ambiguous rate snapshots before joining them to the native flows.
    conn.execute("""CREATE TEMP TABLE selected_usd AS
        SELECT snapshot,dataset,activity_ordinal,transaction_ordinal,amount AS converted_28
        FROM iati_valuation WHERE target='USD' AND policy='monthly-value-date-even28/v1'""")
    conn.execute(
        "ALTER TABLE selected_usd ADD PRIMARY KEY(snapshot,dataset,activity_ordinal,transaction_ordinal)"
    )
    conn.execute("""CREATE TEMP VIEW priced AS SELECT f.*,p.converted_28 FROM iati_flow f
      LEFT JOIN selected_usd p USING(snapshot,dataset,activity_ordinal,transaction_ordinal)""")
    expected = totals("priced")
    conn.execute("""CREATE TEMP VIEW enriched AS SELECT f.* FROM priced f
      JOIN q_records r ON (r.snapshot,r.dataset,r.record_ordinal)=(f.snapshot,f.dataset,f.activity_ordinal)
      WHERE r.kind='Activity'""")
    for _ in range(2):
        load(conn, tables)
        assert totals("enriched") == expected
    keys = link+["transaction_ordinal"]
    assert conn.execute("""SELECT f.snapshot,f.dataset,f.activity_ordinal,f.transaction_ordinal
        FROM iati_flow f WHERE EXISTS (SELECT FROM q_no_errors r WHERE
        (r.snapshot,r.dataset,r.record_ordinal)=(f.snapshot,f.dataset,f.activity_ordinal))
        ORDER BY 1,2,3,4""").fetchall()==selected.select(keys).sort(keys).rows()
    for change in [
        dict(tables, contexts=contexts.slice(1)),
        dict(tables, records=records.with_columns(pl.lit(False).alias("included"))),
    ]:
        try:
            load(conn, change)
        except ValueError:
            pass
        else:
            raise AssertionError("conflict accepted")
    assert totals("enriched") == expected
    assert conn.execute("SELECT count(*) FROM enriched").fetchone() == (201,)
    assert conn.execute(
        "SELECT sum(included),sum(unresolved),sum(unavailable) FROM publisher_quality"
    ).fetchone() == (6, 1, 1)
    assert conn.execute(
        "SELECT delta FROM q_change WHERE old_snapshot='example-v2' AND new_snapshot='corrected'"
    ).fetchall() == [(-1,)]
    assert (
        conn.execute("""SELECT count(*) FROM iati_flow f WHERE EXISTS (
      SELECT FROM q_affected r WHERE (r.snapshot,r.dataset,r.record_ordinal)=(f.snapshot,f.dataset,f.activity_ordinal))""").fetchone()
        == (3,)
    )
    if args.relational:
        conn.execute(
            "CREATE TEMP TABLE q_dimension (snapshot text, dataset text, record_ordinal bigint, kind text, code text, label text)"
        )
        with conn.cursor().copy("COPY q_dimension FROM STDIN") as writer:
            for row in dims.iter_rows():
                writer.write_row(row)
        assert conn.execute("""SELECT count(*) FROM q_affected r WHERE EXISTS(
             SELECT FROM q_dimension d WHERE (d.snapshot,d.dataset,d.record_ordinal)=(r.snapshot,r.dataset,r.record_ordinal)
             AND d.kind='sector' AND d.code IN ('11110','11120'))""").fetchone() == (1,)
    print(
        "PostgreSQL quality joins, snapshot comparison, duplicate replay and conflict rollback passed."
    )
