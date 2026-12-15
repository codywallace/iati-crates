"""Reprice the compact fixtures offline. Optionally check every row against the original ZIP."""

import argparse
import json
import zipfile
from contextlib import nullcontext
from decimal import ROUND_HALF_EVEN, Decimal, localcontext
from hashlib import sha256
from pathlib import Path
from xml.etree import ElementTree as ET

FIXTURES = Path(__file__).resolve().parents[1] / "crates/iati-crates/tests/data"
SOURCES = {
    "usaid": ("usaid/usaid-bo", "414e13f6105fbfea1dd128271e2f0e6c00153e9649c6e8a8b6f2c7094bba5682"),
    "wwf": ("wwf-uk/wwf-uk-cn", "4269dcc11add87e8ef3b051366a65944a86bbff27588a80ce7debc805c4a757c"),
    "malaria": ("malariaconsortium/malariaconsortium-v4", "656eb6adbf6748776db5a118df0b15b70cfca9032e04b7282e16f2012639a823"),
}


def flows(doc, ids, disbursements_only):
    for a in doc.findall("iati-activity"):
        identifier = a.findtext("iati-identifier").strip()
        if ids and identifier not in ids:
            continue
        for t in a.findall("transaction"):
            code = t.find("transaction-type").get("code")
            if disbursements_only and code != "3":
                continue
            v = t.find("value")
            yield (identifier, code, t.find("transaction-date").get("iso-date"),
                   v.get("value-date"), Decimal(v.text), v.get("currency"), a.get("default-currency"))


# Count code 3, count all other flows and compare independently calculated USD.
CONTROLS = {
    "usaid": (202, 0, "28183938.00"),
    "wwf": (3, 0, "928766.78"),
    "malaria": (182, 16, "459429.00"),
}


SYNTHETIC = {"usaid": (202, 0, "20010.00"), "wwf": (3, 0, "51014.00"),
             "malaria": (182, 16, "979.00")}


def verify(name, rows, rates, controls):
    amounts = {}
    count = 0
    with localcontext(prec=90, rounding=ROUND_HALF_EVEN):
        total = Decimal(0)
        for _, code, _, value_date, amount, currency, default in rows:
            if code != "3":
                continue
            currency = currency or default
            year, month = map(int, value_date[:7].split("-"))
            units = Decimal(1) if currency == "USD" else rates[currency, year, month]
            total += (amount / units).quantize(Decimal("1e-28"))
            amounts[currency] = amounts.get(currency, 0) + amount
            count += 1
        observed = count, len(rows) - count, str(total.quantize(Decimal("0.01")))
        if observed != controls[name]:
            raise ValueError(f"{name}: {observed} differs from {controls[name]}")
        print(name, len(rows), amounts, "USD", observed[-1])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("zip", nargs="?", type=Path, help="reviewed Bulk Data Service snapshot")
    parser.add_argument("--inputs", type=Path, help="private original projections and snapshot")
    args = parser.parse_args()
    if bool(args.zip) != bool(args.inputs):
        parser.error("supply both the private --inputs directory and source ZIP, or neither")
    directory = args.inputs or FIXTURES
    observations = json.loads((directory / "rates.json").read_bytes())["observations"]
    rates = {}
    for row in observations:
        key = row["currency"], row["period"]["year"], row["period"]["month"]
        rate = Decimal(row["rate"])
        if row["direction"] != "UnitsPerUsd" or rate <= 0 or key in rates:
            raise ValueError(f"Unexpected observation for {key}")
        rates[key] = rate
    if len(rates) != 189:
        raise ValueError("Unexpected rate coverage")
    with zipfile.ZipFile(args.zip) if args.zip else nullcontext() as archive:
        for name, (member, digest) in SOURCES.items():
            projected = list(flows(ET.parse(directory / f"{name}.xml"), None, False))
            if archive is not None:
                source = archive.read(f"iati-data/datasets/{member}.xml")
                if sha256(source).hexdigest() != digest:
                    raise ValueError(f"Source drift in {member}")
                ids = {r[0] for r in projected} if name != "usaid" else None
                expected = list(flows(ET.fromstring(source), ids, name == "usaid"))
                if not expected or expected != projected:
                    raise ValueError(f"Different projected rows in {member}")
            verify(name, projected, rates, CONTROLS if args.inputs else SYNTHETIC)


if __name__ == "__main__":
    main()
