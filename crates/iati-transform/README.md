# iati-transform

<!-- iati:badges -->
[![Workspace CI on main](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/codywallace/iati-crates/actions/workflows/ci.yml)
[![Source 0.3.0](https://img.shields.io/badge/source-0.3.0-44546a)](https://github.com/codywallace/iati-crates)
[![Minimum Rust 1.95](https://img.shields.io/badge/rust-1.95-934522?logo=rust)](https://rustup.rs/)
[![GNU AGPL v3 only](https://img.shields.io/badge/license-AGPL--3.0--only-426750)](https://spdx.org/licenses/AGPL-3.0-only.html)
[![iati-transform on crates.io](https://img.shields.io/crates/v/iati-transform)](https://crates.io/crates/iati-transform) [![iati-transform downloads](https://img.shields.io/crates/d/iati-transform)](https://crates.io/crates/iati-transform) [![iati-transform docs.rs](https://img.shields.io/docsrs/iati-transform)](https://docs.rs/iati-transform/)
<!-- /iati:badges -->

**Aggregate signed IATI transactions by flow type, currency and reporting period while tracking which amounts contributed.**

## Installation

Use Rust 1.95 or later. For the crates.io release, add the following to `Cargo.toml`.

```toml
[dependencies]
iati-transform = "0.3.0"
iati-types = "0.3.0"
```

The default `serde` feature enables serialisation. Add `fx` for historical conversion. Use the companion `iati-types` crate to construct records.

Upgrading from 0.1? Read the [migration guide](https://github.com/codywallace/iati-crates/blob/main/docs/migration.md) and recalculate affected totals from source.

<details>
<summary>Use a local checkout</summary>

If your project sits beside the [IATI Crates checkout](https://github.com/codywallace/iati-crates), use these entries under `[dependencies]` in place of the registry versions.

<!-- iati:dependency -->
```toml
iati_transform = { package = "iati-transform", path = "../iati-crates/crates/iati-transform" }
iati_types = { package = "iati-types", path = "../iati-crates/crates/iati-types" }
```
<!-- /iati:dependency -->

</details>

## Check a selection

Use `native_totals` for a checked, single-activity result. Each type and currency has a separate bucket. Calculations retain signs and zero amounts. The `fx` feature enables `disbursements_in` and historical pricing through `Totals::in_currency`.

<!-- iati:example -->
```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use iati_transform::{Totals, native_totals};
    use iati_types::{Activity, Money, Transaction, TxType};
    let mut activity = Activity::new("A");
    assert!(native_totals(&activity)?.groups.is_empty());
    let usd = "USD".parse::<iati_types::CurrencyCode>()?;
    activity.default_currency = Some(usd.clone());
    let day = "2020-01-01".parse()?;
    for amount in [100, -20] {
        let mut value = Money::new(amount.into());
        value.value_date = Some(day);
        let tx = Transaction::new(TxType::Disbursement, day, value);
        activity.transactions.push(tx);
    }
    let report = Totals::new()
        .only(TxType::Disbursement)
        .by_transaction_year()
        .collect_issues()
        .for_activity(&activity)?;
    assert_eq!(report.coverage().selected, 2);
    let net = report.year_total(2020, TxType::Disbursement, &usd);
    assert_eq!(net, Some(80.into()));
    report.require_complete()?;
    Ok(())
}
```
<!-- /iati:example -->

A successful empty selection differs from a zero-valued bucket. In issue mode inspect `coverage()`, `counts`, `uncovered` and `issues`. Samples default to 100. Unknown type codes count as unclassifiable. Every selected row is an identity, a conversion or an exclusion. Calling `require_complete` rejects exclusions and unclassifiable rows. Periods use the transaction date. The second period component is zero for years, 1–4 for quarters and 1–12 for months. Fiscal years are labelled by their start year.

In 0.1, `FxCurrency::Fixed` changed currency labels at parity and both rollup functions skipped missing currencies. In 0.2 the simulated strategy is removed, both functions return `Result` and `Report::year_total` looks up native yearly sums. Use `Report::rows` for portable serialisation, including decimal text and string codes.

## Combining files and partitions

Use `Totals::for_activities` with borrowed activities or push streamed activities into `Totals::accumulator`. Merge accumulators before finishing them. A failed strict operation invalidates the accumulator. Matching queries must use the same grouping, selection, issue limit and valuation identity. A multi-activity report pools its inputs. Issue samples carry the activity identifier and per-activity ordinal. Repair ordinals refer to the combined input stream and retain every repair. Merge in encounter order for stable samples.

```rust
use iati_transform::Totals;
use iati_types::Activity;
let query = Totals::new().by_month();
let mut first = query.accumulator()?;
first.push(&Activity::new("A"))?;
let mut second = query.accumulator()?;
second.push(&Activity::new("B"))?;
first.merge(second)?;
let report = first.finish()?.require_complete()?;
assert_eq!(report.coverage().seen, 0);
# Ok::<(), iati_transform::TransformError>(())
```

Native sums and uncovered amounts accumulate as wide integers at scale 28. A final native value must fit `Decimal` exactly. Converted sums retain the working precision in `Amount::Converted`. Use `Report::amount_at` for either representation. The older `total_for` and `year_total` helpers return native amounts only.

## Divide a payment once

`shares::divide` splits one transaction among its recipients or sectors under a single stated policy. A classification on the transaction takes the whole amount. Otherwise the activity's percentages apply when they total exactly 100, or lie within a tolerance you pass. Anything else comes back whole as `Basis::Undeclared` or `Basis::Unresolved` with a reason. Nothing is split evenly, guessed or dropped.

`Division::amounts` divides exactly at twelve decimal places and gives the remainder to the last part, so the parts always add up to the payment. Read the publication with extended options, because the default projection omits these classifications. `Report::count` and `count_at` return how many transactions contributed to a group. These are new in 0.3.0.

## Read codes with white space

Some publications carry `<transaction-type code="3 "/>`. That text is not the code `3`. The default keeps every code as published, so the payment has no known type: a strict report stops and shows the code in quotes, and a report that collects issues counts the payment outside every group. `Codes::Trimmed` reads such a code without its surrounding white space.

```rust
use iati_transform::{Codes, Totals};
use iati_types::{Activity, Money, Transaction, TxType};

let day = "2020-01-01".parse()?;
let mut value = Money::new(100.into());
value.currency = Some("USD".parse()?);
value.value_date = Some(day);
let mut padded = Transaction::new(TxType::Unknown(0), day, value);
padded.set_code("3 ")?;
let mut activity = Activity::new("A");
activity.transactions.push(padded);

let error = Totals::new().for_activity(&activity).unwrap_err();
assert_eq!(error.to_string(), "A, transaction 1: unknown code \"3 \"");
let published = Totals::new().collect_issues().for_activity(&activity)?;
assert_eq!((published.coverage().selected, published.padded_codes), (0, 1));

let trimmed = Totals::new().codes(Codes::Trimmed).for_activity(&activity)?;
assert_eq!((trimmed.coverage().selected, trimmed.padded_codes), (1, 1));
assert_eq!(trimmed.count_at(None, TxType::Disbursement, &"USD".parse()?), 1);
# Ok::<(), Box<dyn std::error::Error>>(())
```

`Report::padded_codes` counts the affected transactions under either policy, so a report can always say how many payments the choice moves. Run both to see the difference in the totals. Accumulators merge only under one policy. `Codes` is new in 0.3.0.

## Ask one question of XML and SQL

`request::Request` holds one totals question: a type code, a period taken from the transaction date, an optional division by recipient or sector, and an optional target currency. `Request::group` places a row in its group as XML is read. `Request::sql` writes the same question for DuckDB or PostgreSQL over the tables that the `iati` command exports. Both follow the rules in the module documentation, so the answer does not depend on the route.

```rust
use iati_transform::request::{By, Dialect, Period, Request};

let question = Request {
    only: Some("3".into()),
    period: Period::Year,
    by: By::Sector,
    target: None,
};
let statement = question.sql(Dialect::DuckDb);
assert!(statement.contains("sectors"));
assert_ne!(statement, question.sql(Dialect::Postgres));
```

The module is new in 0.3.0. The [repository's engine check](https://github.com/codywallace/iati-crates/blob/main/scripts/engines.py) runs the generated statements on both engines against answers calculated from XML by separate code.

## Track which transactions count

Start with `native_totals` to keep currencies separate. An explicit currency on a value takes precedence over the activity default. A missing currency on a selected row needs resolution. To review a partial calculation, inspect its issues and coverage before using the result. Use the unfinished accumulator for merges across files.

Run the aggregation tests with all features enabled from the workspace root.

```sh
cargo test --locked -p iati-transform --all-features
```

Disbursements use code 3 and expenditure uses code 4. A zero net from signed flows has a different meaning from no matching rows.

---

[Valuation choices](https://github.com/codywallace/iati-crates/blob/main/docs/migration.md#valuation-choices) · [Workspace](https://github.com/codywallace/iati-crates) · Contributing guide in `.github/CONTRIBUTING.md`

Eligible code uses `AGPL-3.0-only`. Each package includes `LICENSE` and `THIRD-PARTY-NOTICES.md` with attribution and earlier grants. Contact [Cody Wallace personally](https://github.com/codywallace) to negotiate separate proprietary terms for specific versions and components. See `docs/legal/LICENSING.md` in the repository.
