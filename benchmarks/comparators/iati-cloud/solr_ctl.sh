#!/usr/bin/env bash
# Control a local standalone Solr 9.8.1 that mirrors the IATI.cloud docker setup:
#   cores are created from Solr's stock `_default` configset (what the Bitnami image
#   and docs/LOCAL.md use) and the repository's managed-schema is dropped in as
#   conf/managed-schema.xml (what scripts/update_solr_cores.sh does), including the
#   maxFields 1000 -> 2000 bump for the activity/budget/result/transaction cores and
#   the xslt folder for the activity core.
# Usage: solr_ctl.sh init | start | stop | status | counts | wipe
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
. "$HERE/env.sh"

SOLR_BIN="$IC_SOLR_DIR/bin/solr"
PID_DIR="$IC_RUN/solr-pid"
LOG_DIR="$IC_RUN/solr-logs"
TMP_DIR="$IC_RUN/solr-tmp"

solr_env() {
  # Deterministic environment for bin/solr: no user-level include file, loopback only.
  export SOLR_INCLUDE="$IC_SOLR_DIR/bin/solr.in.sh"   # stock file, everything commented out
  export SOLR_JAVA_HOME="$IC_JRE17_HOME"
  export JAVA_HOME="$IC_JRE17_HOME"
  export SOLR_PID_DIR="$PID_DIR"
  export SOLR_LOGS_DIR="$LOG_DIR"
  export SOLR_JETTY_HOST="$IC_SOLR_HOST"
  export SOLR_ULIMIT_CHECKS=false
  export SOLR_SECURITY_MANAGER_ENABLED=false           # same as the Bitnami image default
  export SOLR_HEAP="$IC_SOLR_HEAP"
  # requestHeaderSize 65535 is what docs/LOCAL.md asks for; tmpdir keeps Jetty scratch files in-tree.
  export SOLR_OPTS="-Djava.io.tmpdir=$TMP_DIR -Dsolr.jetty.request.header.size=65535 ${IC_SOLR_EXTRA_OPTS:-}"
}

cmd_init() {
  mkdir -p "$IC_SOLR_HOME" "$PID_DIR" "$LOG_DIR" "$TMP_DIR"
  cp "$IC_SOLR_DIR/server/solr/solr.xml" "$IC_SOLR_HOME/solr.xml"
  local default_conf="$IC_SOLR_DIR/server/solr/configsets/_default/conf"
  for core in $IC_CORES; do
    local schema_core="${core#draft_}"                 # draft_* cores reuse the base schema
    local schema="$IC_SRC/direct_indexing/solr/cores/$schema_core/managed-schema"
    [[ -f "$schema" ]] || { echo "no managed-schema for core $core" >&2; exit 1; }
    local dir="$IC_SOLR_HOME/$core"
    if [[ -e "$dir" ]]; then echo "core dir exists, leaving as is: $dir"; continue; fi
    mkdir -p "$dir/conf" "$dir/data"
    cp -R "$default_conf"/. "$dir/conf/"
    cp "$schema" "$dir/conf/managed-schema.xml"
    case "$schema_core" in
      activity|budget|result|transaction)
        sed -i '' 's/<int name="maxFields">1000<\/int>/<int name="maxFields">2000<\/int>/' "$dir/conf/solrconfig.xml" ;;
    esac
    if [[ "$schema_core" == "activity" ]]; then
      cp -R "$IC_SRC/direct_indexing/solr/cores/activity/xslt" "$dir/conf/"
    fi
    # Same properties the CoreAdmin CREATE call in the Bitnami entrypoint produces
    # (action=CREATE&name=<core>&instanceDir=<core>&dataDir=data).
    printf 'name=%s\ndataDir=data\n' "$core" > "$dir/core.properties"
    echo "prepared core $core"
  done
}

cmd_start() {
  solr_env
  mkdir -p "$PID_DIR" "$LOG_DIR" "$TMP_DIR"
  "$SOLR_BIN" start -p "$IC_SOLR_PORT" --host "$IC_SOLR_HOST" --solr-home "$IC_SOLR_HOME"
  # Wait until every core answers a ping-style query.
  for core in $IC_CORES; do
    for _ in $(seq 1 60); do
      if curl -fsS --max-time 5 "$IC_SOLR_URL/$core/select?q=*:*&rows=0" >/dev/null 2>&1; then break; fi
      sleep 0.5
    done
  done
  cmd_status
}

cmd_stop() {
  solr_env
  "$SOLR_BIN" stop -p "$IC_SOLR_PORT" || true
}

cmd_status() {
  local pidfile="$PID_DIR/solr-$IC_SOLR_PORT.pid"
  if [[ -s "$pidfile" ]] && kill -0 "$(cat "$pidfile")" 2>/dev/null; then
    local pid; pid="$(cat "$pidfile")"
    echo "solr running pid=$pid url=$IC_SOLR_URL"
    ps -o pid=,rss=,vsz=,etime=,%cpu= -p "$pid" | awk '{printf "  rss_kb=%s vsz_kb=%s etime=%s cpu=%s%%\n",$2,$3,$4,$5}'
  else
    echo "solr not running"
  fi
}

cmd_counts() {
  for core in $IC_CORES; do
    n=$(curl -fsS --max-time 30 "$IC_SOLR_URL/$core/select?q=*:*&rows=0&wt=json" | "$IC_PY" -I -c 'import json,sys; print(json.load(sys.stdin)["response"]["numFound"])')
    printf '%-24s %s\n' "$core" "$n"
  done
}

cmd_wipe() {
  # Remove all Solr state created by this script (stop first).
  cmd_stop
  rm -rf "$IC_SOLR_HOME" "$PID_DIR" "$LOG_DIR" "$TMP_DIR"
}

case "${1:-}" in
  init) cmd_init ;;
  start) cmd_start ;;
  stop) cmd_stop ;;
  status) cmd_status ;;
  counts) cmd_counts ;;
  wipe) cmd_wipe ;;
  *) echo "usage: $0 init|start|stop|status|counts|wipe" >&2; exit 2 ;;
esac
