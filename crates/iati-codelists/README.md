# iati-codelists

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-codelists on crates.io](https://img.shields.io/crates/v/iati-codelists)](https://crates.io/crates/iati-codelists) [![iati-codelists downloads](https://img.shields.io/crates/d/iati-codelists)](https://crates.io/crates/iati-codelists) [![iati-codelists docs.rs](https://img.shields.io/docsrs/iati-codelists)](https://docs.rs/iati-codelists/)
<!-- /iati:badges -->

**Resolve an IATI code to its label and status using the reporting version and the vocabulary selected by the publisher.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-codelists = "0.3.0"
```

All bundled editions are available without feature switches or network access.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_codelists = { package = "iati-codelists", path = "../iati-crates/crates/iati-codelists" }
```
<!-- /iati:dependency -->

</details>

## Keep the original code

A code can have different meanings under different vocabularies. Use the typed `Code` interface for a known list or resolve the vocabulary through `Context`. Store the input token, vocabulary and version alongside the human-readable label. Preserve unknown external membership for review.

Run the code, vocabulary and label checks from the workspace root.

```sh
cargo test --locked -p iati-codelists --all-features
```

Check the coverage matrix before using historical or publisher-specific codes. A pinned edition cannot establish every earlier effective date.

## Display a transaction type

<!-- iati:example -->
```rust
use iati_codelists::{List, Version};

fn main() {
    let raw = "3";
    let label = List::TransactionType.label(Version::V203, raw, "en");
    println!("{}", label.unwrap_or(raw));
}
```
<!-- /iati:example -->

Falling back to the input token is a display decision. Keep the lookup result available for validation.

## Typed and reverse lookup

Look up pinned IATI codes offline. Tables load once on first use. Unknown values stay intact.

```rust
use iati_codelists::{Code, Version, vocab, List};
let kind = Code::<vocab::TransactionType>::new("3", Version::V203);
assert_eq!(kind.label("en"), Some("Disbursement"));
let catalog = List::TransactionType.catalog(Version::V203).unwrap();
assert_eq!(catalog.by_label("en", "Disbursement").next().unwrap().code, "3");
```

Use `Context::new(version, path).with_vocabulary("2").resolve(code)` to interpret a sector in context. Use `resolve_with` for externally maintained lists. Implement `ExternalVocabulary` with an explicit source and edition. A missing code in an incomplete list requires investigation. Codes and labels use exact matching. Display labels try the requested language, primary language, English and then the first available translation. FileFormat includes two duplicate codes in the source. Forward lookup returns the first occurrence, and the entries array retains both.

See [coverage and mapping conditions](https://github.com/codywallace/iati-crates/blob/main/crates/iati-codelists/COVERAGE.md). The [Vocabulary entry](https://reference.iatistandard.org/en/iati-standard/203/codelists/vocabulary/) explains why this historical name has no current table. Non-core lists are shared across versions. Status and dates are reported as published. A missing date cannot establish historical validity. The public table version is selected independently of the language.

Adapted from the [IATI Standard](https://iatistandard.org/), copyright Development Initiatives on behalf of the IATI Secretariat, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). [Licence and external description exclusions](https://github.com/IATI/IATI-Guidance/blob/main/en/license.rst). This snapshot omits replicated descriptions. Consult each catalogue URL for the external authority and current terms. Rust code is available under AGPL-3.0-only for eligible project code. See the source lock and checksums for exact revisions.

---

[Vocabulary coverage matrix](https://github.com/codywallace/iati-crates/blob/main/crates/iati-codelists/COVERAGE.md) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
