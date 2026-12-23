#!/usr/bin/env bash
# Build the IATI.cloud comparator environment: the pinned clone, a CPython 3.11 environment
# with the project's own locked requirements, and the runtimes fetch_deps.sh downloads
# (Temurin JRE 17 and 11, Solr 9.8.1 and MongoDB Community for macOS arm64).
#
#   IATI_BENCH_HOME=~/iati-bench bash benchmarks/comparators/iati-cloud/setup.sh
#
# MongoDB Community is distributed under the Server Side Public License. Read its terms
# before you run this script. Nothing here redistributes it.
# Requirements: git, curl, uv. Anonymous downloads only. Nothing is installed system-wide.
#
# This script was assembled from the commands that built the measured environment. The run
# scripts beside it were exercised as they are. Report a step that fails on a fresh machine.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/env.sh"
mkdir -p "$IC_ROOT"

[ -d "$IC_SRC/.git" ] || git clone --quiet "$IC_UPSTREAM_URL" "$IC_SRC"
git -C "$IC_SRC" -c advice.detachedHead=false checkout --quiet --detach "$IC_UPSTREAM_SHA"

[ -x "$IC_PY" ] || uv venv --quiet --python 3.11 "$IC_ROOT/envs/venv"
uv pip install --quiet --python "$IC_PY" -r "$IC_SRC/requirements.txt"

bash "$HERE/fetch_deps.sh"
bash "$HERE/solr_ctl.sh" init

git -C "$IC_SRC" log -1 --format='IATI.cloud %H %cI'
"$IC_PY" -I -c 'import sys; print("python", sys.version.split()[0])'
