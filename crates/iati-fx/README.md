# iati-fx

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-fx on crates.io](https://img.shields.io/crates/v/iati-fx)](https://crates.io/crates/iati-fx) [![iati-fx downloads](https://img.shields.io/crates/d/iati-fx)](https://crates.io/crates/iati-fx) [![iati-fx docs.rs](https://img.shields.io/docsrs/iati-fx)](https://docs.rs/iati-fx/)
<!-- /iati:badges -->

**Value transactions against a reproducible historical rate snapshot and retain the inputs behind each conversion.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-fx = "0.3.0"
iati-types = "0.3.0"
```

Offline by default. Enable `imf` for the asynchronous client. The pricing example also uses the shared `iati-types` model.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_fx = { package = "iati-fx", path = "../iati-crates/crates/iati-fx" }
iati_types = { package = "iati-types", path = "../iati-crates/crates/iati-types" }
```
<!-- /iati:dependency -->

</details>

## Price a transaction

Use `Snapshot` for reproducible, offline, monthly period-average valuation. Snapshots require a provider, revision, mapping version and exact decimal strings. They reject missing provenance, duplicate keys, malformed currency codes, invalid months and nonpositive observations. USD is the implicit anchor.

<!-- iati:example -->
```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use iati_fx::{Direction, Observation, Policy, Snapshot, YearMonth};
    use iati_types::{Money, Transaction, TxType};
    let rates = Snapshot::new(
        "illustration",
        "1",
        "demo",
        [Observation {
            currency: "DKK".parse()?,
            period: YearMonth::new(2024, 3)?,
            series: "DNK.XDC_USD.PA_RT.M".into(),
            rate: "7".into(),
            direction: Direction::UnitsPerUsd,
        }],
    )?;
    let mut money = Money::new(70.into());
    money.currency = Some("DKK".parse()?);
    money.value_date = Some("2024-03-31".parse()?);
    let tx = Transaction::new(TxType::Disbursement, "2024-04-01".parse()?, money);
    let usd = "USD".parse()?;
    let v = rates.value(&tx, None, &usd, Policy::ValueDate)?;
    assert_eq!(v.units.text(2)?, "10.00");
    Ok(())
}
```
<!-- /iati:example -->

Use `Snapshot::open`, `Snapshot::read` or `to_bytes` for `iati-fx/monthly-average/v1`. Quote legs are expressed in units per USD, inverting a declared inverse series explicitly. Each signed amount is multiplied by the target leg and divided by the source leg as an exact rational. Half-even rounding produces integer units at scale 28. Sum units before reporting at the desired scale. `Units::text` also represents sums that exceed the public decimal coefficient. Missing value dates fail unless the caller selects `AllowTransactionDate`, which records repairs.

The `imf` feature adds an asynchronous IMF ER client and a strict decoder. Provide a dated, reviewed area mapping. Use `imf::fetch` for up to 30 distinct areas. For larger sets `imf::fetch_all` coalesces identical ranges, groups requests by area and returns one validated snapshot. Save the ordered raw bodies with the mappings and use `imf::replay` for offline reconstruction. If a batch fails, the combined snapshot is unavailable. The importer requires complete attribute arrays, monthly period averages at scale zero and null or normal status. It rejects duplicate keys, missing months, ambiguous mappings and conflicting quote directions. The [IMF ER](https://data.imf.org/Datasets/ER) offline test fixture covers CHN, GBR and NGA from January 2016 to March 2021, retrieved on 14 December 2026 UTC. See [IMF attribution and terms](https://www.imf.org/en/About/copyright-and-terms).

`FxTable` and `FxProvider` remain available for compatibility with simple decimal multipliers. Prefer `FxTable::insert` to editing its legacy public map. Table conversions use the original quote legs before rounding to a representable decimal. Use the snapshot path for auditable totals. Python and network access are unnecessary for offline pricing.

All SDMX fixtures in `tests/data` use invented values and a demonstration dataflow. They exercise forward and inverse quotes and a regional series. Use [the official service](https://data.imf.org/en/Resource-Pages/IMF-API) and review the [provider terms](https://www.imf.org/en/About/copyright-and-terms) for real data.

## Convert at the value date

Select the rate with each transaction’s `value-date` and group by its transaction date. Keep the target currency, snapshot identifier and any repair policy with the result. The example reads pinned monthly observations locally. Live IMF acquisition is a separate opt-in path.

Value the three illustrative disbursements with the included snapshot from the workspace root.

```sh
cargo run --locked -p iati-crates --features fx --example disbursements -- \
  crates/iati-crates/tests/data/wwf.xml crates/iati-crates/tests/data/rates.json USD
```

The synthetic fixture yields USD 51,014.00 under its explicit policy. For a different source of rates, run the facade’s `custom_provider` example.

---

[Financial regression tests](https://github.com/codywallace/iati-crates/blob/main/crates/iati-crates/tests/references.rs) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
