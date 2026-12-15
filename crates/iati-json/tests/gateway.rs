// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_json::gateway::{Collection, Error, Progress, Record};
use serde_json::json;
#[test]
fn continuity() {
    let mut p = Progress::new(Collection::Transaction, 1).unwrap();
    let page = |id: &str, start: u32, n: u32| json!({"responseHeader":{"status":0},"response":{"numFoundExact":true,"numFound":n,"start":start,"docs":[{"id":id,"iati_identifier":"same","transaction_value":[-3.12]}]}});
    let raw = |x: serde_json::Value| serde_json::to_vec(&x).unwrap();
    let a = page("1", 0, 2);
    let b = page("2", 1, 2);
    assert!(matches!(
        p.accept(&raw(a.clone()), |_| Err::<(), _>(Error::Rejected)),
        Err(Error::Rejected)
    ));
    assert_eq!(p.offset(), 0);
    p.accept(&raw(a.clone()), Ok).unwrap();
    for mut bad in [a, page("1", 1, 2), page("2", 1, 3), page("3", 2, 3)] {
        assert!(p.accept(&raw(bad.clone()), Ok).is_err());
        bad["responseHeader"]["partialResults"] = json!(true);
        assert!(p.accept(&raw(bad), Ok).is_err());
    }
    for (field, v) in [
        ("partialResults", json!(null)),
        ("partialResults", json!("omitted")),
        ("status", json!(400)),
    ] {
        let mut v2 = b.clone();
        v2["responseHeader"][field] = v;
        assert!(p.accept(&raw(v2), Ok).is_err());
    }
    let mut invalid = b.clone();
    invalid["response"]["numFoundExact"] = json!(false);
    assert!(p.accept(&raw(invalid), Ok).is_err());
    let mut invalid = b.clone();
    invalid["response"]["docs"][0]["transaction_value"] = json!([1, 2]);
    assert!(p.accept(&raw(invalid), Ok).is_err());
    assert!(p.accept(b"{", Ok).is_err());
    assert!(p.accept(&vec![0; (16 << 20) + 1], Ok).is_err());
    assert_eq!(p.offset(), 1);
    p.accept(&raw(b), Ok).unwrap();
    assert!(p.complete());
    assert!(Progress::new(Collection::Budget, 0).is_err());
}
#[cfg(feature = "http")]
#[tokio::test]
#[ignore = "use scripts/datastore.py --live"]
async fn authenticated() {
    use iati_json::gateway::Pager;
    let k = std::env::var("IATI_DATASTORE_API_KEY").expect("missing credential");
    for (c, filter) in [
        (
            Collection::Activity,
            "budget_value:[* TO *] AND transaction_value:[* TO *]",
        ),
        (Collection::Transaction, "transaction_value:[* TO *]"),
        (Collection::Budget, "budget_value:[* TO *]"),
    ] {
        let pager = |n| Pager::new(&k, c, "*:*", Some(filter), n).unwrap();
        let mut p = pager(1);
        let a = p.next_page(Ok).await.unwrap().unwrap();
        let b = p.next_page(Ok).await.unwrap().unwrap();
        let two = pager(2).next_page(Ok).await.unwrap().unwrap();
        assert_eq!(two.total, a.total);
        assert!(a.rows.iter().chain(&b.rows).eq(&two.rows));
        // A single source identity gives a non-empty final page without traversing a moving index.
        let id = two.rows[0].id.replace('\\', "\\\\").replace('"', "\\\"");
        let filter = format!(r#"id:"{id}""#);
        let mut exact = Pager::new(&k, c, "*:*", Some(&filter), 3).unwrap();
        let last = exact.next_page(Ok).await.unwrap().unwrap();
        assert_eq!(last.total, 1);
        assert!(last.rows == two.rows[..1] && exact.progress().complete());
        assert!(exact.next_page(Ok).await.unwrap().is_none());
        // Exhaust a closed two-document set and compare both rows with the control.
        let second = two.rows[1].id.replace('\\', "\\\\").replace('"', "\\\"");
        let pair = format!(r#"(id:"{id}" OR id:"{second}")"#);
        let mut bounded = Pager::new(&k, c, "*:*", Some(&pair), 1).unwrap();
        for expected in &two.rows {
            let page = bounded.next_page(Ok).await.unwrap().unwrap();
            assert_eq!(page.total, 2);
            assert!(page.rows == std::slice::from_ref(expected));
        }
        assert!(bounded.progress().complete());
        assert!(bounded.next_page(Ok).await.unwrap().is_none());
        for row in two.rows {
            assert!(row.document_id.as_ref().is_some_and(|s| !s.is_empty()));
            assert!(row.document_hash.as_ref().is_some_and(|s| s.len() == 40));
            assert!(row.dataset_version.as_ref().is_some_and(|s| !s.is_empty()));
            match row.record {
                Record::Activity { iati_json } => {
                    let acts = iati_json::datastore::projected(&iati_json).expect("projection");
                    assert_eq!(acts.len(), 1);
                    assert!(!acts[0].transactions.is_empty());
                    #[cfg(feature = "full")]
                    {
                        use iati_schema::{Limits, Version, v203};
                        let full = iati_json::full::datastore(
                            &iati_json,
                            Version::V203,
                            Limits::default(),
                        )
                        .expect("full activity");
                        let activity = v203::Activities::get(&full)
                            .unwrap()
                            .iati_activity()
                            .next()
                            .unwrap();
                        assert_eq!(activity.transaction().count(), acts[0].transactions.len());
                        assert!(activity.budget().next().is_some());
                    }
                    let body: serde_json::Value = serde_json::from_str(&iati_json).unwrap();
                    let item = &body["iati-activity"][0];
                    assert_eq!(
                        item["transaction"].as_array().unwrap().len(),
                        acts[0].transactions.len()
                    );
                    assert!(item["budget"][0]["value"][0]["text()"].is_string());
                }
                Record::Transaction { value, .. } | Record::Budget { value, .. } => {
                    assert!(value.amount.is_some())
                }
            }
        }
    }
    let mut empty = Pager::new(
        &k,
        Collection::Activity,
        "*:*",
        Some("id:__iati_crates_impossible_id__"),
        2,
    )
    .unwrap();
    assert_eq!(empty.next_page(Ok).await.unwrap().unwrap().total, 0);
    assert!(empty.next_page(Ok).await.unwrap().is_none());
    let mut bad = Pager::new(&k, Collection::Activity, "(", None, 1).unwrap();
    assert!(matches!(bad.next_page(Ok).await, Err(Error::Http(400))));
}

#[test]
fn offline_collections() {
    for (c, bytes) in [
        (
            Collection::Activity,
            &include_bytes!("data/activity.json")[..],
        ),
        (Collection::Budget, &include_bytes!("data/budget.json")[..]),
        (
            Collection::Transaction,
            &include_bytes!("data/transaction.json")[..],
        ),
    ] {
        let mut p = Progress::new(c, 5).unwrap();
        let two = p.accept(bytes, Ok).unwrap();
        assert_eq!(two.rows.len(), 2);
        assert!(p.complete());
        assert_eq!(two.rows[0].iati_identifier, two.rows[1].iati_identifier);
        for row in two.rows {
            // Legacy projections remain valid without publication fields.
            assert!(
                row.document_id.is_none()
                    && row.document_hash.is_none()
                    && row.dataset_version.is_none()
            );
            match row.record {
                Record::Activity { iati_json } => {
                    let a = iati_json::datastore::projected(&iati_json).unwrap();
                    assert_eq!(a[0].transactions[0].value.amount.to_string(), "-123.4500");
                    #[cfg(feature = "full")]
                    {
                        let n = iati_json::full::datastore(
                            &iati_json,
                            iati_schema::Version::V203,
                            Default::default(),
                        )
                        .unwrap();
                        let a = n.child("iati-activity").unwrap();
                        assert_eq!(
                            a.child("budget").unwrap().child("value").unwrap().text(),
                            Some("-123.4500")
                        );
                    }
                }
                Record::Transaction { value, .. } | Record::Budget { value, .. } => {
                    assert_eq!(value.amount.as_deref(), Some("-123.45"))
                }
            }
        }
    }
}

#[test]
fn validate_all_nested_rows_before_delivery() {
    let input = include_bytes!("data/activity.json");
    for (outer, inner, pass) in [
        (Some("2.01"), Some("2.03"), false),
        (Some("2.02"), Some("2.02"), true),
        (Some("2.03"), Some("2.03"), true),
        (None, None, true),
        (None, Some("2.03"), true),
        (Some("2.01"), None, true),
    ] {
        for mutation in ["none", "positional", "flat", "wrong_parent"] {
            let mut doc: serde_json::Value = serde_json::from_slice(input).unwrap();
            let row = &mut doc["response"]["docs"][1];
            let mut item: serde_json::Value =
                serde_json::from_str(row["iati_json"].as_str().unwrap()).unwrap();
            if let Some(ver) = outer {
                row["dataset_version"] = json!(ver);
            }
            if let Some(ver) = inner {
                item["@version"] = json!(ver);
            }
            let a = &mut item["iati-activity"][0];
            match mutation {
                "positional" => {
                    a["transaction"][0]["value"] = json!([["GBP", "2019-12-31", "200"]])
                }
                "flat" => a["transaction"][0]["transaction_value"] = json!([999]),
                "wrong_parent" => a["iati-identifier"][0]["text()"] = json!("wrong"),
                _ => {}
            }
            row["iati_json"] = json!(item.to_string());
            let mut p = Progress::new(Collection::Activity, 2).unwrap();
            let mut called = false;
            let result = p.accept(&serde_json::to_vec(&doc).unwrap(), |_| {
                called = true;
                Ok(())
            });
            let valid = pass && mutation == "none";
            assert_eq!(
                (called, result.is_ok(), p.complete()),
                (valid, valid, valid)
            );
            if !valid {
                assert_eq!(p.offset(), 0);
                p.accept(input, Ok).unwrap();
            }
        }
    }
}
