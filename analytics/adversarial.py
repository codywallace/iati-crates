"""Run against a NEW local test cluster only. Arguments are the export root and private socket."""
import os
import sys
from decimal import Decimal
from pathlib import Path

import polars as pl
import psycopg
from psycopg import sql
from replay import MODEL, QUALITY, load_model, load_quality

root = Path(sys.argv[1])
socket = Path(sys.argv[2])
if (not socket.is_absolute() or socket.is_symlink() or socket.stat().st_mode & 0o077
        or os.environ.get("PGHOST") != str(socket) or os.environ.get("PGHOSTADDR")):
    raise SystemExit("Expected isolated owner-only socket")


def db(kind):
    conn = psycopg.connect(host=str(socket), autocommit=True, application_name="iati_disposable")
    assert conn.execute("SHOW listen_addresses").fetchone() == ("",)
    conn.execute(Path(__file__).with_name(kind + ".sql").read_text())
    return conn


def expect_failure(fn):
    try:
        fn()
    except (ValueError, psycopg.Error):
        return
    raise AssertionError("invalid snapshot accepted")


def read(folder, pattern):
    path = root / folder / pattern
    frame = pl.read_parquet(path)
    assert frame.equals(pl.scan_parquet(path).collect())
    return frame


def quality(folder):
    return {k: read(folder, k + ".parquet") for k in QUALITY}


def model(folder):
    return tuple(read(folder, "*-" + k + "s.parquet" if k != "money" else "*-money.parquet") for k in MODEL)


def exercise(kind, prefix, names, loader, data):
    def load(c, rows):
        loader(c, rows if prefix == "q_" else tuple(rows.values()))

    def state(c):
        return [sorted(c.execute(sql.SQL("TABLE {}").format(sql.Identifier(prefix + k))).fetchall(),
                       key=repr) for k in (*names, "complete")]

    last = names[-1]
    name = "records" if prefix == "q_" else "money"
    field = "included" if prefix == "q_" else "amount"
    frame = data[name]
    other = ~pl.col(field) if prefix == "q_" else -pl.col(field)
    bad = frame.head(1).with_columns(other.alias(field))
    with db(kind) as c:
        initial = state(c)
        for row in (frame.head(1), bad):
            for parts in ([row, frame], [frame, row]):
                expect_failure(lambda: load(c, {**data, name: pl.concat(parts)}))
                assert state(c) == initial
        expect_failure(lambda: load(c, dict(list(data.items())[:-1])))
        expect_failure(lambda: load(c, {**data, last: pl.concat([data[last],data[last].head(1)])}))
        assert state(c) == initial
        load(c, data)
        saved = state(c)
        for k, frame in data.items():
            expect_failure(lambda: load(c, {**data, k: frame.slice(1)}))
            assert state(c) == saved
        nullable = "publisher" if prefix == "q_" else "currency"
        changed = data[name].with_columns(pl.lit(None,dtype=pl.String).alias(nullable))
        expect_failure(lambda: load(c, {**data,name:changed}))
        assert state(c) == saved
        load(c, data)
        assert state(c) == saved

    key = "contexts" if prefix == "q_" else "money"
    with db(kind) as c:
        empty = {**data,key:data[key].head(0)}
        load(c, empty)
        saved = state(c)
        expect_failure(lambda: load(c, data))
        assert state(c) == saved
        load(c,empty)
    print(kind, "duplicate orders, rollback, omissions, null changes, additions after empty and retry passed")


exercise("quality", "q_", QUALITY, load_quality, quality("quality"))
exercise("relational", "iati_", MODEL, load_model, dict(zip(MODEL,model("model"),strict=True)))
def no_errors(control):
    """Independent table for these activity controls, including pending evidence."""
    if control["unavailable"] or not control["established"]:
        return "Unknown"
    if control["schema_valid"] is False or control["critical"] or control["errors"]:
        return "Fail"
    if control["unknown_severity"] != 0 or control["critical"] != 0 or control["errors"] != 0:
        return "Unknown"
    return "Pass"


flows=read(".", "reference.parquet")
keys=["snapshot","dataset","activity_ordinal","transaction_ordinal"]
for mode, outcomes, count in [
    ("quality", {"wwf":"Fail","malaria":"Pass"},198),
    ("critical", {"wwf":"Fail","malaria":"Fail"},0),
    ("unresolved", {"wwf":"Unknown","malaria":"Unknown"},0),
    ("keep", {"wwf":"Unknown","malaria":"Unknown"},201),
]:
    data=quality(mode)
    rec=data["records"].filter(pl.col("snapshot")=="review")
    assert rec.height == len(outcomes)
    for row in rec.iter_rows(named=True):
        assert row["scope"] == "Activity" and row["gate_policy"] == "NoErrors"
        assert row["unknown_disposition"] == ("Keep" if mode == "keep" else "Exclude")
        assert row["included"] and row["decision"] is None
        assert no_errors(row) == row["gate_decision"] == outcomes[row["dataset"]]
    keep=[n for n,d in outcomes.items() if d=="Pass" or (d=="Unknown" and mode=="keep")]
    expected=flows.filter(pl.col("dataset").is_in(keep)).select(keys).sort(keys).rows()
    assert len(expected)==count
    eligible=rec.filter(pl.col("gate_included")).rename({"record_ordinal":"activity_ordinal"})
    for lazy in (False,True):
        a,b=(flows.lazy(),eligible.lazy()) if lazy else (flows,eligible)
        result=a.join(b,on=keys[:3],how="semi").select(keys).sort(keys)
        assert (result.collect() if lazy else result).rows()==expected
    with db("quality") as c:
        load_quality(c,data)
        c.execute("CREATE TEMP TABLE tx_keys(snapshot text,dataset text,activity_ordinal bigint,transaction_ordinal bigint)")
        with c.cursor().copy("COPY tx_keys FROM STDIN") as w:
            for row in flows.select(keys).iter_rows():
                w.write_row(row)
        query="""SELECT t.* FROM tx_keys t WHERE EXISTS (SELECT FROM q_records r
          WHERE r.gate_included AND r.scope='Activity' AND r.gate_policy='NoErrors'
          AND (r.snapshot,r.dataset,r.record_ordinal)=(t.snapshot,t.dataset,t.activity_ordinal))
          ORDER BY 1,2,3,4"""
        assert c.execute(query).fetchall()==expected
        if mode=="quality":
            assert sorted(row[0] for row in c.execute("SELECT delta FROM q_change"))==[-1,1]
    print(mode,count,"exact transaction keys")

nodes, fields, money=model("loans")
with db("relational") as c:
    load_model(c,(nodes,fields,money))
    ordered=money.sort("record_ordinal","field_id")
    assert ordered["amount"].to_list()==list(map(Decimal,[100,-20,30,75,12,200,345,500]))
    assert ordered["kind"].to_list()==["transaction"]*4+["interest-received","principal-outstanding","forecast","transaction"]
    assert ordered["currency"].to_list()==["GBP","USD","USD","USD","USD","USD","EUR","USD"]
    assert ordered["year"].to_list()==[None]*4+["2020","2020","2021",None]
    assert ordered["value_date"][6]=="2020-01-01"
    expected=[("transaction/value" if k=="transaction" else "fss/forecast" if k=="forecast" else "crs-add/loan-status/"+k) for k in ordered["kind"]]
    assert ordered["amount_path"].to_list()==["/iati-activities/iati-activity/"+k for k in expected]
    assert c.execute("SELECT * FROM iati_money ORDER BY record_ordinal,field_id").fetchall()==ordered.rows()
    assert c.execute("SELECT count(*) FROM actual_disbursements").fetchone()==(4,)
    # Replay must never hide a precision mismatch behind numeric(38,12) rounding.
    def insert_fraction():
        with c.transaction():
            c.execute("UPDATE iati_money SET amount = 345.0000000000001 WHERE kind='forecast'")
    expect_failure(insert_fraction)
    assert c.execute("SELECT amount FROM iati_money WHERE kind='forecast'").fetchone()==(Decimal(345),)
    assert c.execute("SELECT currency, sum(amount) FROM actual_disbursements GROUP BY 1 ORDER BY 1").fetchall()==[
        ("GBP", Decimal(100)), ("USD", Decimal(555))]
    assert c.execute("""SELECT count(*) FROM iati_money m JOIN iati_node n
      ON (m.snapshot,m.dataset,m.record_ordinal,m.field_id,m.amount_path)=
      (n.snapshot,n.dataset,n.record_ordinal,n.node_id,n.schema_path)""").fetchone()==(8,)
print("7 + 1 facts, five transactions, four disbursements, exact amounts, paths and currencies")
