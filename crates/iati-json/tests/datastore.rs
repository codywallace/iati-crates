// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_json::datastore::projected;

#[test]
fn keep_associations() {
    let s = r#"{"iati-activity":[{"iati-identifier":[{"text()":"A"}],"@default-currency":"EUR","transaction":[{"transaction-type":[{"@code":"3"}],"transaction-date":[{"@iso-date":"2024-01-01"}],"value":[{"text()":"12.00","@value-date":"2023-12-31"}]}]}]}"#;
    let a = projected(s).unwrap().remove(0);
    assert_eq!(a.transactions[0].value.amount.to_string(), "12.00");
    assert_eq!(
        a.transactions[0].value.value_date.unwrap().to_string(),
        "2023-12-31"
    );
    assert!(projected(&s.replace(r#"{"@code":"3"}"#, r#"{"@code":"3"},{"@code":"4"}"#)).is_err());
    assert!(projected(r#"{"response":{"docs":[{"transaction_value":[4,12]}]}}"#).is_err());
}

#[test]
fn flattened_or_hybrid_input_cannot_become_a_zero_flow_activity() {
    for s in [
        r#"{"iati-activity":[{"iati-identifier":[{"text()":"A"}],"transaction_value":[1]}]}"#,
        r#"{"datasets":[],"iati-activity":[{"iati-identifier":[{"text()":"A"}]}]}"#,
    ] {
        assert!(projected(s).is_err(), "{s}");
    }
}

#[test]
fn named_objects_only_at_every_depth() {
    let doc = r#"{"iati-activity":[{"iati-identifier":[{"text()":"A"}],"transaction":[{"transaction-type":[{"@code":"3"}],"transaction-date":[{"@iso-date":"2021-01-01"}],"value":[{"text()":"100","@currency":"GBP","@value-date":"2020-01-01"}]}]}]}"#;
    for (needle, positional) in [
        (r#"{"text()":"A"}"#, r#"["A"]"#),
        (r#"{"@code":"3"}"#, r#"["3"]"#),
        (r#"{"@iso-date":"2021-01-01"}"#, r#"["2021-01-01"]"#),
        (
            r#"{"text()":"100","@currency":"GBP","@value-date":"2020-01-01"}"#,
            r#"["GBP","2019-12-31","200"]"#,
        ),
    ] {
        for replacement in [
            positional.to_owned(),
            String::new(),
            format!("{needle},{needle}"),
            "{}".into(),
            format!("{{{},{}", &needle[1..needle.len() - 1], &needle[1..]),
        ] {
            assert!(
                projected(&doc.replace(needle, &replacement)).is_err(),
                "{replacement}"
            );
        }
        assert!(
            projected(&doc.replace(
                needle,
                &format!(r#"{{"transaction_value":[999],{}"#, &needle[1..])
            ))
            .is_err()
        );
    }
    assert!(
        projected(&doc.replace(r#""value":"#, r#""transaction_value":[999],"value":"#)).is_err()
    );
    let extra = doc
        .replace(r#""value":"#, r#""description":[{}],"value":"#)
        .replace(
            r#""text()":"100","@currency":"GBP""#,
            r#""@currency":"GBP","text()":"100""#,
        );
    assert_eq!(
        projected(&extra).unwrap()[0].transactions[0]
            .value
            .amount
            .to_string(),
        "100"
    );
}
