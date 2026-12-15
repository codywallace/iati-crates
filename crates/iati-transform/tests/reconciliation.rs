// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_transform::*;
use iati_types::*;
fn item(c: Option<&str>, n: i64) -> Transaction {
    let mut m = Money::new(Decimal::from(n));
    let d = "2024-04-01".parse().unwrap();
    m.value_date = Some(d);
    m.currency = c.map(Into::into);
    Transaction::new(TxType::Disbursement, d, m)
}
#[test]
fn rows_reconcile() {
    let mut a = Activity::new("A");
    a.transactions = vec![
        item(None, 2),
        item(Some(""), 3),
        item(Some("EUR"), -2),
        item(None, 8).with_currency_hint("GBP".into()),
        item(Some("EUR"), 2),
        item(Some("GBP"), 0),
    ];
    a.transactions[5].set_code("x-unknown").unwrap();
    let r = Totals::new().issue_limit(1).for_activity(&a).unwrap();
    let c = r.coverage();
    assert_eq!(
        (c.seen, c.selected, c.unclassifiable, c.identity, c.excluded),
        (6, 5, 1, 2, 3)
    );
    assert_eq!(r.issues.len(), 1);
    assert_eq!(r.counts["MissingCurrency"], 2);
    assert_eq!(r.counts["InvalidCurrency"], 1);
    assert_eq!(
        r.total_for(TxType::Disbursement, &"EUR".into()),
        Some(Decimal::ZERO)
    );
    assert!(r.require_complete().is_err());
    a.default_currency = Some("USD".into());
    a.transactions.remove(5);
    a.transactions.remove(1);
    let r = Totals::new()
        .by_transaction_year()
        .for_activity(&a)
        .unwrap();
    assert_eq!(
        r.year_total(2024, TxType::Disbursement, &"USD".into()),
        Some(Decimal::from(10))
    );
    let s = Totals::new()
        .only(TxType::Expenditure)
        .for_activity(&a)
        .unwrap();
    assert!(s.groups.is_empty());
    assert!(s.coverage().complete());
    assert_eq!(s.coverage().out_of_scope, 4);
}
#[cfg(feature = "serde")]
#[test]
fn unknown_codes_are_rows_not_json_object_keys() {
    let x = TotalRow {
        type_code: "99".into(),
        amount: "1.0000".into(),
        currency: "GBP".into(),
        period: None,
    };
    let y: TotalRow = serde_json::from_slice(&serde_json::to_vec(&x).unwrap()).unwrap();
    assert_eq!(x, y);
}
