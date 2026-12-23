# Source this file from bash: `. benchmarks/comparators/iati-tables/env.sh`
# Common locations for the IATI Tables comparator. Everything lives under $IT_ROOT.
# No secrets here: the database uses trust auth on a private unix socket / loopback port.

# Set IATI_BENCH_HOME to a short path outside the repository. PostgreSQL on macOS
# refuses unix socket paths longer than 103 bytes.
# Override IT_ROOT (and IT_PG_PORT) in the environment to build a second, independent copy.
IT_ROOT="${IT_ROOT:-${IATI_BENCH_HOME:?Set IATI_BENCH_HOME to a short directory outside the repository}/comparators/iati-tables}"
export IT_ROOT
export IT_SRC="$IT_ROOT/src"                 # pristine clone of IATI/iati-tables
# Scripts written for the benchmark (never inside the clone): the directory holding this file.
export IT_HARNESS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export IT_VENV="$IT_ROOT/venv"               # Python 3.10 virtualenv with the project's pinned requirements
export IT_PY="$IT_VENV/bin/python"
export IT_CACHE="$IT_ROOT/cache"             # one-off downloads: IATI standard (schemas/codelists), exchange rates
export IT_RUNS="$IT_ROOT/runs"               # one working directory per run

# Keep uv's downloads inside the comparator folder.
export UV_CACHE_DIR="$IT_ROOT/.uv-cache"
export UV_PYTHON_INSTALL_DIR="$IT_ROOT/.uv-python"
export UV_PYTHON_BIN_DIR="$IT_ROOT/.uv-bin"

# PostgreSQL 16 server binaries and our own private cluster. Set IT_PG_BIN to use an
# existing installation. setup.sh otherwise installs the pip-packaged pgserver 0.1.4
# (PostgreSQL 16.2) under $IT_ROOT/pgenv and records its bin directory in $IT_ROOT/pg-bin.
if [ -z "${IT_PG_BIN:-}" ] && [ -s "$IT_ROOT/pg-bin" ]; then
  IT_PG_BIN="$(cat "$IT_ROOT/pg-bin")"
fi
export IT_PG_BIN="${IT_PG_BIN:-}"
export IT_PG_DATA="$IT_ROOT/pg/data"
export IT_PG_SOCK="$IT_ROOT/pg/sock"
export IT_PG_LOG="$IT_ROOT/pg/log"
export IT_PG_PORT="${IT_PG_PORT:-54391}"
export IT_PG_USER="iatitables"
export IT_PG_DB="${IT_PG_DB:-iatitables}"

# libpq-style URI: understood by SQLAlchemy/psycopg2 and by pg_dump (export_pgdump passes it verbatim).
export IT_DATABASE_URL="postgresql://${IT_PG_USER}@127.0.0.1:${IT_PG_PORT}/${IT_PG_DB}"

# Upstream pin used for every measurement in this folder.
export IT_UPSTREAM_URL="https://github.com/IATI/iati-tables.git"
export IT_UPSTREAM_SHA="c5dfa560e4918428c64c332aa2335bed19699e91"
export IT_RATES_URL="https://raw.githubusercontent.com/codeforIATI/imf-exchangerates/gh-pages/imf_exchangerates.csv"
