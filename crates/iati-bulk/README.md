# iati-bulk

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-bulk on crates.io](https://img.shields.io/crates/v/iati-bulk)](https://crates.io/crates/iati-bulk) [![iati-bulk downloads](https://img.shields.io/crates/d/iati-bulk)](https://crates.io/crates/iati-bulk) [![iati-bulk docs.rs](https://img.shields.io/docsrs/iati-bulk)](https://docs.rs/iati-bulk/)
<!-- /iati:badges -->

**Verify IATI Bulk Data Service archives, retain a publication inventory and synchronise the datasets you select.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-bulk = "0.3.0"
```

Acquisition and offline replay ship together. The crate uses Tokio and reqwest and has no feature switches. Only explicit client calls contact the service.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_bulk = { package = "iati-bulk", path = "../iati-crates/crates/iati-bulk" }
```
<!-- /iati:dependency -->

</details>

## Inspect a local index

Root and version detection examines the first 64 KiB, including BOM-marked UTF-16. The integrity check always hashes the original bytes. Choose iati-schema for full UTF-16 input. A detected wrapper alone cannot establish document validity.

Mirror the [IATI Bulk Data Service](https://bulk-data.iatistandard.org/) and verify a local archive without extracting it. Each dataset has an explicit outcome. Registry membership and availability of cached files are counted separately.

<!-- iati:example -->
```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use iati_bulk::Index;
    let payload = br#"{"index_created":"2024-01-01T00:00:00Z",
    "index_created_unix_timestamp":1704067200,"datasets":[]}"#;
    assert_eq!(Index::parse(payload)?.cached(), 0);
    Ok(())
}
```
<!-- /iati:example -->

Use `Client::download_archive` to spool and verify a full ZIP before promotion. `Snapshot::open(path)?.verify()?` works offline. `verify_with` streams each expected member through a callback. Stage changes until the outcome is verified. The archive reader supports single-volume classic ZIP, stored and deflated members. It checks directory counts, paths, links, declared sizes, expanded bytes, CRC and the published whole-file SHA-1. It checks registration paths, publisher IDs, hashes, cached URLs and timestamps against the companion indices when present. It records local SHA-256 identities.

`Client::index` fetches the full manifest. `Client::sync` accepts a pinned index, destination directory and optional dataset IDs. Use an empty ID slice to process every registration. The client uses same-origin cached URLs, up to four downloads by default, temporary files, conditional ETags and bounded retries. It restarts an interrupted body, rehashes completed files and saves a content-addressed audit. Each worker awaits bounded writes. `write_buffer` defaults to 64 KiB, so four active transfers use at most 256 KiB of file write buffers. This excludes HTTP, TLS and filesystem overhead. No body queue is held in memory. Use a dedicated trusted cache directory. `Scope::Cached` tolerates unavailable registrations, `Registered` requires every registration and `Selected` tolerates only intentionally excluded IDs. The audit measures byte integrity separately from suitability for finance.

## Fetch and replay

From the workspace root, the first command downloads the complete archive to a dedicated cache. The second downloads only the requested registration. Use a real dataset UUID from the current index. The third reads an existing archive entirely offline and creates a new inventory file. Keep the inventory path unique for each run.

```sh
cargo run --release --locked -p iati-bulk --example fetch -- archive target/iati-cache
cargo run --release --locked -p iati-bulk --example fetch -- datasets target/iati-cache "$DATASET_ID"
cargo run --release --locked -p iati-bulk --example mirror -- "$ZIP_PATH" target/inventory.json
```

By default the fetch example uses the public service. Set `IATI_MIRROR_URL` only to use a trusted mirror. The archive is downloaded again on each full fetch. Use offline replay or selective sync for repeated runs.

To inspect an earlier registration snapshot without a network request, run `cargo run --locked -p iati-bulk --example index -- datasets-full.json`. The mirror inventory contains an integrity audit and a per-dataset map. Each tuple records accepted activities, transactions, organisations, the failure reason if any and the count of organisations with empty names. Failed files contribute zero accepted records.

## Replaying a publication

`Dataset::verify_local` streams an existing copy under a byte limit. Check its status. `Outcome::read_verified` binds each subsequent pass to the original byte count, SHA-1 and local SHA-256. Stage effects through the final digest check. Retain the original file even when typed parsing fails. A stale cached body remains inspectable. The separate optional `Outcome::registry_hash` comes from the full index field `hash_excluding_generated_timestamp` and identifies the service revision. Do not substitute the raw digest or an ETag. No Validator lookup occurs in this crate.

## Record what the mirror actually supplied

Preserve registrations without a body, cached copies left by failed updates and unsupported versions as separate outcomes. An intact download can still contain a rejected activity. Keep the original byte digests and the service’s timestamp-excluding revision hash in separate fields.

From the workspace root, run the publication review on local fixtures.

```sh
cargo run --locked -p iati-crates --no-default-features --features bulk,validation,validator --example bulk_reports
```

The offline example reviews activity and organisation publications. Treat a fatal parse or digest failure as a failed import even after earlier records were delivered.

## Audit a snapshot

Keep counts for registrations, available bodies, stale bodies, unsupported versions, accepted records and failed documents. These counts have different denominators. A missing body cannot establish that a publisher reported zero activities.

The [live example](https://github.com/codywallace/iati-crates/blob/main/crates/iati-crates/examples/bulk_stream.rs) shows selective acquisition into a new destination. Fetching a file and asking the Validator for a report are independent operations.

---

[Publication inspection](https://github.com/codywallace/iati-crates/blob/main/docs/validation.md#use-the-original-publication) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Use a verified organisation dataset with the [facade publication reader](https://github.com/codywallace/iati-crates/blob/main/docs/organisation-budgets.md). Preserve both file and registry digests. The organisation index describes publishers. Only the organisation XML carries these budget headers.

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
