"""Copy an `iati export` dataset into new PostgreSQL tables once and print its totals as CSV.

    python3 -B benchmarks/load_postgres.py DATASET_DIR DSN SCHEMA [REPEAT]

The benchmark uses this to put IATI Crates output behind the same boundary as a tool
that writes PostgreSQL tables. SCHEMA must not exist. REPEAT times the query that many
more times and prints the timings to standard error. The loader is the one in
analytics/dataset.py, which also checks a repeated load. IATI_BENCH_LOAD_JOBS sets how
many publications load at once, 4 by default.
"""

import csv
import os
import statistics
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "analytics"))
import dataset  # noqa: E402

root = Path(sys.argv[1])
jobs = int(os.environ.get("IATI_BENCH_LOAD_JOBS", "4"))
conn, _, totals, rows, seconds, _, _ = dataset.postgres(
    sys.argv[2], root, dataset.manifest(root), sys.argv[3], jobs
)
with conn:
    began = time.perf_counter()
    answer = dataset.tidy(totals())
    first = time.perf_counter() - began
    again = []
    for _ in range(int(sys.argv[4]) if len(sys.argv) > 4 else 0):
        began = time.perf_counter()
        totals()
        again.append(time.perf_counter() - began)
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["type", "period", "currency", "transactions", "amount"])
for kind, year, currency, count, amount in answer:
    out.writerow([kind, year, currency or "", count, format(amount, "f")])
timing = f"rows={rows} load_s={seconds:.3f} first_query_s={first:.4f}"
if again:
    timing += f" repeat_median_s={statistics.median(again):.4f}"
print(timing, file=sys.stderr)
