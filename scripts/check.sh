#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# The independent Python oracles and consumer assertions must always run.
unset PYTHONOPTIMIZE
cmp crates/iati-schema/src/syntax.rs crates/iati-xml/src/syntax.rs
cmp crates/iati-schema/src/utf16.rs crates/iati-xml/src/utf16.rs
cargo metadata --locked --all-features --format-version 1 > /dev/null
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo check --locked --workspace --all-targets --no-default-features
cargo build --locked --workspace --all-features
cargo test --locked --workspace
cargo test --locked --workspace --no-default-features
cargo test --locked --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps
for manifest in crates/*/Cargo.toml; do
  for features in "" "--no-default-features" "--all-features"; do
    cargo check --locked --manifest-path "$manifest" --lib $features
  done
done
duplicates=$(cargo tree --locked --workspace --all-features --duplicates)
if grep '^iati-types ' <<< "$duplicates"; then
  echo 'Duplicate model identities' >&2
  exit 1
fi
for options in "-p iati-types --no-default-features" "-p iati-crates --no-default-features" "-p iati-crates"; do
  read -r -a flags <<< "$options"
  tree=$(cargo tree --locked -e normal "${flags[@]}")
  if grep -E 'serde_json|reqwest|tokio|arrow-|parquet|polars|sqlx|postgres' <<< "$tree"; then
    echo "Unexpected dependencies for $options" >&2
    exit 1
  fi
done
offline=$(cargo tree --locked -p iati-fx -e normal)
if grep -E 'reqwest|tokio|pyo3' <<< "$offline"; then
  echo 'Unexpected dependency in offline valuation' >&2
  exit 1
fi
# The command reads local files only. An embedded query engine stays out of it.
command=$(cargo tree --locked -p iati-cli -e normal)
if grep -E 'reqwest|tokio|hyper|rustls|openssl|datafusion|sqlx|postgres' <<< "$command"; then
  echo 'Unexpected network or engine dependency in the command' >&2
  exit 1
fi
for args in "-p iati-validator" "-p iati-crates --no-default-features --features validator" "-p iati-schema" "-p iati-json" "-p iati-codelists" "-p iati-crates --no-default-features --features full-json,validation"; do
  read -r -a flags <<< "$args"
  tree=$(cargo tree --locked -e normal "${flags[@]}")
  if grep -E 'reqwest|tokio|arrow-|parquet' <<< "$tree"; then
    echo "Unexpected online or analytics dependency in $args" >&2
    exit 1
  fi
done
for feature in xml transform json fx imf bulk arrow parquet serde codelists schema legacy \
               full-json validation finance analytics datastore validator validator-http \
               validator-submit quality bulk,schema,validator datastore,validator datastore,validator-http; do
  cargo check --locked -p iati-crates --no-default-features --features "$feature"
done
for args in "-p iati-validator --features http" "-p iati-arrow --features quality" "-p iati-crates --no-default-features --features quality"; do
  read -r -a flags <<< "$args"
  cargo check --locked "${flags[@]}"
done
for args in "-p iati-arrow --features quality" "-p iati-crates --no-default-features --features quality"; do
  read -r -a flags <<< "$args"
  tree=$(cargo tree --locked -e normal "${flags[@]}")
  if grep -E 'reqwest|tokio' <<< "$tree"; then
    echo "Unexpected network dependency in $args" >&2
    exit 1
  fi
done
# HTTP report retrieval must not enable XML submission.
http=$(cargo tree --locked -p iati-crates --no-default-features --features validator-http -e normal -f '{p} {f}')
if grep -E '^.*iati-validator .*submit' <<< "$http"; then
  echo "Report lookups unexpectedly enable submission" >&2
  exit 1
fi
python3 -B scripts/validator_viewer.py
python3 -B scripts/consumers.py
