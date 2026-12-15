"""Derive the monetary path contract. Optionally exercise every path through Parquet and Polars."""
import argparse
import csv
from decimal import Decimal
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = ROOT / "crates/iati-schema"


def inventory():
    with (SCHEMA / "schema-paths.tsv").open() as source:
        for row in csv.DictReader(source, delimiter="\t"):
            if (row["category"], row["scalar"]) == ("element", "Decimal"):
                path = row["path"]
                parent, leaf = path.split("/")[-2:]
                yield row["version"], path.split("/")[2], path, parent if leaf == "value" else leaf


def exercise(rows):
    import polars as pl

    for path in sorted((SCHEMA / "tests/data").glob("v20*-iati-*.xml")):
        v, kind = path.stem.split("-", 1)
        expected = sorted((p, k) for version, record, p, k in rows
                          if "v" + version.replace(".", "") == v and p.split("/")[1] == kind)
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "sample.xml"
            # The schema generator deliberately uses more precision than this sink supports.
            source.write_text(path.read_text().replace("-123.456789012345678901234567890", "-123.456789012345"))
            out = Path(tmp) / "output"
            subprocess.run(["cargo", "run", "--quiet", "--locked", "-p", "iati-crates",
                            "--example", "relational", "--features", "analytics,legacy", "--", out, source],
                           cwd=ROOT, check=True)
            file = out / "0-money.parquet"
            m = pl.read_parquet(file)
            if not (expected and sorted(m.select("amount_path", "kind").rows()) == expected
                    and m.equals(pl.scan_parquet(file).collect()) and m["field_id"].n_unique() == len(m)
                    and set(m["amount"]) == {Decimal("-123.456789012345")}):
                raise ValueError(f"Money mismatch in {path.name}")
            print(path.name, len(m), "paths verified")


def organisation():
    """Reconstruct each amount once through the v3 keys, with independent native values."""
    import polars as pl

    fixture = ROOT / "crates/iati-crates/tests/data/zambia-2.03.xml"
    with (ROOT / "scripts/fixtures/zambia-2.03.tsv").open() as f:
        expected = list(csv.DictReader(f, delimiter="\t"))
    with tempfile.TemporaryDirectory() as tmp:
        for revision in ("v1", "v2"):
            dest = Path(tmp) / revision
            subprocess.run(
                [
                    "cargo",
                    "run",
                    "--quiet",
                    "--locked",
                    "-p",
                    "iati-crates",
                    "--example",
                    "relational",
                    "--features",
                    "analytics",
                    "--",
                    dest,
                    fixture,
                    "demo",
                    revision,
                ],
                cwd=ROOT,
                check=True,
            )

            def rows(table):
                path = dest / ("0-" + table + ".parquet")
                df = pl.read_parquet(path)
                if not df.equals(pl.scan_parquet(path).collect()):
                    raise ValueError("Eager and lazy readers differ")
                for row in df.iter_rows(named=True):
                    if (row["dataset"], row["snapshot"], row["record_ordinal"]) != ("demo", revision, 1):
                        raise ValueError("Wrong occurrence key")
                    yield row

            nodes = {n["node_id"]: n for n in rows("nodes")}
            fields = {(f["node_id"], f["attribute"]): f["raw"] for f in rows("fields")}

            def child(parent, name):
                found = [k for k, n in nodes.items() if n["parent_id"] == parent and n["kind"] == name]
                if len(found) != 1:
                    raise ValueError("Expected one " + name)
                return found[0]

            if (
                fields[child(1, "organisation-identifier"), None],
                fields[child(1, "reporting-org"), "ref"],
            ) != ("XM-DEMO-1001",) * 2:
                raise ValueError("Wrong organisation identity")
            targets = {
                "recipient-country-budget": ("recipient-country", "code"),
                "recipient-region-budget": ("recipient-region", "code"),
                "recipient-org-budget": ("recipient-org", "ref"),
            }
            amounts = list(rows("money"))
            if len({m["field_id"] for m in amounts}) != 8 or len(expected) != 8:
                raise ValueError("Expected eight distinct amounts")
            for m, e in zip(amounts, expected, strict=True):
                owner = m["node_id"]
                line = m["kind"] in {"budget-line", "expense-line"}
                header = nodes[owner]["parent_id"] if line else owner
                element = nodes[header]["kind"]
                target = ""
                if element in targets:
                    name, attribute = targets[element]
                    target = fields[child(header, name), attribute]
                actual = dict(
                    element=element,
                    target=target,
                    status=fields.get((header, "status"), ""),
                    start=fields[child(header, "period-start"), "iso-date"],
                    end=fields[child(header, "period-end"), "iso-date"],
                    line_ref=fields.get((owner, "ref"), ""),
                    amount=fields[m["field_id"], None],
                    currency=m["currency"],
                    value_date=m["value_date"],
                    currency_source={"explicit": "value", "default-currency": "organisation"}[
                        m["currency_source"]
                    ],
                )
                if (
                    actual != e
                    or m["amount"] != Decimal(e["amount"])
                    or m["transaction_ordinal"] is not None
                    or nodes[m["field_id"]]["parent_id"] != owner
                    or fields.get((m["field_id"], "currency"), fields[1, "default-currency"])
                    != m["currency"]
                    or (not line and (m["period_start"], m["period_end"]) != (e["start"], e["end"]))
                ):
                    raise ValueError(f"Zambia fixture mismatch {actual} vs {e}")
            print(
                "Organisation", revision, "8 occurrences, ZM USD 250000.00, partial lines USD 150000.00"
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--exercise", action="store_true")
    args = parser.parse_args()
    rows = list(inventory())
    table = ROOT / "docs/monetary-paths.tsv"
    text = "version\trecord\tamount_path\tkind\n" + "".join("\t".join(r) + "\n" for r in rows)
    if args.write:
        table.write_text(text)
    if table.read_text() != text or len(rows) != 50:
        raise ValueError("Review monetary path coverage")
    if args.exercise:
        exercise(rows)
        organisation()
