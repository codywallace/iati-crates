"""Totals CSV from the report query_local.py writes, for check_totals.py.

    python3 -I totals.py QUERY_REPORT.json

The report covers one transaction type. Solr stores amounts as binary floating point,
so compare with a tolerance.
"""

import csv
import json
import sys

report = json.load(open(sys.argv[1]))
code = report["filters"][0].rsplit(":", 1)[1]
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["type", "period", "currency", "transactions", "amount"])
for group in report["facet"]["groups"]:
    out.writerow([code, group["year"], group["currency"], group["count"], repr(group["sum_value"])])
