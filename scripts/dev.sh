#!/usr/bin/env bash
# From any directory. Never source a project environment file here.
set -euo pipefail
cd "$(dirname "$0")/.."
unset CARGO_REGISTRY_TOKEN CARGO_REGISTRIES_CRATES_IO_TOKEN IATI_DATASTORE_API_KEY IATI_VALIDATOR_API_KEY
unset PYTHONOPTIMIZE GH_TOKEN GITHUB_TOKEN CRATES_IO_TOKEN CRATES_IO_API_TOKEN
if (( $# > 1 )); then
    echo "Expected a single dev command" >&2
    exit 2
fi
case "${1:-quick}" in
    fmt) exec cargo fmt --all ;;
    quick|full|nextest|repo) ;;
    *) echo "Usage: bash scripts/dev.sh [quick|fmt|full|nextest|repo]" >&2; exit 2 ;;
esac
# The repository scripts need tomllib and current syntax. Say so before the first traceback.
if ! python3 -c 'import sys; sys.exit(sys.version_info < (3, 12))' 2>/dev/null; then
    echo "These checks need Python 3.12 or newer as python3. Found $(python3 -V 2>&1 || echo none)." >&2
    exit 1
fi

# Query names only. Keep example credentials in documentation, outside dotenv files.
git rev-parse --show-toplevel >/dev/null
paths=$(git ls-files -- '.env' '.env.*' 'local-docs/' ':(glob)**/.env' ':(glob)**/.env.*')
if [[ -n "$paths" ]]; then
    echo "Tracked private file detected. Remove it from the change and review any exposed credentials." >&2
    exit 1
fi
for path in .env .env.local crates/iati-crates/.env local-docs/private.md; do
    git check-ignore --no-index -q -- "$path" || { echo "Check dotenv ignore rules" >&2; exit 1; }
done
git diff --check --no-ext-diff
git diff --cached --check --no-ext-diff
python3 -B scripts/workspace.py check
python3 -B scripts/links.py
python3 -B scripts/money.py
python3 -B scripts/financial_fixtures.py
python3 -B scripts/test_workspace.py
python3 -B scripts/test_assurance.py
python3 -B scripts/test_release_check.py
python3 -B scripts/test_dist.py
python3 -B scripts/test_compare_tracker.py
python3 -B scripts/test_iati_upstream.py
case "${1:-quick}" in
    repo) exit 0 ;;
    quick)
        cargo fmt --all -- --check
        cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
        cargo test --locked --workspace
        ;;
    full)
        bash scripts/check.sh
        bash scripts/examples.sh
        ;;
    nextest)
        cargo nextest run --locked --workspace --all-features
        cargo test --locked --workspace --all-features --doc
        ;;
esac
