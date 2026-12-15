// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_json::*;
const ONE: &str = r#"{"iati_identifier":"A","default_currency":"eur","transactions":[{"type_code":"3","date":"2024-01-01","value":{"amount":"-1.2300","currency":null,"value_date":"2023-12-31"}}]}"#;
#[test]
fn equivalent_paths() {
    let f = r#"<iati-activity default-currency="EUR"><iati-identifier>A</iati-identifier><transaction><transaction-type code="3"/><transaction-date iso-date="2024-01-01"/><value value-date="2023-12-31">-1.2300</value></transaction></iati-activity>"#;
    let a = iati_xml::parse_activity(f).unwrap();
    assert_eq!(
        iati_xml::parse_activities(&format!(
            "<iati-activities version='2.03'>{f}</iati-activities>"
        ))
        .unwrap()[0],
        a
    );
    for (src, s) in [
        (ONE.to_string(), Shape::Object),
        (format!("[{ONE}]"), Shape::Array),
        (format!("{{\"A\":{ONE}}}"), Shape::ByIdentifier),
    ] {
        let js = collect(&src, s).unwrap().remove(0);
        assert_eq!(a, js);
        assert_eq!(
            iati_transform::native_totals(&a).unwrap().groups,
            iati_transform::native_totals(&js).unwrap().groups
        );
        assert_eq!(activity(&financial_json(&js).unwrap()).unwrap(), js);
    }
    let legacy_json = r#"{"iati_identifier":"example","transactions":[]}"#;
    assert!(legacy(legacy_json).is_ok());
    let x = activity(&ONE.replace("\"3\"", "\"X-035\"")).unwrap();
    assert_eq!(x.transactions[0].code_text(), "X-035");
    assert_eq!(activity(&financial_json(&x).unwrap()).unwrap(), x);
}
#[test]
fn invalid_shapes() {
    for bad in [
        r#"{"datasets":[]}"#,
        r#"{"iati_identifier":"x","transaction_value":[1]}"#,
        r#"{"iati_identifier":"A","iati_identifier":"B"}"#,
    ] {
        assert!(activity(bad).is_err())
    }
    for s in [
        "1.0",
        "\"1e-12\"",
        "\"1.123456789123456789123456789123\"",
        "null",
    ] {
        assert!(activity(&ONE.replace("\"-1.2300\"", s)).is_err())
    }
    for s in [
        format!("{{\"B\":{ONE}}}"),
        format!("{{\"A\":{ONE},\"A\":{ONE}}}"),
    ] {
        assert!(collect(&s, Shape::ByIdentifier).is_err())
    }
    let mut n = 0;
    assert!(
        visit(format!("[{ONE},{ONE}").as_bytes(), Shape::Array, |_| {
            n += 1;
            Ok(())
        })
        .is_err()
    );
    assert_eq!(n, 2);
    assert!(
        visit_with(
            format!("{{\"A\":{ONE}}}").as_bytes(),
            Shape::ByIdentifier,
            Limits {
                keys: 0,
                ..Default::default()
            },
            |_| Ok(())
        )
        .is_err()
    );
}

#[test]
fn legacy_preserves_exact_string_money_only() {
    let a = activity(ONE).unwrap();
    let original = serde_json::to_string(&a).unwrap();
    assert_eq!(legacy(&original).unwrap(), a);
    for token in [
        "1.00000000000000000000000000001",
        "\"1.00000000000000000000000000001\"",
        "\"1e2\"",
    ] {
        assert!(
            legacy(&original.replace("\"-1.2300\"", token)).is_err(),
            "{token}"
        );
    }
}

#[test]
fn limits_are_enforced_before_deserializing_the_excess_transaction() {
    let overflow = ONE.replace("]}", ",false]}");
    for (input, shape) in [
        (overflow.clone(), Shape::Object),
        (format!("[{overflow}]"), Shape::Array),
        (format!("{{\"A\":{overflow}}}"), Shape::ByIdentifier),
    ] {
        let err = visit_with(
            input.as_bytes(),
            shape,
            Limits {
                max_transactions: 1,
                ..Default::default()
            },
            |_| panic!("partial activity"),
        )
        .unwrap_err();
        assert!(err.to_string().contains("transaction limit"), "{err}");
    }
    for input in [
        r#"["A","EUR",[]]"#,
        r#"{"iati_identifier":"A","transactions":[["3","2020-01-01",["1","USD",null],null]]}"#,
    ] {
        assert!(activity(input).is_err(), "{input}");
    }
    assert!(
        visit_with(
            format!("{{\"A\":{ONE}}}").as_bytes(),
            Shape::ByIdentifier,
            Limits {
                key_bytes: 0,
                ..Default::default()
            },
            |_| Ok(())
        )
        .is_err()
    );
}

#[test]
fn legacy_01_and_invalid_discriminators() {
    let source = r#"{"iati_identifier":"A","default_currency":"eur","transactions":[{"tx_type":"Disbursement","date":"2024-01-01","value":{"amount":"-1.2300","currency":null,"value_date":"2023-12-31"},"provider_org":null,"receiver_org":null,"currency_hint":null}],"reporting_org":null,"activity_start":null,"activity_end":null}"#;
    let mut a = legacy(source).unwrap();
    assert_eq!(a, activity(ONE).unwrap());
    a.transactions[0].tx_type = iati_types::TxType::Unknown(3);
    assert!(financial_json(&a).is_err());
    assert!(legacy(&serde_json::to_string(&a).unwrap()).is_err());
    a.transactions[0].set_code("3").unwrap();
    a.transactions[0].details.value_offset = Some(841);
    assert!(financial_json(&a).is_err());
}

#[test]
fn no_array_prefix_certifies_a_complete_document() {
    let data = format!("[{ONE},{ONE}]");
    for cut in 0..data.len() {
        assert!(
            visit(&data.as_bytes()[..cut], Shape::Array, |_| Ok(())).is_err(),
            "cut at {cut}"
        );
    }
    assert!(visit(data.as_bytes(), Shape::Array, |_| Ok(())).is_ok());
}
