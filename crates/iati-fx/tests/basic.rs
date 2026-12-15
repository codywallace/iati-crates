// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use chrono::NaiveDate;
use iati_fx::{FxProvider, FxTable};
use iati_types::CurrencyCode;
use rust_decimal::Decimal;

#[test]
fn test_cross_rate() {
    let mut table = FxTable::new();

    // For March 2024:
    // 1 USD = 7.0 DKK
    // 1 USD = 0.9 EUR

    let ym = iati_fx::YearMonth {
        year: 2024,
        month: 3,
    };

    table
        .ncu_per_usd
        .insert((CurrencyCode::from("DKK"), ym), Decimal::new(70, 1)); // 7.0
    table
        .ncu_per_usd
        .insert((CurrencyCode::from("EUR"), ym), Decimal::new(9, 1)); // 0.9

    let date = NaiveDate::from_ymd_opt(2024, 3, 15).unwrap();

    let rate = table
        .get_rate(&CurrencyCode::from("DKK"), &CurrencyCode::from("EUR"), date)
        .unwrap();

    // expected rate: 0.9 / 7.0 = 0.12857142857
    assert_eq!(rate.round_dp(10), Decimal::new(1_285_714_286, 10));
}

#[test]
fn table_values_before_rounding_and_explicit_date_agreement() {
    use iati_fx::{FxError, YearMonth, convert_money};
    use iati_types::Money;
    let date = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
    let mut table = FxTable::new();
    let usd = CurrencyCode::from("USD");
    let dkk = CurrencyCode::from("DKK");
    let period = YearMonth::from_date(date);
    table
        .ncu_per_usd
        .insert((dkk.clone(), period), Decimal::from(7));
    let mut money = Money {
        currency: Some(dkk.clone()),
        amount: Decimal::from(70),
        value_date: Some(date),
    };
    assert_eq!(
        convert_money(&money, None, &usd, None, &table)
            .unwrap()
            .amount,
        Decimal::TEN
    );
    assert_eq!(
        convert_money(&money, None, &dkk, None, &table).unwrap(),
        money
    );
    assert!(matches!(
        convert_money(&money, None, &usd, date.succ_opt(), &table),
        Err(FxError::Conflict)
    ));
    money.amount = Decimal::new(1, 28);
    assert!(matches!(
        convert_money(&money, None, &usd, None, &table),
        Err(FxError::Arithmetic)
    ));
    money.amount = Decimal::MAX;
    assert!(convert_money(&money, None, &dkk, None, &table).is_ok());
    money.currency = Some(usd);
    assert!(matches!(
        convert_money(&money, None, &dkk, None, &table),
        Err(FxError::Arithmetic)
    ));
}

#[test]
fn checked_insert_does_not_overwrite_a_quote() {
    use iati_fx::{FxError, YearMonth};
    let period = YearMonth::new(2024, 1).unwrap();
    let mut table = FxTable::new();
    for (currency, rate) in [("DKK", 0), ("GBP", -1), ("XYZ", 2), ("USD", 2)] {
        assert!(table.insert(currency.into(), period, rate.into()).is_err());
    }
    assert!(
        table
            .insert(
                "DKK".into(),
                YearMonth {
                    year: 2024,
                    month: 0
                },
                7.into()
            )
            .is_err()
    );
    table.insert("DKK".into(), period, 7.into()).unwrap();
    assert!(matches!(
        table.insert("DKK".into(), period, 2.into()),
        Err(FxError::Conflict)
    ));
    assert_eq!(table.ncu_per_usd[&("DKK".into(), period)], Decimal::from(7));
}
