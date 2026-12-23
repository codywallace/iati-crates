#!/usr/bin/env bash
# Build the CDFD comparator environment: pinned clones, a CPython 3.9 environment with the
# backend's own locked requirements, and a mirror of the reference data the tools fetch.
#
#   IATI_BENCH_HOME=~/iati-bench bash benchmarks/comparators/cdfd/setup.sh
#
# Two departures from the backend's lock, neither of which changes the code that is timed:
#   psycopg2 is installed as psycopg2-binary of the same version, so no libpq headers are needed;
#   setuptools 68.0.0 is added because exchangerates 0.3.4 imports pkg_resources and uv seeds none.
# Requirements: git, curl, uv. Anonymous downloads only. Nothing is installed system-wide.
#
# This script was assembled from the commands that built the measured environment. The run
# scripts beside it were exercised as they are. Report a step that fails on a fresh machine.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/env.sh"
mkdir -p "$CDFD_SRC"

clone() { # url, directory, commit
  [ -d "$2/.git" ] || git clone --quiet "$1" "$2"
  git -C "$2" -c advice.detachedHead=false checkout --quiet --detach "$3"
}
clone "$CDFD_BACKEND_URL" "$CDFD_SRC/data-backend" "$CDFD_BACKEND_SHA"
clone "$CDFD_FLATTENER_URL" "$CDFD_SRC/iati-flattener" "$CDFD_FLATTENER_SHA"

[ -x "$CDFD_PY" ] || uv venv --quiet --python 3.9 "$CDFD_ROOT/venv"
sed 's/^psycopg2==/psycopg2-binary==/' "$CDFD_SRC/data-backend/requirements.txt" > "$CDFD_ROOT/requirements.txt"
uv pip install --quiet --python "$CDFD_PY" -r "$CDFD_ROOT/requirements.txt" setuptools==68.0.0

[ -s "$CDFD_REFDATA/MANIFEST.tsv" ] || bash "$HERE/fetch_refdata.sh" "$CDFD_REFDATA"

git -C "$CDFD_SRC/data-backend" log -1 --format='data-backend %H %cI'
"$CDFD_PY" -I -c 'import sys, iatiflattener, lxml.etree as e; print("python", sys.version.split()[0], "lxml", ".".join(map(str, e.LXML_VERSION)))'
