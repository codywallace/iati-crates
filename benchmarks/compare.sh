#!/usr/bin/env bash
# Compare IATI Crates with IATI Tables, the CDFD flattener and IATI.cloud on one
# synthetic corpus, then check every tool's answer against the generator's own totals.
#
#   export IATI_BENCH_HOME=~/iati-bench            # short path outside the repository
#   export IATI_BENCH_PYTHON=~/iati-bench/analyst/bin/python   # duckdb, polars, pyarrow, psycopg
#   bash benchmarks/compare.sh [NAME] [RUNS] [FILES] [ACTIVITIES] [TRANSACTIONS]
#
# Defaults: NAME=S RUNS=5 and 20 files of 250 activities with 20 transactions each.
# Build the comparators first with benchmarks/comparators/*/setup.sh and the command with
# cargo build --locked --profile dist -p iati-cli. Results go to $IATI_BENCH_HOME/runs/NAME.
#
# Timed commands run in rotating order after one warm-up round. Each starts from an empty
# destination. Servers the comparators need are started before timing and reported apart.
#
# IATI_BENCH_STAGE=validate repeats only the checks for a run that has already been timed.
set -euo pipefail
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HERE="$REPO/benchmarks"
: "${IATI_BENCH_HOME:?Set IATI_BENCH_HOME to a short directory outside the repository}"
PY="${IATI_BENCH_PYTHON:?Set IATI_BENCH_PYTHON to a Python 3.11+ with duckdb, polars, pyarrow and psycopg}"
IATI="${IATI_BIN:-$REPO/target/dist/iati}"
NAME="${1:-S}" RUNS="${2:-5}" FILES="${3:-20}" ACTIVITIES="${4:-250}" TRANSACTIONS="${5:-20}"
WORKERS="${IATI_BENCH_WORKERS:-$(getconf _NPROCESSORS_ONLN)}"
W="$IATI_BENCH_HOME/runs/$NAME"
CORPUS="$W/corpus" REVISED="$W/revised"
IT="$HERE/comparators/iati-tables" CDFD="$HERE/comparators/cdfd" IC="$HERE/comparators/iati-cloud"
. "$IT/env.sh"
. "$CDFD/env.sh"
. "$IC/env.sh"
[ -x "$IATI" ] || { echo "Build $IATI first" >&2; exit 2; }

STAGE="${IATI_BENCH_STAGE:-all}"
RATES="$W/corpus-rates.json"
if [ "$STAGE" = validate ]; then
  [ -f "$W/results.json" ] || { echo "$W has no timed run to check" >&2; exit 2; }
else
  rm -rf "$W"
  mkdir -p "$W"
  "$PY" -B "$HERE/synthetic.py" "$CORPUS" --files "$FILES" --activities "$ACTIVITIES" --transactions "$TRANSACTIONS"
  "$PY" -B "$HERE/synthetic.py" "$REVISED" --files "$FILES" --activities "$ACTIVITIES" --transactions "$TRANSACTIONS" --revise 0 >/dev/null
  "$CDFD_PY" -I "$CDFD/rates_to_cdfd.py" "$RATES" "$W/rates-cdfd.csv" \
    --base-csv "$CDFD_REFDATA/codeforiati.org/imf-exchangerates/imf_exchangerates.csv" --stamp daily >/dev/null
fi
CHANGED="$(ls "$REVISED"/*.xml | head -1)"

# Servers. IATI Crates needs none. Its PostgreSQL rows use the same private server as IATI Tables.
"$IT_PG_BIN/pg_isready" -q -h "$IT_PG_SOCK" -p "$IT_PG_PORT" || bash "$IT/pg.sh" start >/dev/null
bash "$IT/pg.sh" createdb iaticrates >/dev/null 2>&1 || true
solr="$(bash "$IC/solr_ctl.sh" status || true)"
[[ "$solr" == *running* ]] || bash "$IC/solr_ctl.sh" start >/dev/null
bash "$IC/mongo_ctl.sh" start >/dev/null
DSN="host=127.0.0.1 port=$IT_PG_PORT user=$IT_PG_USER dbname=iaticrates"
psql_crates() { "$IT_PG_BIN/psql" -X -q -h "$IT_PG_SOCK" -p "$IT_PG_PORT" -U "$IT_PG_USER" -d iaticrates "$@"; }
export -f psql_crates
export IT_PG_BIN IT_PG_SOCK IT_PG_PORT IT_PG_USER

index="$IC_PY -I $IC/index_local.py --no-instrument --stable-ids --workers $WORKERS"
priced="--to USD --rates $RATES"
# Solr adds amounts in binary floating point, so its sums carry noise that grows with
# their size. Every corpus amount has two decimal places. A real difference is therefore
# at least 0.01, and noise must stay under a tenth of that.
float="--tolerance 0.001"

[ "$STAGE" = validate ] || "$IATI" export "$CORPUS" --out "$W/base" --quiet
[ "$STAGE" = validate ] || "$PY" -B "$HERE/measure.py" --runs "$RUNS" --warmup 1 --out "$W/results.json" --logs "$W/logs" \
  --server "postgres=$(head -1 "$IT_PG_DATA/postmaster.pid")" \
  --server "solr=$(cat "$IC_RUN/solr-pid/solr-$IC_SOLR_PORT.pid")" \
  --server "mongo=$(cat "$IC_RUN/mongod.pid")" \
  --note "corpus=$NAME: $FILES files, $ACTIVITIES activities each, $TRANSACTIONS transactions each" \
  --note "iati=$("$IATI" --version)" --note "workers=$WORKERS" \
  "crates-totals=$IATI totals $CORPUS --format csv" \
  "crates-export.reset=rm -rf $W/crates-export" \
  "crates-export=$IATI export $CORPUS --out $W/crates-export --quiet" \
  "crates-export-priced.reset=rm -rf $W/crates-priced" \
  "crates-export-priced=$IATI export $CORPUS --out $W/crates-priced $priced --quiet" \
  "crates-export-full.reset=rm -rf $W/crates-full" \
  "crates-export-full=$IATI export $CORPUS --out $W/crates-full --full $priced --quiet" \
  "crates-postgres.reset=rm -rf $W/crates-pg; psql_crates -c 'DROP SCHEMA IF EXISTS bench CASCADE' 2>/dev/null" \
  "crates-postgres=$IATI export $CORPUS --out $W/crates-pg --full $priced --quiet && $PY -B $HERE/load_postgres.py $W/crates-pg '$DSN' bench > $W/crates-pg-totals.csv" \
  "crates-replay=$IATI export $CORPUS --out $W/base --quiet" \
  "crates-refresh.reset=rm -rf $W/crates-refresh && cp -R $W/base $W/crates-refresh" \
  "crates-refresh=$IATI export $REVISED --out $W/crates-refresh --quiet" \
  "iati-tables=bash $IT/run.sh $CORPUS bench-$NAME" \
  "cdfd-flatten=bash $CDFD/run.sh $CORPUS $W/cdfd $W/rates-cdfd.csv" \
  "iati-cloud-index=$index --clear --input $CORPUS --report $W/iati-cloud-index.json" \
  "iati-cloud-refresh=$index --update --keep-work --input $CHANGED --report $W/iati-cloud-refresh.json"

# Every answer is checked before any timing is compared. A failed check ends the run.
check() { "$PY" -B "$HERE/check_totals.py" "$@"; }
{
  echo "== IATI Crates, read from XML"
  "$IATI" totals "$CORPUS" --format csv 2>/dev/null > "$W/crates-totals.csv"
  check "$CORPUS/expected.json" "$W/crates-totals.csv"
  "$IATI" totals "$CORPUS" --by recipient --format csv 2>/dev/null > "$W/crates-recipients.csv"
  check "$CORPUS/expected.json" "$W/crates-recipients.csv" --section recipients --amounts-only
  "$IATI" totals "$CORPUS" $priced --format csv 2>/dev/null > "$W/crates-usd.csv"
  check "$CORPUS/expected.json" "$W/crates-usd.csv" --section converted --tolerance 0.000001
  "$IATI" totals "$CORPUS" --by recipient $priced --format csv 2>/dev/null > "$W/crates-usd-recipients.csv"
  check "$CORPUS/expected.json" "$W/crates-usd-recipients.csv" --section converted_recipients --amounts-only --tolerance 0.000001
  echo "== IATI Crates, Parquet read by DuckDB, Polars and PyArrow"
  for engine in duckdb polars pyarrow; do
    "$PY" -B "$REPO/analytics/dataset.py" "$W/crates-export" --expect "$W/crates-totals.csv" \
      --engines "$engine" --repeat 20 --json "$W/query-$engine.json"
  done
  echo "== IATI Crates, PostgreSQL rows"
  check "$CORPUS/expected.json" "$W/crates-pg-totals.csv"
  psql_crates -c 'DROP SCHEMA IF EXISTS bench CASCADE' 2>/dev/null
  "$PY" -B "$HERE/load_postgres.py" "$W/crates-pg" "$DSN" bench 20 2>&1 >/dev/null
  psql_crates -At -c "select 'rows=' || sum(n_live_tup) || ' bytes=' || sum(pg_total_relation_size(relid)) from pg_stat_user_tables where schemaname = 'bench'"
  echo "== IATI Crates, refresh after one publication changed"
  rm -rf "$W/crates-refresh" && cp -R "$W/base" "$W/crates-refresh"
  "$IATI" export "$REVISED" --out "$W/crates-refresh" 2>&1 | head -1 | sed "s|$W/||"
  "$IATI" totals "$REVISED" --format csv 2>/dev/null > "$W/crates-revised.csv"
  check "$REVISED/expected.json" "$W/crates-revised.csv"
  "$PY" -B "$REPO/analytics/dataset.py" "$W/crates-refresh" --expect "$W/crates-revised.csv" --engines duckdb | tail -1
  "$IATI" verify "$W/crates-refresh" | tail -1 | sed "s|$W/||"

  echo "== IATI Tables"
  bash "$IT/totals.sh" 20 > "$W/iati-tables-totals.csv" 2> "$W/iati-tables-query.txt"
  check "$CORPUS/expected.json" "$W/iati-tables-totals.csv"
  bash "$IT/pg.sh" psql -At -c "select 'rows=' || sum(n_live_tup) || ' bytes=' || sum(pg_total_relation_size(relid)) from pg_stat_user_tables where relname not like '\_%'"
  "$PY" -c "
import statistics, sys
times = [float(line.split()[1]) for line in open(sys.argv[1]) if line.startswith('Time:')]
print(f'query repeat median {statistics.median(times):.1f} ms over {len(times)} runs')" "$W/iati-tables-query.txt"

  echo "== CDFD flattener, types 1 to 4, amounts only"
  "$PY" -I "$CDFD/totals.py" "$W/cdfd/output" original > "$W/cdfd-original.csv" 2>/dev/null
  check "$CORPUS/expected.json" "$W/cdfd-original.csv" --types 1,2,3,4 --amounts-only --tolerance 0.000001
  "$PY" -I "$CDFD/totals.py" "$W/cdfd/output" usd > "$W/cdfd-usd.csv" 2>/dev/null
  check "$CORPUS/expected.json" "$W/cdfd-usd.csv" --section converted_recipients --types 1,2,3,4 --amounts-only --tolerance 0.000001

  echo "== IATI.cloud, disbursements"
  $index --clear --input "$CORPUS" --report "$W/iati-cloud-index.json"
  "$IC_PY" -I "$IC/query_local.py" --mode facet --repeat 20 > "$W/iati-cloud-query.json"
  "$PY" -I "$IC/totals.py" "$W/iati-cloud-query.json" > "$W/iati-cloud-totals.csv"
  check "$CORPUS/expected.json" "$W/iati-cloud-totals.csv" --types 3 $float
  "$PY" -c "
import json, sys
facet = json.load(open(sys.argv[1]))['facet']
print(f\"query first {facet['client_seconds_first'] * 1000:.1f} ms, repeat median {facet['client_seconds_rest_median'] * 1000:.1f} ms\")" "$W/iati-cloud-query.json"
  echo "== IATI.cloud, refresh after one publication changed"
  $index --update --keep-work --input "$CHANGED" --report "$W/iati-cloud-refresh.json"
  "$IC_PY" -I "$IC/query_local.py" --mode facet > "$W/iati-cloud-revised.json"
  "$PY" -I "$IC/totals.py" "$W/iati-cloud-revised.json" > "$W/iati-cloud-revised.csv"
  check "$REVISED/expected.json" "$W/iati-cloud-revised.csv" --types 3 $float || echo "refresh left a different index"
} 2>&1 | tee "$W/validation.txt"

{
  echo "stored bytes"
  du -sk "$CORPUS" "$W/crates-export" "$W/crates-priced" "$W/crates-full" "$W/cdfd/output/csv" "$IC_SOLR_HOME" | sed "s|$IATI_BENCH_HOME/||"
} | tee "$W/sizes.txt"
echo "Results: $W/results.json  Checks: $W/validation.txt"
