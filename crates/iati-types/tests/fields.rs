// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_types::*;
#[test]
fn checked_domains() {
    for code in 1..=13 {
        let t = TxType::from(code);
        assert!(!matches!(t, TxType::Unknown(_)));
        assert_eq!(t.code(), code);
        assert_eq!(t.to_string().parse::<TxType>().unwrap(), t);
    }
    assert_eq!(decimal("-0.000000000001").unwrap().scale(), 12);
    assert_eq!(civil("2020-02-29+14:00").unwrap().1, Some(840));
    for invalid in ["", "AAA", "DOLLARS", "$", "US1"] {
        assert!(invalid.parse::<CurrencyCode>().is_err())
    }
    assert_eq!("ngn".parse::<CurrencyCode>().unwrap().as_str(), "NGN");
}
#[cfg(feature = "serde")]
#[test]
fn serde_checked() {
    assert_eq!(
        serde_json::from_str::<CurrencyCode>(r#""gbp""#)
            .unwrap()
            .as_str(),
        "GBP"
    );
    assert!(serde_json::from_str::<CurrencyCode>(r#""ABC""#).is_err());
}

#[test]
fn noncanonical_tokens_do_not_become_disbursements() {
    let mut t = Transaction::new(
        TxType::IncomingFunds,
        civil("2020-01-01").unwrap().0,
        Money::new(Decimal::ONE),
    );
    for raw in ["03", "+3", "3 ", "-3", "65536", "3.0", "x"] {
        assert!(raw.parse::<TxType>().is_err());
        t.set_code(raw).unwrap();
        assert!(matches!(t.tx_type, TxType::Unknown(_)));
        assert_eq!(t.code_text(), raw);
    }
    t.set_code("3").unwrap();
    assert_eq!(t.tx_type, TxType::Disbursement);
    assert_eq!(t.code_text(), "3");
}
