// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "json")]
use iati_schema::{Limits, Version, json::*, parse, parse_fragment};
#[test]
fn all_fields_and_containers() {
    let l = Limits::default();
    for bytes in [
        &include_bytes!("data/v203-iati-activities.xml")[..],
        include_bytes!("data/v203-iati-organisations.xml"),
        #[cfg(feature = "legacy")]
        include_bytes!("data/v202-iati-activities.xml"),
        #[cfg(feature = "legacy")]
        include_bytes!("data/v201-iati-organisations.xml"),
        #[cfg(feature = "legacy")]
        include_bytes!("data/v201-iati-activities.xml"),
        #[cfg(feature = "legacy")]
        include_bytes!("data/v202-iati-organisations.xml"),
    ] {
        let n = parse(bytes, l).unwrap();
        let raw = encode(&n).unwrap();
        let out = decode(&raw, l).unwrap();
        assert_eq!(encode(&out).unwrap(), raw);
        let child = n.children().find(|n| n.rule().is_some()).unwrap();
        let a = encode_array(&[n.clone(), child.clone()]).unwrap();
        assert_eq!(encode_array(&decode_array(&a, l).unwrap()).unwrap(), a);
        let m = encode_map([("A", &n), ("B", child)]).unwrap();
        assert_eq!(encode(&decode_map(&m, l).unwrap()["A"]).unwrap(), raw);
        assert!(encode_map([("A", &n), ("A", &n)]).is_err());
        assert!(decode_map(&format!(r#"{{"A":{raw},"A":{raw}}}"#), l).is_err());
        assert!(decode(&raw.replacen("xmlns:ext", "xmlns:xml", 1), l).is_err());
        assert!(decode(&raw, Limits { nodes: 2, ..l }).is_err());
    }
}
#[test]
fn rejects_ambiguous_or_invalid() {
    let l = Limits::default();
    for x in [
        r#"{"iati-activity":[],"iati-activity":[]}"#,
        r#"{"iati-activity":[{"transaction_value":[1]}]}"#,
        r#"{"iati-activity":[{}]}"#,
        r#"{"@version":"2.02","iati-activity":[{}]}"#,
    ] {
        assert!(datastore(x, Version::V203, l).is_err());
    }
    let n=parse_fragment(&br#"<transaction><transaction-type code="3"/><transaction-date iso-date="2024-03-02"/><value value-date="2024-02-28">-0.01000</value></transaction>"#[..],Version::V203,l).unwrap();
    let raw = encode(&n).unwrap();
    for bad in [
        raw.replace("-0.01000", "1e-2"),
        raw.replace("2024-02-28", "2024-02-31"),
        raw.replace("transaction-type", "tx"),
        raw.replace("\"qualified\":", "\"qualified\":\"wrong\",\"qualified\":"),
        raw.replace("\"-0.01000\"", "-0.01000"),
        raw.replace("\"namespace\":null", "\"namespace\":\"urn:bad\""),
    ] {
        assert!(decode(&bad, l).is_err());
    }
}
#[test]
fn bounded_stream_and_rejected_tail() {
    let n = parse(
        &include_bytes!("data/v203-iati-organisations.xml")[..],
        Default::default(),
    )
    .unwrap();
    let encoded = encode(&n).unwrap();
    let array = format!("[{encoded},{encoded}]");
    let l = Limits {
        record_bytes: encoded.len() as u64,
        ..Default::default()
    };
    assert_eq!(visit_array(&array, l, |_| Ok(())).unwrap(), 2);
    let mut seen = 0;
    assert!(
        visit_array(&format!("[{encoded},"), l, |_| {
            seen += 1;
            Ok(())
        })
        .is_err()
    );
    assert_eq!(seen, 1);
    assert!(
        visit_array(
            &array,
            Limits {
                record_bytes: l.record_bytes - 1,
                ..l
            },
            |_| Ok(())
        )
        .is_err()
    );
    assert!(visit_array(&(array + "{}"), l, |_| Ok(())).is_err());
}

#[test]
fn malformed_json_is_bounded_before_tree_construction() {
    let limits = Limits {
        decoded_bytes: 4096,
        ..Default::default()
    };
    let objects = format!("[{}null]", r#"{"x":""},"#.repeat(1000));
    let err = decode_array(&objects, limits).unwrap_err();
    assert!(err.message.contains("allocation limit"));
    let nulls = format!("[{}null]", "null,".repeat(1000));
    assert!(
        decode_array(&nulls, limits)
            .unwrap_err()
            .message
            .contains("allocation limit")
    );
    let encoded = encode(
        &parse(
            &include_bytes!("data/v203-iati-activities.xml")[..],
            Default::default(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(decode(&(encoded + "  {}"), Default::default()).is_err());
}
