// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "fx")]
use iati_fx::*;
use iati_transform::*;
use iati_types::*;
fn obs(c: &str, y: i32, m: u32, q: &str) -> Observation {
    Observation {
        series: c.into(),
        period: YearMonth::new(y, m).unwrap(),
        currency: c.into(),
        rate: q.into(),
        direction: Direction::UnitsPerUsd,
    }
}
fn snapshot(v: Vec<Observation>) -> Snapshot {
    Snapshot::new("sample", "r1", "v1", v).unwrap()
}
fn tx(v: i64, c: &str, d: &str) -> Transaction {
    let mut m = Money::new(Decimal::from(v));
    m.currency = Some(c.into());
    m.value_date = Some(d.parse().unwrap());
    Transaction::new(TxType::Disbursement, "2024-01-01".parse().unwrap(), m)
}
#[test]
fn missing_quote_and_repairs() {
    let mut a = Activity::new("A");
    let mut expense = tx(333, "DKK", "2024-01-01");
    expense.tx_type = TxType::Expenditure;
    a.transactions = vec![
        tx(80, "GBP", "2023-12-31"),
        tx(-9, "EUR", "2024-01-01"),
        expense,
    ];
    let usd = "USD".into();
    let gbp = obs("GBP", 2023, 12, "0.80");
    let rates = snapshot(vec![gbp.clone(), obs("EUR", 2024, 1, "0.90")]);
    let t = disbursements_in(&a, &usd, &rates).unwrap();
    assert_eq!(t.text(2).unwrap(), "90.00");
    let bad = snapshot(vec![gbp]);
    assert!(disbursements_in(&a, &usd, &bad).is_err());
    let r = Totals::new()
        .only(TxType::Disbursement)
        .in_currency(&usd, &bad)
        .by_transaction_year()
        .collect_issues()
        .for_activity(&a)
        .unwrap();
    assert_eq!(r.coverage().excluded, 1);
    assert_eq!(r.coverage().out_of_scope, 1);
    assert_eq!(r.uncovered[&Some("EUR".into())], Decimal::from(-9));
    assert_eq!(r.rows().next().unwrap().period, Some((2024, 0)));
    assert!(r.rows().next().unwrap().amount.starts_with("100."));
    assert!(r.require_complete().is_err());
    a.transactions[1].value.value_date = None;
    assert!(disbursements_in(&a, &usd, &rates).is_err());
    let r = Totals::new()
        .only(TxType::Disbursement)
        .in_currency(&usd, &rates)
        .policy(Policy::AllowTransactionDate)
        .for_activity(&a)
        .unwrap();
    assert_eq!(r.repaired_rows, vec![2]);
}
#[test]
fn exact_reference_grid() {
    let rates = snapshot(vec![obs("DKK", 2024, 2, "7"), obs("EUR", 2024, 2, "0.9")]);
    let eur = "EUR".into();
    for n in -700i64..=700 {
        let t = tx(n, "DKK", "2024-02-29");
        let v = rates.value(&t, None, &eur, Policy::ValueDate).unwrap();
        // Independent integer cents oracle, denominator seven has no half ties.
        assert_eq!(
            v.units.rounded(2).unwrap(),
            Decimal::new((n.abs() * 90 + 3) / 7 * n.signum(), 2)
        );
    }
}
#[test]
fn direction_zero_and_ties() {
    let mut gbp = obs("GBP", 2024, 2, "1.25");
    gbp.direction = Direction::UsdPerUnit;
    let rates = snapshot(vec![gbp]);
    for (v, s, t, answer) in [
        (1, "GBP", "USD", "1.25"),
        (1, "USD", "GBP", "0.80"),
        (-10, "USD", "USD", "-10.00"),
    ] {
        let a = tx(v, s, "2024-02-29");
        assert_eq!(
            rates
                .value(&a, None, &t.into(), Policy::ValueDate)
                .unwrap()
                .units
                .text(2)
                .unwrap(),
            answer
        );
    }
    for (v, ans) in [(2, "2"), (6, "8"), (-2, "-2"), (-6, "-8")] {
        assert_eq!(
            rates
                .value(
                    &tx(v, "GBP", "2024-02-29"),
                    None,
                    &"USD".into(),
                    Policy::ValueDate
                )
                .unwrap()
                .units
                .text(0)
                .unwrap(),
            ans
        );
    }
    for rate in ["0", "-2", "3e5"] {
        assert!(Snapshot::new("f", "r", "m", [obs("GBP", 2024, 1, rate)]).is_err());
    }
    let mut table = FxTable::default();
    table.ncu_per_usd.insert(
        ("GBP".into(), YearMonth::new(2024, 1).unwrap()),
        Decimal::ZERO,
    );
    assert!(
        table
            .get_rate(&"GBP".into(), &"USD".into(), "2024-01-02".parse().unwrap())
            .is_err()
    );
}

#[test]
fn valuation_month_is_independent_of_cash_flow_period() {
    let rates = snapshot(vec![obs("GBP", 2025, 1, "0.8")]);
    let usd = "USD".into();
    let mut a = Activity::new("A");
    let mut t = tx(80, "GBP", "2025-01-01");
    t.date = "2024-12-31".parse().unwrap();
    a.transactions.push(t);
    let base = || Totals::new().in_currency(&usd, &rates);
    for (builder, period) in [
        (base().by_transaction_year(), (2024, 0)),
        (base().by_quarter(), (2024, 4)),
        (base().by_month(), (2024, 12)),
        (base().by_fiscal_year(4).unwrap(), (2024, 0)),
    ] {
        let report = builder.for_activity(&a).unwrap();
        let row = report.rows().next().unwrap();
        assert_eq!(row.period, Some(period));
        assert!(row.amount.starts_with("100."));
    }
    a.transactions[0].date = "2025-01-01".parse().unwrap();
    let report = base().by_fiscal_year(4).unwrap().for_activity(&a).unwrap();
    assert_eq!(report.rows().next().unwrap().period, Some((2024, 0)));
    assert!(base().by_fiscal_year(13).is_err());
}

#[test]
fn partitions_reconcile_including_repairs_exclusions_and_negative_flows() {
    let rates = snapshot(vec![obs("GBP", 2024, 1, "0.8")]);
    let target = "USD".into();
    let query = Totals::new()
        .only(TxType::Disbursement)
        .in_currency(&target, &rates)
        .policy(Policy::AllowTransactionDate)
        .issue_limit(2);
    let activities: Vec<_> = (0..16)
        .map(|n| {
            let mut a = Activity::new(format!("A{n}"));
            let mut repair = tx(n - 9, "GBP", "2024-01-01");
            repair.value.value_date = None;
            let mut unknown = tx(3, "USD", "2024-01-01");
            unknown.set_code("X-3").unwrap();
            a.transactions = vec![
                tx(n, "USD", "2024-01-01"),
                tx(-n, "EUR", "2024-01-02"),
                repair,
                unknown,
            ];
            a
        })
        .collect();
    let expected = query.for_activities(&activities).unwrap();
    assert_eq!(expected.coverage().seen, 64);
    assert_eq!(expected.coverage().repaired, 16);
    assert_eq!(expected.counts["UnknownType"], 16);
    assert_eq!(expected.uncovered[&Some("EUR".into())], Decimal::from(-120));
    assert_eq!(expected.issues[0].activity, "A0");
    assert!(matches!(
        expected.amount_at(None, TxType::Disbursement, &target),
        Some(Amount::Converted(_))
    ));
    for step in 1..=activities.len() {
        let mut result = query.accumulator().unwrap();
        for chunk in activities.chunks(step) {
            let mut part = query.accumulator().unwrap();
            for activity in chunk {
                part.push(activity).unwrap();
            }
            result.merge(part).unwrap();
        }
        let actual = result.finish().unwrap();
        assert_eq!(expected.groups, actual.groups);
        assert_eq!(expected.uncovered, actual.uncovered);
        assert_eq!(expected.counts, actual.counts);
        assert_eq!(expected.coverage(), actual.coverage());
        assert_eq!(expected.repaired_rows, actual.repaired_rows);
        assert_eq!(actual.issues.len(), 2);
    }
    let reversed = query.for_activities(activities.iter().rev()).unwrap();
    assert_eq!(expected.groups, reversed.groups);
    assert_eq!(expected.counts, reversed.counts);
    let mut invalid = query.accumulator().unwrap();
    let different = Totals::new().in_currency(&target, &rates);
    assert!(invalid.merge(different.accumulator().unwrap()).is_err());
    assert!(invalid.finish().is_err());
    let mut strict = different.accumulator().unwrap();
    assert!(strict.push(&activities[0]).is_err());
    assert!(strict.finish().is_err());
}

#[test]
fn independent_integer_oracle_at_working_precision_and_large_values() {
    // For an amount in 10^-28 units and integer units-per-USD legs,
    // integer division and a remainder comparison suffice at working scale.
    let eur = "EUR".into();
    for divisor in [2i64, 4, 5, 9, 23, 177] {
        let rates = snapshot(vec![
            obs("GBP", 2024, 2, &divisor.to_string()),
            obs("EUR", 2024, 2, "7"),
        ]);
        for n in -250i64..=250 {
            let mut t = tx(0, "GBP", "2024-02-29");
            t.value.amount = Decimal::new(n, 28);
            let x = n.abs() * 7;
            let (q, r) = (x / divisor, x % divisor);
            let rounded = q + i64::from(2 * r > divisor || (2 * r == divisor && q % 2 == 1));
            let result = rates.value(&t, None, &eur, Policy::ValueDate).unwrap();
            assert_eq!(
                result.units.rounded(28).unwrap(),
                Decimal::new(n.signum() * rounded, 28)
            );
        }
    }
    let rates = snapshot(vec![obs("GBP", 2024, 2, "0.0000000000000000000000000001")]);
    let mut t = tx(0, "GBP", "2024-02-29");
    t.value.amount = Decimal::MAX;
    let usd = "USD".into();
    let big = rates
        .value(&t, None, &usd, Policy::ValueDate)
        .unwrap()
        .units;
    assert_eq!(
        big.text(0).unwrap(),
        format!("{}{}", Decimal::MAX, "0".repeat(28))
    );
    assert!(big.rounded(0).is_err());
    let gbp = "GBP".into();
    assert_eq!(
        rates
            .value(&t, None, &gbp, Policy::ValueDate)
            .unwrap()
            .units
            .rounded(28)
            .unwrap(),
        Decimal::MAX
    );
}
