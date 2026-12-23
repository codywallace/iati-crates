# iati-validator

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-validator on crates.io](https://img.shields.io/crates/v/iati-validator)](https://crates.io/crates/iati-validator) [![iati-validator downloads](https://img.shields.io/crates/d/iati-validator)](https://crates.io/crates/iati-validator) [![iati-validator docs.rs](https://img.shields.io/docsrs/iati-validator)](https://docs.rs/iati-validator/)
<!-- /iati:badges -->

**Read an official publication report once, inspect findings for individual records and apply a filtering policy only when requested.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-validator = "0.3.0"
```

Offline by default. Use `http` for published report retrieval. The additional `submit` feature exposes a separate explicit XML upload operation.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_validator = { package = "iati-validator", path = "../iati-crates/crates/iati-validator" }
```
<!-- /iati:dependency -->

</details>

## Separate a report from the decision

Look up the publication by its identity and revision. Match an activity against the complete occurrence inventory before using findings to exclude it. A repeated identifier or an incomplete report can leave the result unresolved. Keep record findings, file messages and the original report available separately.

Run the local policy example from the workspace root without sending a file or a credential.

```sh
cargo run --locked -p iati-validator --example with_validation
```

Annotation keeps the records. Activity-level and document-level policies can keep different populations. Submission needs explicit code and remains disabled during routine tests.

## Choose the detail and scope

Use `Detail::Summary` for document counts. Choose `Detail::Full` for activity-specific messages and context. A document summary alone cannot identify which activity caused an error.

<!-- iati:example -->
```rust
use iati_validator::{Decision, Policy, Report};
fn main() -> iati_validator::Result<()> {
    let summary = br#"{"valid":true,"fileType":"iati-activities","iatiVersion":"2.03",
        "summary":{"critical":0,"error":1,"warning":0,"advisory":0}}"#;
    let report = Report::parse(summary)?;
    assert_eq!(report.decide(Policy::NoCritical), Decision::Pass);
    assert_eq!(report.decide(Policy::NoErrors), Decision::Fail);
    Ok(())
}
```
<!-- /iati:example -->

In the mixed-publication control, annotation kept 1,000 activities. A record policy excluded 15 critical activities. The same threshold applied to the whole publication excluded all 1,000. Keep the unknown-evidence decision explicit.

## Published report evidence

Read [IATI Validator reports](https://developer.iatistandard.org/api-details#api=iati-validator-v2&operation=get-pub-get-report) and evaluate explicit publication, activity or organisation policies. No feature initiates a request.

## Start offline

```rust
use iati_validator::{Decision, Policy, Published};

let data = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/published.json"));
let publication = Published::parse(data)?;
assert!(publication.valid);
assert_eq!(publication.decide(Policy::NoErrors), Decision::Fail);
assert_eq!(publication.report.findings()?.count(), 3);
# Ok::<(), iati_validator::Error>(())
```

`Published::parse` reads the existing-report envelope. `Report::parse` accepts a bare grouped report. `Evidence::parse` retains the original response, SHA-256, receipt time, integrity and an identifier index. Use these entry points on untrusted bytes. Direct Serde deserialization bypasses the input checks. Re-encoding can change bytes. Original spellings, extra fields, both validity flags, descriptions, details, codelists and individual contexts remain available. The [service statuses](https://docs.validator.iatistandard.org/en/latest/statuses/) allow a valid file to include non-critical findings.

From this crate directory, run `cargo run --example with_validation` for a synthetic provider. Inspect a saved document using `cargo run -q --example inspect < tests/data/published.json`. Add `-- --messages --identifier XM-DEMO-01` for details. Combine `--record-only`, `--severity`, `--category` and `--rule`. Filters preserve original ordinals and file summaries. Treat messages, contexts and saved snapshots as potentially sensitive publisher content.

## Match an occurrence

```rust
use iati_validator::{Decision, Detail, Inventory, Policy, Scope, Selector, Session, Source};

let raw = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/published.json"));
let provider = |_: Selector<'_>, _: Detail| Ok(raw.to_vec());
let mut reports = Session::new(provider, Detail::Full, Default::default());
let mut source = Source::activity("demo-id", "demo-hash", Some("XM-DEMO-01"));
source.version = Some("2.03");
let view = reports.assess(source)?;
assert_eq!(view.decide(Scope::Activity, Policy::NoErrors), Decision::Unknown);

// Simulates a complete, ordered XML scan of this exact revision.
let inventory = Inventory::from_complete(source, [Some("XM-DEMO-01"), Some("XM-DEMO-02")])?;
let publication = inventory.link(&view)?;
let first = publication.at(1)?;
assert_eq!(first.decide(Scope::Activity, Policy::NoErrors), Decision::Fail);
assert_eq!(first.summary().error, 1);
assert_eq!(first.issues().next().unwrap().issue.context.len(), 2);
assert_eq!(first.file_findings()?.count(), 1);
assert_eq!(first.schema_status(), None);
# Ok::<(), iati_validator::Error>(())
```

Use `InventoryScan` during an independent scan. Include missing IDs, duplicates and structurally rejected positions. Call `finish` only after clean EOF and verification of the source bytes. A filtered page or the report itself cannot establish uniqueness. A source version, kind, registry ID and service revision must match. Ordinals are one-based, including rejected records. Metadata indexes in the wire format are zero-based. Never substitute Solr offsets, titles or inferred duplicate suffixes. A transaction or budget hit supplies its parent activity identity.

`Assessment::issues` is for display and can include identifier-only matches. Inspect `attribution` and `summary().established`. `record_findings` requires an exact occurrence match. `schema_status` exposes only an explicit, verified element flag. `document_report` returns the original publication response. `file_findings` lists issues in the file group. `published().report.findings()` spans all groups. The group identifier `file` and the placeholder `noIdentifier` have special meaning.

## Choose the scope separately from the threshold

| Policy | Disqualifying reported findings |
| --- | --- |
| `NoCritical` | Critical |
| `NoErrors` | Critical or error |
| `NoWarnings` | Critical, error or warning |
| `Clean` | Any finding, including an advisory |

Use `assessment.decide(scope, policy)` or `assessment.evaluate(scope, &custom_rule)`. Implement `Rule` or supply a closure receiving `Scope` and `&Assessment`. A document decision spans every record and can use consistent summary counts. A record decision needs the complete matching source inventory and full, consistent evidence. A reported critical issue can establish failure. A positive element flag or positive document-wide schema result must support a pass. In a mixed file an unlisted sibling without explicit positive evidence remains unknown. A file-scoped critical, unlocatable groups, ambiguous identity, inconsistent metadata, conflicting flags, unknown severities or inconsistent totals prevent automatic record acceptance. Older summaries without an advisory count cannot prove `Clean`.

`Coverage::record` with no rule annotates every row. With a rule, `Unknown::Keep` retains unresolved rows, `Exclude` separates them and `Abort` returns an error. Never convert `Decision::Unknown` into `Pass`. Evaluate financial eligibility and local rules separately.

## Retrieve and replay

```rust,no_run
# #[cfg(feature="http")]
async fn existing(key: &str, registry_id: &str) -> iati_validator::Result<()> {
    use iati_validator::{Client, Detail, Selector};
    let client = Client::new(key)?;
    let evidence = client.get(Selector::Id(registry_id), Detail::Full).await?;
    let (bytes, pin) = evidence.snapshot()?;
    let replay = iati_validator::Evidence::replay(&bytes, pin)?;
    assert_eq!(replay.received_at(), evidence.received_at());
    Ok(())
}
# fn main() {}
```

Choose exactly one selector from `Id`, `Hash`, `Name` or `Url`. Use only public credential-free URLs. Checked lookups require the service to echo the selected identity. An ambiguous or mismatched response fails closed. `Detail::Summary` requests counts without groups. `Detail::Full` requires groups. See the [published contract](https://cdn.iatistandard.org/prod-iati-website/documents/IATI_Validator_API_Contract.pdf).

- Supply a synchronous `Provider` or closure to `Session::new` and use `Sourced` or `ValidateQuery` to annotate rows lazily. Use `Client::session` with Tokio and the `Reports` page interface for HTTP. The facade adapts the real Datastore and Bulk readers. `DATASTORE_FIELDS` describes the five-field minimal parent projection.
- Sessions deduplicate successes and failures by registry ID and service revision. Defaults allow four lookups and 32 MiB of retained response bodies. Indexes, allocations and outstanding references consume additional memory. `Options` defaults to one in-flight GET, no retries and a 45 second timeout. Configure up to 16 concurrent requests and three transient GET retries. Every attempt consumes budget. Avoid starting additional requests after authentication failure or throttling. Respect the reported retry interval and start a fresh session. `invalidate` drops one cached revision without resetting limits.
- Keep the receipt digest in a separate trusted manifest. The `IAV1` snapshot binds the exact response bytes, original acquisition time and provenance. Seed `Session::new(Offline, detail, budget)` via `seed` for network-free replay. Receipt time measures acquisition. The upstream generation time may be absent. A digest cannot establish the authenticity of a manifest received from an untrusted party.
- Inputs and explicit XML submissions are limited to 16 MiB each. Report parsing also caps structural tokens at 500,000 and checks duplicate keys and JSON depth. Inventories allow one million positions and 32 MiB of identifier bytes.
- `Client::submit_xml` transmits the supplied XML only when explicitly called and awaited. It accepts grouped ad hoc reports, including critical reports returned with HTTP 400 or 422. Submission is never a fallback for unavailable evidence. It does not establish a registered document revision.

AGPL-3.0-only.

## Interpreting incomplete summaries

A missing advisory count with otherwise zero counts gives `Status::AdvisoriesUnreported`. It can satisfy `NoWarnings` while `Clean` stays unknown. Prefer the scoped assessment for an attached record. File integrity, revision matches, unresolved attribution and incomplete counts still matter.

---

[Evidence, policy and replay](https://github.com/codywallace/iati-crates/blob/main/docs/validation.md#evidence-and-policy-decisions) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

`session.refresh(source).await?` explicitly requests a new report within the session limits. Keep the earlier assessment or its pinned snapshot. `validation_created()` exposes the server creation time when supplied. Compare response hashes, service metadata and receipt times separately. The [upstream monitor](https://github.com/codywallace/iati-crates/blob/main/docs/upstream-watch.md) cannot revise a returned finding.

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
