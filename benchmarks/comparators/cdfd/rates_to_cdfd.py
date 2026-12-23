#!/usr/bin/env python
"""Convert an `iati-fx/monthly-average/v1` JSON snapshot (the Rust project's rate fixture format)
into the CSV layout CDFD's flattener loads (exchangerates.CurrencyConverter(source=...)).

    rates_json_to_cdfd_csv.py RATES.json OUT.csv --base-csv PINNED_IMF.csv [--stamp daily|month-end]

Why this exists: to compare analytical rules rather than rate vintages, both tools must price with
the same numbers.  CDFD reads only the first three CSV columns (Date, Rate, Currency; rate = currency
units per 1 USD, value_usd = value / rate) and always picks the row whose Date is NEAREST to the
transaction's value-date (earlier row on a tie, no maximum gap).

  --stamp daily      (default) one row per calendar day of every observed month, all carrying that
                     month's rate.  Any value date inside an observed month then gets exactly that
                     month's rate, i.e. "monthly rate of the month of the value date".
  --stamp month-end  one row per observation dated on the last day of the month, which is how CDFD's
                     production rates file is laid out (nearest month-end then applies, so the first
                     half of a month is usually priced with the PREVIOUS month's observation).

--base-csv is required because CDFD also converts every transaction to EUR (hard-coded 'EUR' lookup)
and to the recipient country's local currency; a rates file without EUR makes every file fail with
UnknownCurrencyException('Unknown currency: EUR').  All rows of the base file are kept EXCEPT rows
for currencies present in the JSON, which are replaced wholesale by the converted observations.
Outside the JSON's month range CDFD will still clamp to the nearest converted row (it never reports a
missing rate) - a rule difference this script cannot remove.
"""
import argparse
import calendar
import csv
import hashlib
import json
from decimal import Decimal

HEADER = ["Date", "Rate", "Currency", "Frequency", "Source", "Country code", "Country"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("rates_json")
    ap.add_argument("out_csv")
    ap.add_argument("--base-csv", required=True)
    ap.add_argument("--stamp", choices=["daily", "month-end"], default="daily")
    args = ap.parse_args()

    with open(args.rates_json) as fh:
        snap = json.load(fh)
    if snap.get("format") != "iati-fx/monthly-average/v1":
        raise SystemExit("unexpected format %r" % snap.get("format"))
    rows = []
    currencies = set()
    for o in snap["observations"]:
        rate = Decimal(o["rate"])
        if o["direction"] == "UnitsPerUsd":
            pass
        elif o["direction"] == "UsdPerUnit":
            rate = Decimal(1) / rate
        else:
            raise SystemExit("unknown direction %r" % o["direction"])
        y, m = o["period"]["year"], o["period"]["month"]
        last = calendar.monthrange(y, m)[1]
        days = range(1, last + 1) if args.stamp == "daily" else [last]
        currencies.add(o["currency"])
        for d in days:
            rows.append(["%04d-%02d-%02d" % (y, m, d), str(rate), o["currency"], "M",
                         "%s (%s)" % (snap.get("provider", ""), args.stamp), "", ""])
    kept = 0
    with open(args.base_csv, newline="") as fh, open(args.out_csv, "w", newline="") as out:
        r = csv.reader(fh)
        w = csv.writer(out, lineterminator="\n")
        header = next(r)
        if header[:3] != HEADER[:3]:
            raise SystemExit("unexpected base header %r" % header)
        w.writerow(HEADER)
        for row in r:
            if row[2] not in currencies:
                w.writerow(row)
                kept += 1
        for row in sorted(rows, key=lambda x: (x[2], x[0])):
            w.writerow(row)
    with open(args.out_csv, "rb") as fh:
        digest = hashlib.sha256(fh.read()).hexdigest()
    print("observations=%d currencies=%s stamp=%s converted_rows=%d base_rows_kept=%d sha256=%s"
          % (len(snap["observations"]), ",".join(sorted(currencies)), args.stamp, len(rows), kept, digest))


if __name__ == "__main__":
    main()
