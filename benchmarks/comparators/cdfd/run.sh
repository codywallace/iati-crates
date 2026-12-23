#!/usr/bin/env bash
# Run the unmodified CDFD flatten stage on a local corpus, offline.
#
#   run.sh CORPUS_DIR RUN_DIR [RATES_CSV]
#
# RATES_CSV replaces the mirrored IMF rates, so that both tools price with the same numbers.
# Make one from a benchmark rate snapshot with rates_to_cdfd.py.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/env.sh"
CORPUS="${1:?usage: run.sh CORPUS_DIR RUN_DIR [RATES_CSV]}"
RUN="${2:?usage: run.sh CORPUS_DIR RUN_DIR [RATES_CSV]}"
RATES="${3:-}"
rm -rf "$RUN"
mkdir -p "$RUN"
"$CDFD_PY" -I -B "$HERE/make_registry.py" --xml-dir "$CORPUS" \
  --registry "$RUN/__iatikitcache__/registry" --publisher local >/dev/null
"$CDFD_PY" -I -B "$HERE/flatten_local.py" --registry "$RUN/__iatikitcache__/registry" \
  --output "$RUN/output" --refdata "$CDFD_REFDATA" --no-census --summary "$RUN/flatten-summary.json" \
  ${RATES:+--rates-file "$RATES"} > "$RUN/flatten.log" 2>&1
