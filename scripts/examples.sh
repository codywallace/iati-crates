#!/usr/bin/env bash
# Offline after cargo fetch --locked. No service calls, database or XML uploads.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_NET_OFFLINE=true
fixtures=crates/iati-crates/tests/data
python3 -B scripts/references.py

cargo run --locked -p iati-crates --example totals -- "$fixtures/wwf.xml"
wwf=$(cargo run --locked -p iati-crates --features fx --example disbursements -- \
    "$fixtures/wwf.xml" "$fixtures/rates.json" USD)
printf '%s\n' "$wwf"
[[ "$wwf" == 'XM-DEMO-MULTI USD 51014.00 (3 disbursements)' ]]
country=$(cargo run --locked -p iati-crates --features finance --example country)
printf '%s\n' "$country"
[[ "$country" == $'ZM only · 2020 · USD 111.31\nPending allocation · 2020 · USD 500.00' ]]
budget=$(cargo run --locked -p iati-crates --no-default-features --features schema --example organisation_budgets)
printf '%s\n' "$budget"
[[ "$budget" == 'demo@v1 record 1 budget 1 | XM-DEMO-1001 via XM-DEMO-1001 | ZM 2027-01-01..2027-12-31 | USD 250000.00 (inherited) | status 2 (committed) | value-date 2026-10-01' ]]
cargo run --locked -p iati-crates --features finance,validation,full-json --example full
cargo run --locked -p iati-crates --features fx --example custom_provider
cargo run --locked -p iati-crates --no-default-features --features bulk,validation,validator --example bulk_reports
cargo run --locked -p iati-validator --example with_validation
