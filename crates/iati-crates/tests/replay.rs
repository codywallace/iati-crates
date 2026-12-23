// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(all(feature = "xml", feature = "fx", feature = "transform"))]
use iati_crates::{
    TxType,
    fx::{Policy, Snapshot},
    transform::Totals,
    xml,
};
use sha2::{Digest, Sha256};
#[test]
fn canonical_replay_and_no_network() {
    let rates = Snapshot::read(&include_bytes!("data/rates.json")[..]).unwrap();
    let usd = "USD".parse().unwrap();
    let id = rates.valuation_id(&usd, Policy::ValueDate);
    assert_ne!(rates.valuation_id(&usd, Policy::AllowTransactionDate), id);
    let replayed = Snapshot::read(rates.to_bytes().unwrap().as_slice()).unwrap();
    assert_eq!(replayed.digest(), rates.digest());
    let query = |rates| {
        Totals::new()
            .only(TxType::Disbursement)
            .in_currency(&usd, rates)
            .by_transaction_year()
    };
    let mut a = xml::parse_activities(include_str!("data/wwf.xml"))
        .unwrap()
        .remove(0);
    let digest = |r: iati_crates::transform::Report| {
        assert_eq!(r.valuation_id.as_deref(), Some(id.as_str()));
        let mut h = Sha256::new();
        h.update(&id);
        for row in r.rows() {
            h.update(format!(
                "|{:?}|{}|{}|{}",
                row.period, row.type_code, row.currency, row.amount
            ));
        }
        format!("{:x}", h.finalize())
    };
    let expected = digest(query(&rates).for_activity(&a).unwrap());
    assert_eq!(expected, digest(query(&replayed).for_activity(&a).unwrap()));
    // Includes the valuation policy and toolkit version. Review when releasing.
    // 0.3.0 changed only the version inside the identity. The priced row is the
    // one 0.2.0 produced, and the earlier digest is reproduced from it below.
    assert_eq!(
        expected,
        "f8f799680eecbf3f6d01d44496ea3b2582f89f3bbd052deb9aad98217b4bb177"
    );
    let earlier = format!(
        "{:x}",
        Sha256::digest(format!(
            "iati-fx/0.2.0/monthly-average/half-even-28/{}/USD/value-date",
            rates.digest()
        ))
    );
    let mut h = Sha256::new();
    h.update(&earlier);
    for row in query(&rates).for_activity(&a).unwrap().rows() {
        h.update(format!(
            "|{:?}|{}|{}|{}",
            row.period, row.type_code, row.currency, row.amount
        ));
    }
    assert_eq!(
        format!("{:x}", h.finalize()),
        "f1f67a146e57f801c443a0d27c46273852923111031f491f6cb5f985eab6b9c3"
    );
    a.transactions.reverse();
    assert_eq!(expected, digest(query(&replayed).for_activity(&a).unwrap()));
    let t = a.transactions[0].clone();
    a.transactions = vec![t; 1000];
    assert_eq!(
        query(&replayed)
            .for_activity(&a)
            .unwrap()
            .coverage()
            .converted,
        1000
    );
}

#[test]
fn missing_january_quote_reconciles_exactly_one_wwf_transaction() {
    use iati_crates::Decimal;
    let source = include_str!("data/rates.json");
    // Drop the first CNY observation before loading the immutable snapshot.
    let first = source
        .find(r#"{"currency":"CNY","period":{"year":2016,"month":1}"#)
        .unwrap();
    let next = source
        .find(r#"{"currency":"CNY","period":{"year":2016,"month":2}"#)
        .unwrap();
    let incomplete = format!("{}{}", &source[..first], &source[next..]);
    let rates = Snapshot::read(incomplete.as_bytes()).unwrap();
    assert_eq!(rates.len(), 188);
    let usd = "USD".parse().unwrap();
    let query = || {
        Totals::new()
            .only(TxType::Disbursement)
            .in_currency(&usd, &rates)
    };
    let mut a = xml::parse_activities(include_str!("data/wwf.xml"))
        .unwrap()
        .remove(0);
    let check = |a: &iati_crates::Activity| {
        assert!(query().for_activity(a).is_err());
        let report = query().collect_issues().for_activity(a).unwrap();
        assert_eq!(report.coverage().selected, 3);
        assert_eq!(report.coverage().converted, 2);
        assert_eq!(report.coverage().excluded, 1);
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].amount, Decimal::from(350_000));
        assert_eq!(
            report.uncovered[&Some("CNY".into())],
            Decimal::from(350_000)
        );
        let result = (report.rows().next().unwrap().amount, report.counts.clone());
        assert!(report.require_complete().is_err());
        result
    };
    let before = check(&a);
    a.transactions.reverse();
    assert_eq!(before, check(&a));
}
