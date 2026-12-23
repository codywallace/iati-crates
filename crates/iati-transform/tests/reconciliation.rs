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
#[test]
fn groups_report_how_many_transactions_contributed() {
    let mut a = Activity::new("A");
    a.default_currency = Some("USD".into());
    a.transactions = vec![
        item(None, 100),
        item(None, -20),
        item(Some("EUR"), 5),
        item(None, 7),
    ];
    a.transactions[3].tx_type = TxType::Expenditure;
    let (usd, eur): (CurrencyCode, CurrencyCode) = ("USD".into(), "EUR".into());
    let year = Some((2024, 0));
    let query = Totals::new()
        .only(TxType::Disbursement)
        .by_transaction_year();
    let r = query.for_activity(&a).unwrap();
    assert_eq!(r.count_at(year, TxType::Disbursement, &usd), 2);
    assert_eq!(r.count_at(year, TxType::Disbursement, &eur), 1);
    // Out-of-scope rows and other groupings have no tally.
    assert_eq!(r.count_at(year, TxType::Expenditure, &usd), 0);
    assert_eq!(r.count_at(None, TxType::Disbursement, &usd), 0);
    assert_eq!(
        r.year_total(2024, TxType::Disbursement, &usd),
        Some(Decimal::from(80))
    );

    let mut first = query.accumulator().unwrap();
    first.push(&a).unwrap();
    let mut second = query.accumulator().unwrap();
    second.push(&a).unwrap();
    first.merge(second).unwrap();
    let merged = first.finish().unwrap();
    assert_eq!(merged.count_at(year, TxType::Disbursement, &usd), 4);
    assert_eq!(merged.count_at(year, TxType::Disbursement, &eur), 2);

    // An excluded row is reported as an issue and never counted in a group.
    a.default_currency = None;
    let partial = Totals::new().collect_issues().for_activity(&a).unwrap();
    assert_eq!(partial.count_at(None, TxType::Disbursement, &eur), 1);
    let counted: usize = partial.groups.keys().map(|k| partial.count(k)).sum();
    assert_eq!(counted, partial.coverage().identity);
    assert_eq!(partial.coverage().excluded, 3);
}

mod shares {
    use iati_transform::shares::{Basis, Dimension, Division, divide};
    use iati_types::*;

    fn declare(
        dimension: &str,
        code: &str,
        vocabulary: Option<&str>,
        share: Option<&str>,
    ) -> Allocation {
        Allocation {
            dimension: dimension.into(),
            code: code.into(),
            vocabulary: vocabulary.map(Into::into),
            percentage: share.map(|p| p.parse().unwrap()),
        }
    }
    fn country(code: &str, share: Option<&str>) -> Allocation {
        declare("recipient-country", code, None, share)
    }
    fn payment(own: Vec<Allocation>) -> Transaction {
        let day = "2024-04-01".parse().unwrap();
        let mut t = Transaction::new(TxType::Disbursement, day, Money::new(Decimal::from(1)));
        t.details.allocations = own;
        t
    }
    fn recipients(
        activity: Vec<Allocation>,
        own: Vec<Allocation>,
        tolerance: &str,
    ) -> (Basis, Vec<(String, i128)>) {
        let mut a = Activity::new("A");
        a.details.allocations = activity;
        let t = payment(own);
        let division = divide(Dimension::Recipient, &a, &t, tolerance.parse().unwrap());
        let units = division.units(-1_000_000_000_001);
        assert_eq!(units.iter().sum::<i128>(), -1_000_000_000_001);
        assert_eq!(units.len(), division.len());
        assert!(!division.is_empty());
        assert_eq!(
            division.reason.is_some(),
            division.basis == Basis::Unresolved
        );
        assert_eq!(division.parts.is_empty(), !division.basis.attributed());
        let codes = division.parts.iter().map(|p| p.allocation.code.clone());
        (division.basis, codes.zip(units).collect())
    }
    fn parts(items: &[(&str, i128)]) -> Vec<(String, i128)> {
        items.iter().map(|(c, n)| ((*c).to_owned(), *n)).collect()
    }

    #[test]
    fn one_policy_divides_each_transaction_once() {
        let whole = -1_000_000_000_001;
        let split = || vec![country("KE", Some("60")), country("TZ", Some("40"))];
        assert_eq!(recipients(vec![], vec![], "0"), (Basis::Undeclared, vec![]));
        assert_eq!(
            recipients(vec![country("KE", None)], vec![], "0"),
            (Basis::Activity, parts(&[("KE", whole)]))
        );
        assert_eq!(
            recipients(vec![country("KE", Some("100.00"))], vec![], "0"),
            (Basis::Activity, parts(&[("KE", whole)]))
        );
        // The transaction's own recipient replaces the activity split.
        assert_eq!(
            recipients(split(), vec![country("UG", None)], "0"),
            (Basis::Transaction, parts(&[("UG", whole)]))
        );
        // Truncate towards zero, then give the exact remainder to the last part.
        assert_eq!(
            recipients(split(), vec![], "0"),
            (
                Basis::ActivityPercentage,
                parts(&[("KE", -600_000_000_000), ("TZ", -400_000_000_001)])
            )
        );
        // A zero share is not a part. A default-vocabulary region completes the countries.
        let mixed = vec![
            country("KE", Some("25")),
            country("TZ", Some("0")),
            declare("recipient-region", "298", Some("1"), Some("75")),
        ];
        assert_eq!(
            recipients(mixed, vec![], "0"),
            (
                Basis::ActivityPercentage,
                parts(&[("KE", -250_000_000_000), ("298", -750_000_000_001)])
            )
        );
        // Each region vocabulary is a complete alternative. Prefer the default one.
        let alternatives = vec![
            country("KE", Some("50")),
            declare("recipient-region", "A1", Some("99"), Some("50")),
            declare("recipient-region", "298", None, Some("50")),
        ];
        assert_eq!(
            recipients(alternatives, vec![], "0").1,
            parts(&[("KE", -500_000_000_000), ("298", -500_000_000_001)])
        );
        // Only a non-default vocabulary completes the shares here.
        let other = vec![
            country("KE", Some("50")),
            declare("recipient-region", "A1", Some("99"), Some("50")),
            declare("recipient-region", "298", None, Some("40")),
        ];
        assert_eq!(
            recipients(other, vec![], "0").1,
            parts(&[("KE", -500_000_000_000), ("A1", -500_000_000_001)])
        );
        // Never guess. Anything else stays whole with a reason.
        for (activity, own) in [
            (
                vec![country("KE", None)],
                vec![
                    country("UG", None),
                    declare("recipient-region", "298", None, None),
                ],
            ),
            (vec![country("KE", None), country("TZ", None)], vec![]),
            (vec![country("KE", Some("60"))], vec![]),
            (
                vec![country("KE", Some("60")), country("TZ", Some("30"))],
                vec![],
            ),
            (
                vec![country("KE", Some("100")), country("TZ", Some("100"))],
                vec![],
            ),
            (
                vec![country("KE", Some("-1")), country("TZ", Some("101"))],
                vec![],
            ),
        ] {
            assert_eq!(recipients(activity, own, "0"), (Basis::Unresolved, vec![]));
        }
    }

    #[test]
    fn a_tolerance_is_explicit_and_labelled() {
        let thirds = || {
            ["KE", "TZ", "UG"]
                .map(|c| country(c, Some("33.33")))
                .to_vec()
        };
        assert_eq!(recipients(thirds(), vec![], "0").0, Basis::Unresolved);
        assert_eq!(recipients(thirds(), vec![], "0.001").0, Basis::Unresolved);
        for tolerance in ["0.01", "-0.01"] {
            assert_eq!(
                recipients(thirds(), vec![], tolerance),
                (
                    Basis::ActivityNormalised,
                    parts(&[
                        ("KE", -333_333_333_333),
                        ("TZ", -333_333_333_333),
                        ("UG", -333_333_333_335)
                    ])
                )
            );
        }
        assert_eq!(
            recipients(vec![country("KE", Some("99.995"))], vec![], "0.01").0,
            Basis::ActivityNormalised
        );
        // Sixteen decimal places come from binary floating point in real publications.
        let sevenths = vec![
            country("KE", Some("14.2857142857142856")),
            country("TZ", Some("85.7142857142857144")),
        ];
        assert_eq!(
            recipients(sevenths, vec![], "0"),
            (
                Basis::ActivityPercentage,
                parts(&[("KE", -142_857_142_857), ("TZ", -857_142_857_144)])
            )
        );
    }

    #[test]
    fn an_unusable_declaration_is_kept_whole_and_never_applied() {
        let reason = |activity: Vec<Allocation>, own: Vec<Allocation>| {
            let mut a = Activity::new("A");
            a.details.allocations = activity;
            let t = payment(own);
            let division = divide(Dimension::Recipient, &a, &t, Decimal::ZERO);
            assert_eq!(division.basis, Basis::Unresolved);
            assert_eq!(division.units(7), [7]);
            division.reason.unwrap()
        };
        // Dropping the nameless half would hand Kenya the whole payment.
        let half = vec![country("KE", None), country(" ", None)];
        assert_eq!(reason(half, vec![]), "a classification has no code");
        assert_eq!(
            reason(vec![country("", Some("100"))], vec![]),
            "a classification has no code"
        );
        assert_eq!(
            reason(vec![country("KE", Some("100"))], vec![country("", None)]),
            "a classification has no code"
        );
        let over = vec![country("KE", Some("150")), country("TZ", Some("-50"))];
        assert_eq!(reason(over, vec![]), "a percentage lies outside 0 to 100");
    }

    #[test]
    fn sectors_use_one_vocabulary() {
        let sector = |code: &str, vocabulary, share| declare("sector", code, vocabulary, share);
        let mut a = Activity::new("A");
        a.details.allocations = vec![
            sector("11110", None, Some("60")),
            sector("11120", Some("1"), Some("40")),
            sector("X", Some("99"), Some("100")),
            country("KE", None),
        ];
        let plain = payment(vec![]);
        let division = divide(Dimension::Sector, &a, &plain, Decimal::ZERO);
        assert_eq!(division.basis, Basis::ActivityPercentage);
        assert_eq!(
            division.amounts(Decimal::from(100)).unwrap(),
            [Decimal::from(60), Decimal::from(40)]
        );
        let own = payment(vec![
            sector("15110", Some("1"), None),
            sector("Y", Some("99"), None),
        ]);
        let division = divide(Dimension::Sector, &a, &own, Decimal::ZERO);
        assert_eq!(
            (division.basis, division.parts[0].allocation.code.as_str()),
            (Basis::Transaction, "15110")
        );
        let two = payment(vec![
            sector("15110", None, None),
            sector("15111", None, None),
        ]);
        let division = divide(Dimension::Sector, &a, &two, Decimal::ZERO);
        assert_eq!(
            division.reason,
            Some("the transaction declares more than one")
        );
        assert_eq!(
            division.amounts(Decimal::from(9)).unwrap(),
            [Decimal::from(9)]
        );
        assert_eq!(Basis::ALL.map(Basis::as_str).len(), 6);
        assert_eq!(Basis::ActivityPercentage.to_string(), "activity-percentage");
    }

    #[test]
    fn amounts_divide_at_twelve_places_or_fail() {
        let mut a = Activity::new("A");
        a.details.allocations = vec![country("KE", Some("60")), country("TZ", Some("40"))];
        let t = payment(vec![]);
        let division: Division<'_> = divide(Dimension::Recipient, &a, &t, Decimal::ZERO);
        let d = |s: &str| s.parse::<Decimal>().unwrap();
        for amount in [
            "-0.000000000001",
            "0",
            "1",
            "-1.000000000001",
            "350070",
            "0.01",
            "79228162514264337593543950335",
        ] {
            let parts = division.amounts(d(amount));
            if amount.len() > 27 {
                // Beyond 38 digits at twelve places.
                assert!(parts.is_err());
                continue;
            }
            assert_eq!(
                parts.unwrap().iter().sum::<Decimal>(),
                d(amount),
                "{amount}"
            );
        }
        assert!(division.amounts(d("0.0000000000001")).is_err());
        // A whole amount too large for twelve stored places still divides exactly.
        let large = d("99999999999999999999999990");
        let parts = division.amounts(large).unwrap();
        assert_eq!(
            parts,
            [
                d("59999999999999999999999994"),
                d("39999999999999999999999996")
            ]
        );
        for units in [10i128.pow(38) - 1, -(10i128.pow(38) - 1), 7, -7, 0] {
            let parts = division.units(units);
            assert_eq!(parts.iter().sum::<i128>(), units);
            assert!(parts.iter().all(|p| p.signum() * units.signum() >= 0));
        }
    }
}
