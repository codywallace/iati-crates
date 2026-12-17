# iati-types

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.2.0](https://img.shields.io/badge/source-0.2.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-types on crates.io](https://img.shields.io/crates/v/iati-types)](https://crates.io/crates/iati-types) [![iati-types downloads](https://img.shields.io/crates/d/iati-types)](https://crates.io/crates/iati-types) [![iati-types docs.rs](https://img.shields.io/docsrs/iati-types)](https://docs.rs/iati-types/)
<!-- /iati:badges -->

**Share typed activities, transactions and monetary amounts between readers, calculations and your own Rust code.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-types = "0.2.0"
```

Disable the default `serde` feature if you do not need model serialisation.

Upgrading from 0.1? Read the [migration guide](https://github.com/codywallace/iati-crates/blob/main/docs/migration.md) and recalculate affected totals from source.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_types = { package = "iati-types", path = "../iati-crates/crates/iati-types" }
```
<!-- /iati:dependency -->

</details>

## Keep one model across your pipeline

Use this crate when another part of your application already provides parsed data. Construct an activity with `Activity::new` and use `Transaction::new` and `Money::new` for its flows. Parse a currency into `CurrencyCode` at the input boundary. Keep the reported transaction token available for audit.

Check the shared model with optional features disabled from the workspace root.

```sh
cargo test --locked -p iati-types --no-default-features
```

Inspect `cargo tree -d` if records from two dependencies appear incompatible. All IATI packages should resolve to the same version and source of this model.

## Check currency input

<!-- iati:example -->
```rust
use iati_types::CurrencyCode;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let currency = "GBP".parse::<CurrencyCode>()?;
    assert_eq!(currency.as_str(), "GBP");
    Ok(())
}
```
<!-- /iati:example -->

A valid currency code still needs a dated rate for conversion. Keep rate lookup outside your model.

## Build a signed transaction

Owned records for IATI activity finance. Dates use the declared civil day. Monetary amounts use `Decimal`. The default `serde` feature enables model snapshots. With defaults disabled, dates and decimals remain available.

```rust
use iati_types::{Activity, Money, Transaction, TxType, civil, decimal};

let mut activity = Activity::new("A");
activity.default_currency = Some("gbp".parse()?);
let day = civil("2024-01-01+02:00")?.0;
let mut money = Money::new(decimal("-12.3400")?);
money.value_date = Some(day);
activity.transactions.push(Transaction::new(TxType::Disbursement, day, money));
assert_eq!(activity.default_currency.as_ref().unwrap().as_str(), "GBP");
# Ok::<(), Box<dyn std::error::Error>>(())
```

The pinned [IATI Currency list](https://codelists.codeforiati.org/api/json/en/Currency.json) in `src/codes.in` includes historical entries. Currency membership does not establish validity for a specific date or availability of a price series. Use `str::parse` for validated inputs. The infallible legacy `From` constructor normalises case and requires validation at the financial boundary. Raw unknown transaction codes are available through `Transaction::code_text`.

For legacy or manually constructed values, use `Transaction::set_code` to retain the exact unknown token. `TxType::from_str` accepts canonical unsigned codes only. The model stores amounts as decimal strings under Serde to avoid implicit floating-point conversions. Both model and financial JSON readers reject excess scale.

The financial compatibility inventory accepts 306 codes, including historical units. The independent iati-codelists snapshot contains 176 currency entries. All 176 pass the compatibility check. Use version-specific membership for publication diagnostics and keep financial eligibility separate.

The currency compatibility set retains code tokens only. See the [IATI Standard licence and replicated data terms](https://github.com/IATI/IATI-Guidance/blob/main/en/license.rst) before redistributing external data.

---

[Model and migration guide](https://github.com/codywallace/iati-crates/blob/main/docs/migration.md) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
