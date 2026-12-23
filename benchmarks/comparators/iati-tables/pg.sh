#!/usr/bin/env bash
# Manage the private PostgreSQL cluster used by the IATI Tables comparator.
#
#   pg.sh init                 initdb a new cluster (trust auth, loopback + private unix socket only)
#   pg.sh start [--timed]      start the server; --timed runs the postmaster under `/usr/bin/time -l`
#                              so that total server CPU / peak RSS are written to pg/log/server-time.txt on stop
#   pg.sh stop                 fast shutdown (only the cluster in $IT_PG_DATA)
#   pg.sh status
#   pg.sh createdb [name]      create database (default $IT_PG_DB)
#   pg.sh dropdb [name]
#   pg.sh resetdb [name]       dropdb + createdb
#   pg.sh psql [args...]       psql against $IT_PG_DB over the unix socket
#   pg.sh conf KEY=VALUE ...   append settings to postgresql.auto.conf-style include (pg/data/conf.d/bench.conf)
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=env.sh
. "$HERE/env.sh"
: "${IT_PG_BIN:?Run setup.sh first, or set IT_PG_BIN to a directory with PostgreSQL 16 server binaries}"

PG_CTL="$IT_PG_BIN/pg_ctl"

cmd="${1:-status}"
shift || true

case "$cmd" in
  init)
    if [ -e "$IT_PG_DATA/PG_VERSION" ]; then
      echo "cluster already exists at $IT_PG_DATA" >&2
      exit 1
    fi
    mkdir -p "$IT_PG_DATA" "$IT_PG_SOCK" "$IT_PG_LOG"
    chmod 700 "$IT_PG_SOCK"
    "$IT_PG_BIN/initdb" -D "$IT_PG_DATA" -U "$IT_PG_USER" --auth=trust --encoding=UTF8 --locale=C >/dev/null
    mkdir -p "$IT_PG_DATA/conf.d"
    cat >> "$IT_PG_DATA/postgresql.conf" <<EOF

# --- IATI Tables comparator (appended by pg.sh) ---
listen_addresses = '127.0.0.1'
port = $IT_PG_PORT
unix_socket_directories = '$IT_PG_SOCK'
unix_socket_permissions = 0700
include_dir = 'conf.d'
EOF
    # trust auth for local connections only (unix socket + loopback); nothing else is listed.
    cat > "$IT_PG_DATA/pg_hba.conf" <<EOF
local   all   all                 trust
host    all   all   127.0.0.1/32  trust
EOF
    echo "initialised $IT_PG_DATA ($("$IT_PG_BIN/postgres" --version))"
    ;;
  start)
    mkdir -p "$IT_PG_LOG"
    if [ "${1:-}" = "--timed" ]; then
      # Foreground postmaster wrapped in time(1): rusage (incl. all reaped backends) is reported at shutdown.
      nohup /usr/bin/time -l -o "$IT_PG_LOG/server-time.txt" \
        "$IT_PG_BIN/postgres" -D "$IT_PG_DATA" >> "$IT_PG_LOG/server.log" 2>&1 &
      for _ in $(seq 1 100); do
        "$IT_PG_BIN/pg_isready" -q -h "$IT_PG_SOCK" -p "$IT_PG_PORT" && break
        sleep 0.1
      done
      "$IT_PG_BIN/pg_isready" -h "$IT_PG_SOCK" -p "$IT_PG_PORT"
    else
      "$PG_CTL" -D "$IT_PG_DATA" -l "$IT_PG_LOG/server.log" -w start
    fi
    ;;
  stop)
    "$PG_CTL" -D "$IT_PG_DATA" -m fast -w stop
    ;;
  status)
    "$PG_CTL" -D "$IT_PG_DATA" status || true
    ;;
  createdb)
    "$IT_PG_BIN/createdb" -h "$IT_PG_SOCK" -p "$IT_PG_PORT" -U "$IT_PG_USER" "${1:-$IT_PG_DB}"
    ;;
  dropdb)
    "$IT_PG_BIN/dropdb" --if-exists -h "$IT_PG_SOCK" -p "$IT_PG_PORT" -U "$IT_PG_USER" "${1:-$IT_PG_DB}"
    ;;
  resetdb)
    "$IT_PG_BIN/dropdb" --if-exists -h "$IT_PG_SOCK" -p "$IT_PG_PORT" -U "$IT_PG_USER" "${1:-$IT_PG_DB}"
    "$IT_PG_BIN/createdb" -h "$IT_PG_SOCK" -p "$IT_PG_PORT" -U "$IT_PG_USER" "${1:-$IT_PG_DB}"
    ;;
  psql)
    exec "$IT_PG_BIN/psql" -X -h "$IT_PG_SOCK" -p "$IT_PG_PORT" -U "$IT_PG_USER" -d "$IT_PG_DB" "$@"
    ;;
  conf)
    mkdir -p "$IT_PG_DATA/conf.d"
    : > "$IT_PG_DATA/conf.d/bench.conf"
    for kv in "$@"; do
      echo "${kv%%=*} = ${kv#*=}" >> "$IT_PG_DATA/conf.d/bench.conf"
    done
    cat "$IT_PG_DATA/conf.d/bench.conf"
    ;;
  *)
    echo "usage: pg.sh init|start [--timed]|stop|status|createdb|dropdb|resetdb|psql|conf" >&2
    exit 2
    ;;
esac
