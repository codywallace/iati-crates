# Shared environment for the IATI.cloud comparator harness.
# Source this file from bash:  . benchmarks/comparators/iati-cloud/env.sh
# Everything lives under IC_ROOT; nothing here writes outside it.

IC_ROOT="${IC_ROOT:-${IATI_BENCH_HOME:?Set IATI_BENCH_HOME to a directory outside the repository}/comparators/iati-cloud}"
export IC_ROOT

export IC_SRC="$IC_ROOT/src"            # pinned clone of zimmerman-team/IATI.cloud (read-only for the harness)
export IC_UPSTREAM_URL="https://github.com/zimmerman-team/IATI.cloud.git"
export IC_UPSTREAM_SHA="f51e41d22619083502f51066ac7dde8c8c9d22f3"   # v6.6.1
export IC_HARNESS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"    # scripts written for the benchmark
export IC_DIST="$IC_ROOT/dist"          # downloaded tarballs
export IC_OPT="$IC_ROOT/opt"            # extracted JRE / Solr / MongoDB
export IC_RUN="$IC_ROOT/run"            # service state: Solr home, Mongo dbpath, logs, pid files
export IC_DATA="$IC_ROOT/data"          # fixtures and the DATASET_PARENT_PATH work area
export IC_PY="$IC_ROOT/envs/venv/bin/python"

# uv keeps its cache and managed interpreters inside the comparator folder.
export UV_CACHE_DIR="$IC_ROOT/envs/uv-cache"
export UV_PYTHON_INSTALL_DIR="$IC_ROOT/envs/uv-python"

# Pinned component versions (see fetch_deps.sh for URLs and checksums).
export IC_SOLR_VERSION="9.8.1"
export IC_SOLR_DIR="$IC_OPT/solr-$IC_SOLR_VERSION-slim"
export IC_JRE17_HOME="$IC_OPT/jre17/Contents/Home"   # Solr server JVM (the Bitnami 9.8.1-debian-12-r9 image ships JRE 17.0.15)
export IC_JRE11_HOME="$IC_OPT/jre11/Contents/Home"   # post tool JVM (the project's Dockerfile installs openjdk-11)
export IC_MONGO_DIR="$IC_OPT/mongodb"

# Loopback-only endpoints on unusual ports.
export IC_SOLR_HOST="127.0.0.1"
export IC_SOLR_PORT="${IC_SOLR_PORT:-18983}"
export IC_SOLR_URL="http://$IC_SOLR_HOST:$IC_SOLR_PORT/solr"
export IC_SOLR_HOME="$IC_RUN/solr-home"
export IC_SOLR_HEAP="${IC_SOLR_HEAP:-2g}"            # compose default is -Xms20g -Xmx40g; docs say 1-2 GB is fine locally
export IC_MONGO_PORT="${IC_MONGO_PORT:-27717}"
export IC_MONGO_URL="mongodb://127.0.0.1:$IC_MONGO_PORT"
export IC_MONGO_DBPATH="$IC_RUN/mongo-data"

# The 11 non-draft cores the pipeline writes to or clears (docker-compose also creates 9 draft_* cores).
export IC_CORES="${IC_CORES:-activity budget budget_split_by_sector dataset fcdo_budget organisation publisher result transaction transaction_sdgs transaction_trimmed}"
