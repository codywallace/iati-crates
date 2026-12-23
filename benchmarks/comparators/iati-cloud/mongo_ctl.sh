#!/usr/bin/env bash
# Control a local MongoDB used only as the scratch aggregation engine that
# direct_indexing/custom_fields/currency_aggregation.py requires
# (database "activities", one collection "activity_<pid>" per indexing process).
# Loopback only, no unix socket in /tmp, all state under $IC_RUN.
# Usage: mongo_ctl.sh start | stop | status | wipe
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
. "$HERE/env.sh"

MONGOD="$IC_MONGO_DIR/bin/mongod"
PIDFILE="$IC_RUN/mongod.pid"
LOG_DIR="$IC_RUN/mongo-logs"

# True only when the recorded pid is alive AND is this comparator's own mongod binary,
# so a recycled pid can never be mistaken for it (and never be signalled by `stop`).
running() {
  [[ -s "$PIDFILE" ]] || return 1
  local pid; pid="$(cat "$PIDFILE")"
  [[ "$(ps -o command= -p "$pid" 2>/dev/null)" == "$MONGOD "* ]]
}

cmd_start() {
  if running; then echo "mongod already running pid=$(cat "$PIDFILE")"; return; fi
  mkdir -p "$IC_MONGO_DBPATH" "$LOG_DIR"
  # mongod on macOS refuses --fork, so background it ourselves and record the pid.
  nohup "$MONGOD" --dbpath "$IC_MONGO_DBPATH" --bind_ip 127.0.0.1 --port "$IC_MONGO_PORT" \
    --nounixsocket --logpath "$LOG_DIR/mongod.log" --logappend \
    ${IC_MONGO_EXTRA_OPTS:-} >"$LOG_DIR/mongod.console.log" 2>&1 &
  echo $! > "$PIDFILE"
  for _ in $(seq 1 120); do
    running || { echo "mongod exited during startup, see $LOG_DIR" >&2; exit 1; }
    if "$IC_PY" -I -c "import pymongo,sys; pymongo.MongoClient('$IC_MONGO_URL', serverSelectionTimeoutMS=500).admin.command('ping')" 2>/dev/null; then break; fi
    sleep 0.25
  done
  cmd_status
}

cmd_stop() {
  if running; then
    local pid; pid="$(cat "$PIDFILE")"
    kill -TERM "$pid"
    for _ in $(seq 1 120); do kill -0 "$pid" 2>/dev/null || break; sleep 0.25; done
    if kill -0 "$pid" 2>/dev/null; then echo "mongod pid=$pid did not stop" >&2; exit 1; fi
    echo "mongod stopped (pid=$pid)"
  else
    echo "mongod not running"
  fi
}

cmd_status() {
  if running; then
    local pid; pid="$(cat "$PIDFILE")"
    echo "mongod running pid=$pid url=$IC_MONGO_URL"
    ps -o pid=,rss=,vsz=,etime=,%cpu= -p "$pid" | awk '{printf "  rss_kb=%s vsz_kb=%s etime=%s cpu=%s%%\n",$2,$3,$4,$5}'
  else
    echo "mongod not running"
  fi
}

cmd_wipe() { cmd_stop; rm -rf "$IC_MONGO_DBPATH" "$LOG_DIR" "$PIDFILE"; }

case "${1:-}" in
  start) cmd_start ;;
  stop) cmd_stop ;;
  status) cmd_status ;;
  wipe) cmd_wipe ;;
  *) echo "usage: $0 start|stop|status|wipe" >&2; exit 2 ;;
esac
