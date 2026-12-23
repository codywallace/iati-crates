#!/usr/bin/env bash
# Does this checkout give the answers a published version gave?
#
#   IATI_BENCH_HOME=DIR bash benchmarks/versions.sh VERSION XML_DIR [legacy]
#
# One small program is compiled twice: against iati-crates VERSION from crates.io and
# against this checkout. Each build reads every DIR/PUBLISHER/FILE.xml and lists what it
# read and a digest of its totals by type, year and currency. The run fails when a
# publication both versions read has different counts or totals, or when this checkout
# refuses one the published version read. `legacy` also admits IATI 2.01 and 2.02.
# The program reads activities, so an organisation file counts as refused in both.
# The published crates are fetched from crates.io on the first run.
set -euo pipefail

version=${1:?a published version, for example 0.2.0}
data=${2:?a directory of publisher directories}
mode=${3:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Give an exact version" >&2; exit 2; }
[[ -z $mode || $mode == legacy ]] || { echo "The only mode is legacy" >&2; exit 2; }
[[ -d $data ]] || { echo "$data is not a directory" >&2; exit 2; }
home=${IATI_BENCH_HOME:?set IATI_BENCH_HOME to a scratch directory outside the repository}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(dirname "$here")
python=${IATI_BENCH_PYTHON:-python3}
work=$home/versions
mkdir -p "$work/old/src" "$work/new/src"

manifest() {
    printf '[workspace]\n[package]\nname = "versions"\nversion = "0.0.0"\nedition = "2024"\n'
    printf 'publish = false\n[dependencies]\niati = { package = "iati-crates", %s }\n' "$1"
}
manifest "version = \"=$version\"" > "$work/old/Cargo.toml"
manifest "path = \"$root/crates/iati-crates\"" > "$work/new/Cargo.toml"
cp "$here/versions/src/main.rs" "$work/old/src/main.rs"
cp "$here/versions/src/main.rs" "$work/new/src/main.rs"
# Start from the checkout's lockfile, so this build uses the dependency versions it pins.
# Cargo adds the small program to the copy.
cp "$root/Cargo.lock" "$work/new/Cargo.lock"

(cd "$work/old" && CARGO_TARGET_DIR=$work/target-old cargo build --release --quiet)
(cd "$work/new" && CARGO_TARGET_DIR=$work/target-new cargo build --release --quiet)

# shellcheck disable=SC2086
"$work/target-old/release/versions" "$data" $mode > "$work/old.tsv" &
old=$!
# shellcheck disable=SC2086
"$work/target-new/release/versions" "$data" $mode > "$work/new.tsv"
wait "$old"
"$python" -B "$here/versions/compare.py" "$work/old.tsv" "$work/new.tsv"
