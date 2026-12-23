"""Totals from CDFD's per-country CSV files, as CSV for check_totals.py.

    python3 -I totals.py OUTPUT_DIR original|usd

original  type, period, currency, amount   in the published currency
usd       type, period, code, amount       in US dollars by recipient country or region

CDFD writes one row for every country and sector share of a transaction and keeps
no transaction key, so its output gives amounts and cannot count transactions.
"""

import collections
import csv
import decimal
import glob
import sys

mode = sys.argv[2]
totals = collections.defaultdict(decimal.Decimal)
rows = 0
for path in sorted(glob.glob(sys.argv[1] + "/csv/transaction-*.csv")):
    with open(path, newline="") as source:
        for r in csv.DictReader(source):
            rows += 1
            code, year = r["transaction_type"].split(" ")[0], r["transaction_date"][:4]
            if mode == "original":
                totals[(code, year, r["currency_original"])] += decimal.Decimal(r["value_original"])
            else:
                totals[(code, year, r["country_code"])] += decimal.Decimal(r["value_usd"])
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["type", "period", "currency" if mode == "original" else "code", "amount"])
for key, amount in sorted(totals.items()):
    out.writerow([*key, format(amount, "f")])
print(f"rows={rows}", file=sys.stderr)
