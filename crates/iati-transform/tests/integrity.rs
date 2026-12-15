// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_transform::*;
use iati_types::{Activity, Money, Transaction, TxType};
use rust_decimal::Decimal;

fn row(d: Decimal) -> Transaction {
    let mut m = Money::new(d);
    m.value_date = Some("2024-01-03".parse().unwrap());
    Transaction::new(TxType::Disbursement, m.value_date.unwrap(), m)
}
#[test]
fn coverage() {
    let mut a = Activity::new("A");
    a.transactions = vec![
        row(Decimal::ONE).with_currency_hint("USD".into()),
        row(Decimal::ZERO),
    ];
    a.transactions[1].value.currency = Some("EUR".into());
    assert!(native_totals(&a).is_err());
    let report = Totals::new().collect_issues().for_activity(&a).unwrap();
    assert_eq!(report.coverage().excluded, 1);
    assert_eq!(report.coverage().identity, 1);
    assert_eq!(report.coverage().seen, 2);
    assert!(report.require_complete().is_err());
    a.default_currency = Some("GBP".into());
    assert_eq!(
        native_totals(&a)
            .unwrap()
            .total_for(TxType::Disbursement, &"GBP".into()),
        Some(Decimal::ONE)
    );
    a.transactions[0].value.currency = Some("bad code".into());
    assert!(native_totals(&a).is_err());
}
#[test]
fn overflow_is_an_error() {
    let mut a = Activity::new("A");
    a.default_currency = Some("USD".into());
    a.transactions = vec![row(Decimal::MAX), row(Decimal::ONE)];
    assert!(native_totals(&a).is_err());
}

#[test]
fn native_cancellation_is_order_independent_without_rescaling() {
    let mut a = Activity::new("large");
    a.default_currency = Some("USD".into());
    let small = Decimal::new(1, 28);
    a.transactions = vec![row(Decimal::MAX), row(small), row(Decimal::MIN)];
    for _ in 0..3 {
        let result = native_totals(&a).unwrap();
        assert_eq!(
            result.total_for(TxType::Disbursement, &"USD".into()),
            Some(small)
        );
        a.transactions.rotate_left(1);
    }
    a.transactions.pop();
    assert!(native_totals(&a).is_err());
}
