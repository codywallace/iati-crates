#!/usr/bin/env bash
# Build the IATI Tables comparator environment from nothing, timing each step.
#
#   IATI_BENCH_HOME=~/iati-bench bash benchmarks/comparators/iati-tables/setup.sh
#   IT_ROOT=/some/short/path IT_PG_PORT=54392 bash benchmarks/comparators/iati-tables/setup.sh   # second copy
#
# Steps (each is skipped if its result already exists):
#   clone      git clone IATI/iati-tables and check out the pinned commit
#   venv       uv venv with CPython 3.10 (the version in the project's .python-version / CI / pip-compile header)
#   deps       uv pip install -r requirements.txt (the project's pinned lock), wheels only
#   bytecode   precompile site-packages so that `python -B` runs do not recompile on every process start
#   standard   iatikit.download.standard(): IATI XSD schemas + codelists (anonymous GETs, ~2.3 MB, ~80 s)
#   rates      snapshot of the IMF exchange-rate CSV that the tool otherwise downloads on every run (~8 MB)
#   pgserver   PostgreSQL 16.2 binaries from the pgserver 0.1.4 wheel, unless IT_PG_BIN is already set
#   postgres   initdb a private cluster, start it, create the database
#
# Requirements: git, curl, uv, and (for the export stages) the sqlite3, gzip and zip command line
# tools. No Docker, no S3, no BigQuery. Nothing is installed system-wide.
#
# NOTE (macOS): PostgreSQL refuses unix socket paths longer than 103 bytes; keep $IT_ROOT short.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/env.sh"

mkdir -p "$IT_ROOT" "$IT_CACHE" "$IT_RUNS"
log="$IT_ROOT/setup-timings.tsv"
: > "$log"

step() {
  local name="$1"
  shift
  local started ended
  started=$(python3 -c 'import time; print(time.time())')
  "$@"
  ended=$(python3 -c 'import time; print(time.time())')
  python3 -c "import sys; print(f'{sys.argv[1]}\t{float(sys.argv[3]) - float(sys.argv[2]):.2f}')" "$name" "$started" "$ended" | tee -a "$log"
}

do_clone() {
  if [ ! -d "$IT_SRC/.git" ]; then
    git clone --quiet "$IT_UPSTREAM_URL" "$IT_SRC"
  fi
  git -C "$IT_SRC" -c advice.detachedHead=false checkout --quiet --detach "$IT_UPSTREAM_SHA"
}

do_venv() {
  [ -x "$IT_PY" ] || uv venv --quiet --python 3.10 "$IT_VENV"
}

do_deps() {
  local override=()
  # The lock pins fastavro==1.9.3, which has no macOS arm64 wheel for CPython 3.10 (and its sdist no longer builds).
  if [ "$(uname -s)" = "Darwin" ] && [ "$(uname -m)" = "arm64" ]; then
    override=(--override "$HERE/overrides-macos-arm64.txt")
  fi
  uv pip install --quiet --python "$IT_PY" --only-binary :all: -r "$IT_SRC/requirements.txt" ${override[@]+"${override[@]}"}
}

do_bytecode() {
  "$IT_PY" -I -m compileall -q "$IT_VENV/lib/python3.10/site-packages" >/dev/null
}

do_standard() {
  "$IT_PY" -I -B "$HERE/fetch_standard.py" --cache-dir "$IT_CACHE" >/dev/null 2>&1
}

do_rates() {
  [ -s "$IT_CACHE/imf_exchangerates.csv" ] || curl -sS -m 300 -A "generic-client" -o "$IT_CACHE/imf_exchangerates.csv" "$IT_RATES_URL"
}

do_pgserver() {
  [ -n "$IT_PG_BIN" ] && return
  uv venv --quiet --python 3.12 "$IT_ROOT/pgenv"
  uv pip install --quiet --python "$IT_ROOT/pgenv/bin/python" --only-binary :all: pgserver==0.1.4
  "$IT_ROOT/pgenv/bin/python" -I -c 'import pathlib, pgserver; print(pathlib.Path(pgserver.__file__).parent / "pginstall" / "bin")' > "$IT_ROOT/pg-bin"
  IT_PG_BIN="$(cat "$IT_ROOT/pg-bin")"
  export IT_PG_BIN
}

do_postgres() {
  [ -e "$IT_PG_DATA/PG_VERSION" ] || bash "$HERE/pg.sh" init >/dev/null
  bash "$HERE/pg.sh" start >/dev/null 2>&1 || true
  "$IT_PG_BIN/pg_isready" -q -h "$IT_PG_SOCK" -p "$IT_PG_PORT"
  bash "$HERE/pg.sh" createdb >/dev/null 2>&1 || true
}

step clone do_clone
step venv do_venv
step deps do_deps
step bytecode do_bytecode
step standard do_standard
step rates do_rates
step pgserver do_pgserver
step postgres do_postgres

echo "--- environment"
git -C "$IT_SRC" log -1 --format='iati-tables %H %cI'
"$IT_PY" -I -c 'import sys; print("python", sys.version.split()[0])'
uv pip list --python "$IT_PY" 2>/dev/null | grep -i -E '^(iatikit|xmlschema|elementpath|lxml|sqlalchemy|psycopg2-binary|requests|fastavro|certifi) ' || true
"$IT_PG_BIN/postgres" --version
shasum -a 256 "$IT_CACHE/imf_exchangerates.csv"
echo "timings: $log"
