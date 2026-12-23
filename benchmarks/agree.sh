#!/usr/bin/env bash
# What each tool makes of the same real publications.
#
#   IATI_BENCH_HOME=DIR IATI_BENCH_PYTHON=PYTHON bash benchmarks/agree.sh XML_DIR [NAME]
#
# Real publications have no independently calculated answer, so this run shows agreement
# and not correctness. Each tool's totals by type, year and currency are compared with
# IATI Crates' and the differences are counted and sampled. The tools accept different
# publications, so IATI Tables is also compared on the publications IATI Crates accepted,
# and CDFD on the activities it wrote rows for. Each tool runs once and is timed. Draw no
# ratio from it: they have not done the same work. A tool that fails is recorded with the
# end of its output and the others still run. Results go to $IATI_BENCH_HOME/runs/NAME.
set -uo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HERE="$REPO/benchmarks"
: "${IATI_BENCH_HOME:?Set IATI_BENCH_HOME to a short directory outside the repository}"
PY="${IATI_BENCH_PYTHON:?Set IATI_BENCH_PYTHON to a Python 3.11+ with duckdb, polars, pyarrow and psycopg}"
IATI="${IATI_BIN:-$REPO/target/dist/iati}"
XML="${1:?usage: agree.sh XML_DIR [NAME]}"
NAME="${2:-real}"
WORKERS="${IATI_BENCH_WORKERS:-$(getconf _NPROCESSORS_ONLN)}"
W="$IATI_BENCH_HOME/runs/$NAME"
IT="$HERE/comparators/iati-tables" CDFD="$HERE/comparators/cdfd" IC="$HERE/comparators/iati-cloud"
. "$IT/env.sh"
. "$CDFD/env.sh"
. "$IC/env.sh"
[ -x "$IATI" ] || { echo "Build $IATI first" >&2; exit 2; }
rm -rf "$W"
mkdir -p "$W/logs"

"$IT_PG_BIN/pg_isready" -q -h "$IT_PG_SOCK" -p "$IT_PG_PORT" || bash "$IT/pg.sh" start >/dev/null
solr="$(bash "$IC/solr_ctl.sh" status || true)"
[[ "$solr" == *running* ]] || bash "$IC/solr_ctl.sh" start >/dev/null
bash "$IC/mongo_ctl.sh" start >/dev/null

# One timed run. The second argument lists the exit codes that count as success.
timed() {
  "$PY" -B "$HERE/measure.py" --runs 1 --warmup 0 --accept "$2" --out "$W/$1.json" --logs "$W/logs" \
    --server "postgres=$(head -1 "$IT_PG_DATA/postmaster.pid")" \
    --server "solr=$(cat "$IC_RUN/solr-pid/solr-$IC_SOLR_PORT.pid")" \
    --server "mongo=$(cat "$IC_RUN/mongod.pid")" \
    "$1=$3" > "$W/logs/$1.measure" 2>&1
}
failed() { echo "$1 failed. The end of its output:"; tail -5 "$W/logs/$1.log" 2>/dev/null | cut -c1-300; }
# Differences are expected here, so a mismatch is reported and the run goes on.
agree() { "$PY" -B "$HERE/check_totals.py" "$W/crates.csv" "$@" 2> "$W/logs/differences-$(basename "$1" .csv).txt" || true; }
sample() { head -5 "$W/logs/differences-$1.txt" | cut -c1-200 | sed 's/^/  /'; }

{
  echo "input: $(find "$XML" -name '*.xml' | wc -l | tr -d ' ') files, $(find "$XML" -name '*.xml' -exec cat {} + | wc -c | tr -d ' ') bytes"
  echo "== IATI Crates"
  # Exit code 3 says that some publications were refused. They are named in crates.err.
  if timed crates-totals 0,3 "$IATI totals $XML --skip-refused --format csv > $W/crates.csv 2> $W/crates.err"; then
    echo "refused publications: $(grep -c '^refused' "$W/crates.err")"
    grep 'transactions selected' "$W/crates.err"
  else
    failed crates-totals
    exit 1
  fi
  # A publication is named by its file name without the extension.
  refused="$(sed -n 's/^refused \(.*\)\.xml: .*/\1/p' "$W/crates.err" | sed 's|.*/||' | paste -sd, -)"

  echo "== IATI Tables"
  if timed iati-tables 0 "bash $IT/run.sh $XML agree-$NAME"; then
    bash "$IT/totals.sh" > "$W/iati-tables.csv"
    agree "$W/iati-tables.csv"
    sample iati-tables
    echo "-- on the publications IATI Crates accepted, amounts within 0.000001"
    IT_SKIP="$refused" bash "$IT/totals.sh" > "$W/iati-tables-accepted.csv"
    agree "$W/iati-tables-accepted.csv" --tolerance 0.000001
    sample iati-tables-accepted
  else
    failed iati-tables
  fi

  echo "== CDFD flattener, types 1 to 4, amounts only"
  if timed cdfd-flatten 0 "bash $CDFD/run.sh $XML $W/cdfd"; then
    "$PY" -I "$CDFD/totals.py" "$W/cdfd/output" original > "$W/cdfd.csv" 2>/dev/null
    agree "$W/cdfd.csv" --types 1,2,3,4 --amounts-only --tolerance 0.000001
    sample cdfd
    echo "-- activity by activity"
    "$IATI" export "$XML" --out "$W/crates-export" --skip-refused --quiet > /dev/null 2>&1
    "$PY" -I "$CDFD/activities.py" "$W/crates-export" "$W/cdfd" || echo "the comparison by activity failed"
  else
    failed cdfd-flatten
  fi

  echo "== IATI.cloud, disbursements"
  index="$IC_PY -I $IC/index_local.py --no-instrument --stable-ids --workers $WORKERS"
  # The wrapper exits with 1 when the tool reports any dataset as not indexed in full. On
  # real publications that is expected, so the outcomes are counted and the index is used.
  if timed iati-cloud-index 0,1 "$index --clear --input $XML --report $W/iati-cloud-report.json" &&
    [ -s "$W/iati-cloud-report.json" ]; then
    "$PY" -I - "$W/iati-cloud-report.json" <<'OUTCOMES'
import collections, json, sys

report = json.load(open(sys.argv[1]))
outcomes = collections.Counter(str(d.get("indexing_result"))[:80] for d in report["datasets"])
for outcome, datasets in outcomes.most_common():
    print(f"  {datasets} datasets: {outcome!r}")
print(f"  transactions indexed: {report['solr_num_found'].get('transaction_trimmed')}")
OUTCOMES
    "$IC_PY" -I "$IC/query_local.py" --mode facet > "$W/iati-cloud-query.json"
    "$PY" -I "$IC/totals.py" "$W/iati-cloud-query.json" > "$W/iati-cloud.csv"
    # Solr adds in binary floating point, so a sum is good to about fifteen digits.
    agree "$W/iati-cloud.csv" --types 3 --relative 0.000000000001
    sample iati-cloud
  else
    failed iati-cloud-index
  fi

  echo "== One run of each: elapsed s, processor s with the servers it used, peak process MB"
  "$PY" -B - "$W" <<'REPORT'
import json, sys
from pathlib import Path

uses = {"iati-tables": ("postgres",), "iati-cloud-index": ("solr", "mongo")}
for name in ("crates-totals", "iati-tables", "cdfd-flatten", "iati-cloud-index"):
    path = Path(sys.argv[1]) / f"{name}.json"
    if not path.is_file():
        continue
    run = json.loads(path.read_text())["results"][name]
    servers = sum(run["servers"][s]["cpu_median_s"] for s in uses.get(name, ()) if s in run.get("servers", {}))
    print(f"{name:<18} {run['wall_median_s']:>9.2f} {run['cpu_median_s'] + servers:>9.2f} {run['peak_rss_median'] / 1e6:>7.0f}")
REPORT
} 2>&1 | tee "$W/agreement.txt"
echo "Agreement: $W/agreement.txt  Differences: $W/logs/differences-*.txt"
