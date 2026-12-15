"""Reference run. Uses temporary PostgreSQL tables only and never modifies persistent tables."""

from decimal import Decimal, localcontext, ROUND_HALF_EVEN
from pathlib import Path
import sys
import json
from datetime import date
from xml.etree import ElementTree as ET
import polars as pl

ROOT = Path(__file__).parent
NATIVE = {
    ("wwf", "CNY"): 350070,
    ("wwf", "GBP"): 800,
    ("malaria", "NGN"): 8900,
    ("malaria", "GBP"): 712,
}
NETS = {"wwf": Decimal("51014.00"), "malaria": Decimal("979.00")}


def compare_source(frame):
    """Independently recompute all reference flows from XML and rate strings."""
    source = ROOT.parent / "crates/iati-crates/tests/data"
    observations = json.loads((source / "rates.json").read_bytes())["observations"]
    rates = {(o["currency"], o["period"]["year"], o["period"]["month"]): o
             for o in observations}
    for dataset in NETS:
        xml = ET.parse(source / (dataset + ".xml"))
        rows = frame.filter(pl.col("dataset") == dataset).iter_rows(named=True)
        for ordinal, (node, row) in enumerate(zip(xml.findall("iati-activity/transaction"),
                                                    rows, strict=True), 1):
            value = node.find("value")
            day = date.fromisoformat(value.get("value-date"))
            currency = value.get("currency", xml.find("iati-activity").get("default-currency"))
            code = node.find("transaction-type").get("code")
            assert row["activity_ordinal"] == 1 and row["transaction_ordinal"] == ordinal
            assert row["activity_id"] == xml.findtext("iati-activity/iati-identifier")
            assert row["transaction_date"] == date.fromisoformat(node.find("transaction-date").get("iso-date"))
            assert row["value_date"] == day and row["type_code"] == code
            assert row["ref"] == node.get("ref") and row["amount"] == Decimal(value.text)
            assert row["currency"] == currency and row["raw_currency"] == value.get("currency")
            assert row["inherited"] == (value.get("currency") is None)
            if code != "3":
                assert all(row[k] is None for k in frame.columns[16:])
                continue
            quote = rates[currency, day.year, day.month]
            assert row["series_from"] == quote["series"]
            assert row["quote_from"] == quote["rate"]
            assert row["direction_from"] == quote["direction"] == "UnitsPerUsd"
            assert row["target"] == "USD" and row["valuation_id"] and row["rate_snapshot"]
            assert all(row[k] is None for k in ("series_to", "quote_to", "direction_to"))
            with localcontext() as ctx:
                ctx.prec = 100
                expected = Decimal(value.text) / Decimal(quote["rate"])
                assert Decimal(row["converted_28"]) == expected.quantize(
                    Decimal("1e-28"), rounding=ROUND_HALF_EVEN
                )


def verify(frame):
    compare_source(frame)
    assert frame.shape[0] == 201
    assert frame.schema["amount"] == pl.Decimal(38, 12)
    assert frame.schema["transaction_date"] == pl.Date
    assert frame["converted_28"].null_count() == 16
    assert frame["raw_currency"].null_count() == frame["inherited"].sum()
    selected = frame.filter(pl.col("type_code") == "3")
    assert selected.height == 185
    sums = selected.group_by("dataset", "currency").agg(pl.col("amount").sum())
    assert {(k, c): v for k, c, v in sums.iter_rows()} == NATIVE
    with localcontext() as ctx:
        ctx.prec = 80
        for k, v in NETS.items():
            amounts = selected.filter(pl.col("dataset") == k)["converted_28"]
            net = sum(map(Decimal, amounts))
            assert net.quantize(Decimal("0.01"), rounding=ROUND_HALF_EVEN) == v
    print(
        "Reconciled 201 rows, 185 disbursements, four native buckets and both USD totals"
    )


def postgres(frame, url):
    import psycopg

    with psycopg.connect(url, autocommit=True) as conn:
        for _ in range(2):
            with conn.transaction():
                conn.execute((ROOT / "stage.sql").read_text())
                with conn.cursor().copy("COPY incoming FROM STDIN") as copy:
                    for row in frame.iter_rows():
                        copy.write_row(row)
                conn.execute((ROOT / "merge.sql").read_text())
                assert conn.execute("SELECT count(*) FROM iati_flow").fetchone() == (
                    201,
                )
                assert conn.execute(
                    "SELECT count(*) FROM iati_valuation"
                ).fetchone() == (185,)
                nets = conn.execute(
                    "SELECT dataset,sum(amount) FROM iati_valuation GROUP BY dataset"
                )
                assert {
                    k: v.quantize(Decimal("0.01"), rounding=ROUND_HALF_EVEN)
                    for k, v in nets
                } == NETS
                buckets = conn.execute(
                    "SELECT dataset,currency,sum(amount) FROM iati_flow WHERE type_code='3' GROUP BY dataset,currency"
                )
                assert {(k, c): v for k, c, v in buckets} == NATIVE
                data = conn.execute(
                    "SELECT * FROM iati_flow ORDER BY dataset,activity_ordinal,transaction_ordinal"
                ).fetchall()
                assert data == [
                    r[:16]
                    for r in frame.sort(
                        "dataset", "activity_ordinal", "transaction_ordinal"
                    ).iter_rows()
                ]
                valuations = conn.execute(
                    "SELECT * FROM iati_valuation ORDER BY dataset,activity_ordinal,transaction_ordinal"
                ).fetchall()
                expected = [
                    (*r[:4],r[16],r[17],"monthly-value-date-even28/v1",Decimal(r[18]),
                     r[19],r[20],Decimal(r[21]),None,r[23],r[24],r[25])
                    for r in frame.filter(pl.col("type_code") == "3").sort(
                        "dataset", "activity_ordinal", "transaction_ordinal"
                    ).iter_rows()
                ]
                assert valuations == expected
        # Reusing a key with changed financial content must abort the transaction.
        for column in ("amount", "converted_28"):
            try:
                with conn.transaction():
                    conn.execute((ROOT / "stage.sql").read_text())
                    with conn.cursor().copy("COPY incoming FROM STDIN") as copy:
                        copy.write_row(frame.row(0))
                    conn.execute(f"UPDATE incoming SET {column} = {column} + 1")
                    conn.execute((ROOT / "merge.sql").read_text())
            except psycopg.errors.RaiseException as error:
                assert "Conflicting content" in str(error)
            else:
                raise AssertionError(f"accepted a changed {column}")
        print(
            "PostgreSQL", conn.info.server_version, "replayed twice without duplicates"
        )


if __name__ == "__main__":
    eager = pl.read_parquet(sys.argv[1])
    lazy = pl.scan_parquet(sys.argv[1]).collect()
    assert eager.equals(lazy)
    verify(eager)
    verify(lazy)
    if len(sys.argv) == 3:
        postgres(eager, sys.argv[2])
