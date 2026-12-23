#!/usr/bin/env bash
# Run the unmodified IATI Tables pipeline on a local corpus, into a freshly reset database.
#
#   run.sh CORPUS_DIR RUN_NAME [STAGES]
#
# STAGES defaults to every stage that builds the PostgreSQL tables:
# standard,load,flatten,schema,tables,augment,breakdown. The private server must be running
# (pg.sh start). The seed input is upstream's own one-activity fixture. Without it the tool
# creates no transaction_sector table and its later stages fail. Exclude it with prefix <> 'seed'.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/env.sh"
CORPUS="${1:?usage: run.sh CORPUS_DIR RUN_NAME [STAGES]}"
RUN="$IT_RUNS/${2:?usage: run.sh CORPUS_DIR RUN_NAME [STAGES]}"
STAGES="${3:-standard,load,flatten,schema,tables,augment,breakdown}"
bash "$HERE/pg.sh" resetdb >/dev/null 2>&1
rm -rf "$RUN"
"$IT_PY" -I -B "$HERE/prepare_registry.py" --workdir "$RUN" \
  --standard-cache "$IT_CACHE/__iatikitcache__/standard" \
  --input "local=$CORPUS" --input "seed=$IT_SRC/tests/fixtures/test_prefix" --link symlink >/dev/null
"$IT_PY" -I -B "$HERE/run_local.py" --src "$IT_SRC" --workdir "$RUN" \
  --database-url "$IT_DATABASE_URL" --pg-bin "$IT_PG_BIN" \
  --rates-csv "$IT_CACHE/imf_exchangerates.csv" --processes "${IT_PROCESSES:-5}" --stages "$STAGES" \
  > "$RUN/report.json" 2> "$RUN/stderr.log" || { tail -20 "$RUN/stderr.log" >&2; exit 1; }
