// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! White space around published codes: visible, counted and read by an explicit
//! policy. Expected sums are written out by hand from the fixture.
use iati_transform::shares::{Basis, Dimension, Rules, divide};
use iati_transform::{Codes, Totals, TransformError};
use iati_types::*;

fn item(code: &str, amount: i64) -> Transaction {
    let day: NaiveDate = "2020-03-04".parse().unwrap();
    let mut money = Money::new(Decimal::from(amount));
    money.value_date = Some(day);
    let mut t = Transaction::new(TxType::Unknown(0), day, money);
    t.set_code(code).unwrap();
    t
}

/// 100 as a clean disbursement. 40 and a refund of 15 as `"3 "`. 7 as `" 4"`.
/// 1 under a code that is no type however it is read.
fn activity() -> Activity {
    let mut a = Activity::new("XM-DEMO-1");
    a.default_currency = Some("USD".into());
    a.transactions = vec![
        item("3", 100),
        item("3 ", 40),
        item("3 ", -15),
        item(" 4", 7),
        item("X ", 1),
    ];
    a
}

#[test]
fn as_published_keeps_padded_codes_apart_and_counts_them() {
    let a = activity();
    let usd: CurrencyCode = "USD".into();
    let report = Totals::new().collect_issues().for_activity(&a).unwrap();
    assert_eq!(report.padded_codes, 4);
    let c = report.coverage();
    assert_eq!((c.seen, c.selected, c.unclassifiable), (5, 1, 4));
    assert_eq!(
        report.total_for(TxType::Disbursement, &usd),
        Some(Decimal::from(100))
    );
    assert_eq!(report.total_for(TxType::Expenditure, &usd), None);
    // 40 - 15 + 7 + 1 is in no group and is reported as uncovered.
    assert_eq!(report.uncovered[&Some(usd)], Decimal::from(33));
    assert_eq!(report.counts["UnknownType"], 4);
    assert!(report.require_complete().is_err());

    // Without issue collection the first such row stops the report, and the
    // message shows where the published code ends.
    let error = Totals::new().for_activity(&a).unwrap_err();
    assert!(matches!(error, TransformError::Row { ordinal: 2, .. }));
    assert_eq!(
        error.to_string(),
        "XM-DEMO-1, transaction 2: unknown code \"3 \""
    );
    // The default is the published reading.
    let explicit = Totals::new()
        .codes(Codes::AsPublished)
        .collect_issues()
        .for_activity(&a)
        .unwrap();
    assert_eq!(explicit.coverage(), c);
}

#[test]
fn trimmed_joins_them_to_the_code_they_resemble() {
    let a = activity();
    let usd: CurrencyCode = "USD".into();
    let report = Totals::new()
        .codes(Codes::Trimmed)
        .collect_issues()
        .for_activity(&a)
        .unwrap();
    // The same blemishes are counted whichever way they are read.
    assert_eq!(report.padded_codes, 4);
    let c = report.coverage();
    assert_eq!((c.seen, c.selected, c.unclassifiable), (5, 4, 1));
    // 100 + 40 - 15.
    assert_eq!(
        report.total_for(TxType::Disbursement, &usd),
        Some(Decimal::from(125))
    );
    assert_eq!(report.count_at(None, TxType::Disbursement, &usd), 3);
    assert_eq!(
        report.total_for(TxType::Expenditure, &usd),
        Some(Decimal::from(7))
    );
    // Only the code that is no type stays out.
    assert_eq!(report.uncovered[&Some(usd.clone())], Decimal::ONE);
    assert_eq!(report.counts["UnknownType"], 1);

    // The policy moved exactly the padded rows: 40 - 15 into disbursements.
    let published = Totals::new().collect_issues().for_activity(&a).unwrap();
    let moved = report.total_for(TxType::Disbursement, &usd).unwrap()
        - published.total_for(TxType::Disbursement, &usd).unwrap();
    assert_eq!(moved, Decimal::from(25));

    // A type filter selects by the trimmed reading too.
    let only = Totals::new()
        .codes(Codes::Trimmed)
        .only(TxType::Disbursement)
        .collect_issues()
        .for_activity(&a)
        .unwrap();
    let c = only.coverage();
    assert_eq!((c.selected, c.out_of_scope, c.unclassifiable), (3, 1, 1));

    let error = Totals::new()
        .codes(Codes::Trimmed)
        .for_activity(&a)
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "XM-DEMO-1, transaction 5: unknown code \"X \""
    );
}

#[test]
fn partitions_merge_only_under_one_policy() {
    let a = activity();
    let trimmed = Totals::new().codes(Codes::Trimmed).collect_issues();
    let mut left = trimmed.accumulator().unwrap();
    left.push(&a).unwrap();
    let mut right = trimmed.accumulator().unwrap();
    right.push(&a).unwrap();
    left.merge(right).unwrap();
    let report = left.finish().unwrap();
    assert_eq!(report.padded_codes, 8);
    assert_eq!(
        report.total_for(TxType::Disbursement, &"USD".into()),
        Some(Decimal::from(250))
    );

    let published = Totals::new().collect_issues();
    let mut one = trimmed.accumulator().unwrap();
    one.push(&a).unwrap();
    let mut other = published.accumulator().unwrap();
    other.push(&a).unwrap();
    assert!(matches!(
        one.merge(other),
        Err(TransformError::InvalidGroup)
    ));
}

fn sector(code: &str, vocabulary: Option<&str>, percentage: i64) -> Allocation {
    Allocation {
        dimension: "sector".into(),
        code: code.into(),
        vocabulary: vocabulary.map(Into::into),
        percentage: Some(percentage.into()),
    }
}

#[test]
fn a_padded_vocabulary_is_another_list_unless_trimmed() {
    let mut a = Activity::new("XM-DEMO-2");
    a.details.allocations = vec![sector("111", Some("1"), 60), sector("112", Some("1 "), 40)];
    let t = item("3", 1000);

    // As published the two declarations are in different lists. Neither list
    // adds up to 100, so nothing is guessed.
    let published = divide(Dimension::Sector, &a, &t, Decimal::ZERO);
    assert_eq!(published.basis, Basis::Unresolved);
    assert_eq!(
        published.reason,
        Some("a single classification is not 100 per cent")
    );
    assert_eq!(
        published.amounts(Decimal::from(1000)).unwrap(),
        [Decimal::from(1000)]
    );

    // Trimmed they are one list that totals 100.
    let rules = Rules {
        tolerance: Decimal::ZERO,
        codes: Codes::Trimmed,
    };
    let trimmed = rules.divide(Dimension::Sector, &a, &t);
    assert_eq!(trimmed.basis, Basis::ActivityPercentage);
    assert_eq!(
        trimmed.amounts(Decimal::from(1000)).unwrap(),
        [Decimal::from(600), Decimal::from(400)]
    );
    // The parts still point at the declarations exactly as published.
    assert_eq!(
        trimmed.parts[1].allocation.vocabulary.as_deref(),
        Some("1 ")
    );

    // The default rules are the published reading.
    assert_eq!(
        Rules::default().divide(Dimension::Sector, &a, &t),
        published
    );
}
