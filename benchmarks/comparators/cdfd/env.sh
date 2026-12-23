# Source this file from bash: `. benchmarks/comparators/cdfd/env.sh`
# Locations and pins for the Country Development Finance Data comparator.

CDFD_ROOT="${CDFD_ROOT:-${IATI_BENCH_HOME:?Set IATI_BENCH_HOME to a directory outside the repository}/comparators/cdfd}"
export CDFD_ROOT
export CDFD_HARNESS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export CDFD_SRC="$CDFD_ROOT/src"            # pinned clones, read-only for the harness
export CDFD_PY="$CDFD_ROOT/venv/bin/python" # CPython 3.9, the version in the backend's pip-compile header
export CDFD_REFDATA="$CDFD_ROOT/refdata"    # codelists and exchange rates mirrored by fetch_refdata.sh
export UV_CACHE_DIR="$CDFD_ROOT/uv-cache"
export UV_PYTHON_INSTALL_DIR="$CDFD_ROOT/uv-python"

# Upstream pins used for every measurement in this folder.
export CDFD_BACKEND_URL="https://github.com/iati-data-access/data-backend.git"
export CDFD_BACKEND_SHA="05a90f957e8bf25d4c1e806752a8ec80d54d151a"
# The backend's lock installs iatiflattener 0.10.12 from PyPI. This clone of the same
# release is for reading the code that runs.
export CDFD_FLATTENER_URL="https://github.com/iati-data-access/iati-flattener.git"
export CDFD_FLATTENER_SHA="7843b43375217360c0cf0159bb48addb6653a66d"
