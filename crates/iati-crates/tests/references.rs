// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(all(feature = "xml", feature = "transform"))]
use iati_crates::{Activity, CurrencyCode, Decimal, TxType, transform, xml};
fn fixture(name: &str) -> Vec<Activity> {
    xml::open(format!(
        "{}/tests/data/{name}.xml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}
fn disb(a: &[Activity], currency: &str) -> Decimal {
    transform::aggregate_by_type(a, transform::FxCurrency::Native)
        .unwrap()
        .total_for(TxType::Disbursement, &CurrencyCode::from(currency))
        .unwrap()
}
#[test]
fn published_native_buckets() {
    assert_eq!(disb(&fixture("usaid"), "USD"), Decimal::from(20010));
    for (id, c, v) in [
        ("wwf", "CNY", 350070),
        ("wwf", "GBP", 800),
        ("malaria", "GBP", 712),
        ("malaria", "NGN", 8900),
    ] {
        assert_eq!(disb(&fixture(id), c), Decimal::from(v));
    }
}
#[cfg(feature = "fx")]
#[test]
fn published_fx_nets() {
    use iati_crates::fx::Snapshot;
    let rates = Snapshot::read(&include_bytes!("data/rates.json")[..]).unwrap();
    assert_eq!(rates.len(), 189);
    assert_eq!(
        rates.digest(),
        Snapshot::read(rates.to_bytes().unwrap().as_slice())
            .unwrap()
            .digest()
    );
    let usd = "USD".parse().unwrap();
    for (name, amt, n, other) in [("wwf", "51014.00", 3, 0), ("malaria", "979.00", 182, 16)] {
        let mut a = fixture(name).remove(0);
        let check = |a: &Activity| {
            let v = transform::disbursements_in(a, &usd, &rates).unwrap();
            assert_eq!(v.rounded(2).unwrap().to_string(), amt);
            let report = transform::Totals::new()
                .only(TxType::Disbursement)
                .in_currency(&usd, &rates)
                .for_activity(a)
                .unwrap();
            assert_eq!(report.coverage().converted, n);
            assert_eq!(report.coverage().out_of_scope, other);
            assert!(report.coverage().complete());
            v
        };
        let first = check(&a);
        a.transactions.reverse();
        assert_eq!(first, check(&a));
        let mut total = iati_crates::fx::Units::default();
        for t in &a.transactions {
            if t.tx_type == TxType::Disbursement {
                let v = rates
                    .value(t, a.default_currency.as_ref(), &usd, Default::default())
                    .unwrap();
                total.add(&v.units);
            }
        }
        assert_eq!(first, total);
    }
}

#[cfg(all(feature = "validator", feature = "fx"))]
#[test]
fn enrichment_preserves_all_reference_flows_and_unrounded_units() {
    use iati_crates::{
        Review,
        fx::{Snapshot, Units},
        validator::{Coverage, Detail, Inventory, Policy, Scope, Selector, Session, Source},
    };
    use serde_json::json;
    let rates = Snapshot::read(&include_bytes!("data/rates.json")[..]).unwrap();
    let usd = "USD".parse().unwrap();
    for (name, expected, count) in [
        ("usaid", "20010", 202),
        ("wwf", "51014.00", 3),
        ("malaria", "979.00", 198),
    ] {
        let rows = fixture(name);
        let total = |rows: &[Activity]| {
            let mut units = Units::default();
            // Preserve all activities in coverage, including USAID's 18
            // transaction-free records. Only aggregate matching flows.
            for a in rows.iter().filter(|a| {
                a.transactions
                    .iter()
                    .any(|t| t.tx_type == TxType::Disbursement)
            }) {
                units.add(&transform::disbursements_in(a, &usd, &rates).unwrap());
            }
            units
        };
        let before = total(&rows);
        let source = Source {
            version: Some("2.03"),
            ..Source::activity(name, "synthetic", None)
        };
        let inv = Inventory::from_complete(source, rows.iter().map(|a| Some(&a.iati_identifier)))
            .unwrap();
        // Two synthetic messages on one record, independently of the financial predicate.
        let control = json!({"registry_id":name,"registry_hash":"synthetic","document_url":"https://example.org/demo","valid":true,
        "report":{"valid":true,"fileType":"iati-activities","iatiVersion":"2.03","summary":{"critical":0,"error":2,"warning":0,"advisory":0},
        "errors":[{"identifier":rows[0].iati_identifier,"errors":[{"category":"demo","errors":[
            {"id":"1","severity":"error","message":"first","context":[]},{"id":"2","severity":"error","message":"second","context":[]}
        ]}]}]}});
        let mut reports = Session::new(
            |_: Selector<'_>, _: Detail| Ok(serde_json::to_vec(&control).unwrap()),
            Detail::Full,
            Default::default(),
        );
        let linked = inv.link(&reports.assess(source).unwrap()).unwrap();
        let mut coverage = Coverage::default();
        let mut gate = Coverage::default();
        let review = Review::default();
        let filter = Review::default().policy(Scope::Activity, Policy::NoErrors);
        let retained = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let observed = review
                    .apply(
                        row.clone(),
                        linked.at(i + 1),
                        Scope::Activity,
                        &mut coverage,
                    )
                    .unwrap();
                assert!(observed.selection.include && observed.selection.decision.is_none());
                let filtered = filter
                    .apply((), observed.assessment, Scope::Activity, &mut gate)
                    .unwrap();
                assert_eq!(filtered.selection.include, i > 0);
                observed.row
            })
            .collect::<Vec<_>>();
        assert_eq!(coverage.included, rows.len() as u64);
        assert_eq!((gate.excluded, gate.unresolved), (1, 0));
        assert_eq!(retained, rows);
        assert_eq!(
            retained.iter().map(|a| a.transactions.len()).sum::<usize>(),
            count
        );
        let after = total(&retained);
        assert_eq!(after, before);
        assert_eq!(
            after.rounded(2).unwrap(),
            expected.parse::<Decimal>().unwrap()
        );
    }
}
