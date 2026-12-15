// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_validator::*;
use serde_json::{Value, json};
fn mixed(n: usize, critical: usize) -> Value {
    let meta = (0..n)
        .map(|i| json!({"identifier":i.to_string(),"index":i,"valid":i>=critical}))
        .collect::<Vec<_>>();
    let errors=(0..critical).map(|i|json!({"identifier":i.to_string(),"errors":[{"category":"schema","errors":[{"id":"0.3.1","severity":"critical","message":"schema error","context":[{"text":"original","lineNumber":2}]}]}]})).collect::<Vec<_>>();
    json!({"registry_id":"a","registry_hash":"b","document_url":"https://example.org/a","valid":critical==0,
       "report":{"fileType":"iati-activities","valid":critical==0,"iatiVersion":"2.03","summary":{"critical":critical,"error":0,"warning":0,"advisory":0},"iati-activities":meta,"errors":errors}})
}
fn source() -> Source<'static> {
    Source {
        version: Some("2.03"),
        ..Source::activity("a", "b", None)
    }
}
fn session(v: Value) -> Session<impl Provider> {
    let bytes = serde_json::to_vec(&v).unwrap();
    Session::new(
        move |_: Selector<'_>, _: Detail| Ok(bytes.clone()),
        Detail::Full,
        LookupBudget::default(),
    )
}
#[test]
fn thousand_occurrences_one_report_two_scopes() {
    let mut s = session(mixed(1000, 15));
    let ids = (0..1000).map(|n| n.to_string()).collect::<Vec<_>>();
    let inventory = Inventory::from_complete(source(), ids.iter().map(Some)).unwrap();
    let mut records = Coverage::default();
    let mut file = Coverage::default();
    let mut plain = Coverage::default();
    let mut link = None;
    for (i, id) in ids.iter().enumerate() {
        let src = Source {
            identifier: Some(id),
            ..source()
        };
        let context = s.assess(src).unwrap();
        assert_eq!(
            context.decide(Scope::Activity, Policy::NoCritical),
            Decision::Unknown
        );
        let link = link.get_or_insert_with(|| inventory.link(&context).unwrap());
        let receipt = link.for_source(src);
        let a = receipt.as_ref().unwrap();
        assert_eq!(a.ordinal().unwrap().get(), i + 1);
        assert_eq!(a.schema_status(), Some(i >= 15));
        assert_eq!(a.issues().count(), usize::from(i < 15));
        assert_eq!(
            a.decide(Scope::Organisation, Policy::NoCritical),
            Decision::Unknown
        );
        let gate = Some(&Policy::NoCritical as &dyn Rule);
        assert_eq!(
            records
                .record(&receipt, Scope::Activity, gate, Unknown::Abort)
                .unwrap()
                .include,
            i >= 15
        );
        assert!(
            !file
                .record(&receipt, Scope::Document, gate, Unknown::Abort)
                .unwrap()
                .include
        );
        assert!(
            plain
                .record(&receipt, Scope::Activity, None, Unknown::Abort)
                .unwrap()
                .include
        );
    }
    assert_eq!(
        (records.included, records.excluded, records.unresolved),
        (985, 15, 0)
    );
    assert_eq!((file.excluded, plain.included), (1000, 1000));
    assert_eq!((s.stats().lookups, s.stats().cache_hits), (1, 999));
}
#[test]
fn clean_duplicate_missing_mixed_without_metadata() {
    let mut clean = mixed(1, 0);
    let inv = Inventory::from_complete(source(), [Some("0")]).unwrap();
    let a = session(clean.clone()).assess(source()).unwrap();
    assert_eq!(
        inv.link(&a)
            .unwrap()
            .at(1)
            .unwrap()
            .decide(Scope::Activity, Policy::Clean),
        Decision::Pass
    );
    clean["report"]
        .as_object_mut()
        .unwrap()
        .remove("iati-activities");
    let a = session(clean).assess(source()).unwrap();
    let duplicates = Inventory::from_complete(source(), [Some("0"), None, Some("0")]).unwrap();
    let linked = duplicates.link(&a).unwrap();
    for i in 1..=3 {
        let r = linked.at(i).unwrap();
        assert_eq!(
            r.attribution(),
            if i == 2 {
                Attribution::NoIdentifier
            } else {
                Attribution::Ambiguous
            }
        );
        assert_eq!(
            r.decide(Scope::Activity, Policy::NoCritical),
            Decision::Unknown
        );
    }
    let mut without = mixed(2, 1);
    without["report"]
        .as_object_mut()
        .unwrap()
        .remove("iati-activities");
    let a = session(without).assess(source()).unwrap();
    let inv = Inventory::from_complete(source(), [Some("0"), Some("1")]).unwrap();
    let linked = inv.link(&a).unwrap();
    assert_eq!(
        linked
            .at(1)
            .unwrap()
            .decide(Scope::Activity, Policy::NoCritical),
        Decision::Fail
    );
    assert_eq!(
        linked
            .at(2)
            .unwrap()
            .decide(Scope::Activity, Policy::NoCritical),
        Decision::Unknown
    );
}
#[test]
fn mismatch_conflicts_and_incomplete_evidence() {
    let inv = Inventory::from_complete(source(), [Some("0"), Some("1")]).unwrap();
    let mut v = mixed(2, 1);
    for bad in [mixed(1, 1), {
        let mut m = v.clone();
        m["report"]["iati-activities"][0]["valid"] = json!(true);
        m
    }] {
        assert!(matches!(
            inv.link(&session(bad).assess(source()).unwrap()),
            Err(Error::SourceMismatch)
        ));
    }
    v["report"]["summary"]["critical"] = json!(5);
    let a = session(v).assess(source()).unwrap();
    let linked = inv.link(&a).unwrap();
    assert_eq!(
        linked.at(1).unwrap().decide(Scope::Activity, Policy::Clean),
        Decision::Unknown
    );
    let mut summary = mixed(2, 1);
    summary["report"].as_object_mut().unwrap().remove("errors");
    let bytes = serde_json::to_vec(&summary).unwrap();
    let mut s = Session::new(
        |_: Selector<'_>, _: Detail| Ok(bytes.clone()),
        Detail::Summary,
        Default::default(),
    );
    assert_eq!(
        inv.link(&s.assess(source()).unwrap())
            .unwrap()
            .at(2)
            .unwrap()
            .decide(Scope::Activity, Policy::NoCritical),
        Decision::Unknown
    );
    for error in [
        Error::OfflineMiss,
        Error::Pending,
        Error::SourceMismatch,
        Error::Unauthorized,
        Error::Stale,
    ] {
        let mut c = Coverage::default();
        for u in [Unknown::Keep, Unknown::Exclude, Unknown::Abort] {
            let r = c.record(&Err(error), Scope::Activity, Some(&Policy::Clean), u);
            if u == Unknown::Abort {
                assert_eq!(r, Err(Error::Unresolved));
            } else {
                assert_eq!(r.unwrap().include, u == Unknown::Keep);
            }
        }
        assert_eq!(
            (c.included, c.excluded, c.unavailable, c.unresolved),
            (1, 1, 2, 2)
        );
    }
}
#[test]
fn organisation_thresholds_and_custom_filter() {
    let src = Source {
        kind: Kind::Organisation,
        ..source()
    };
    let inv = Inventory::from_complete(src, [Some("0")]).unwrap();
    for (i, sev) in ["error", "warning", "advisory"].into_iter().enumerate() {
        let mut v = mixed(1, 1);
        v["report"]["fileType"] = json!("iati-organisations");
        let meta = v["report"]
            .as_object_mut()
            .unwrap()
            .remove("iati-activities")
            .unwrap();
        v["report"]["iati-organisations"] = meta;
        v["report"]["iati-organisations"][0]["valid"] = json!(true);
        v["valid"] = json!(true);
        v["report"]["valid"] = json!(true);
        v["report"]["summary"]["critical"] = json!(0);
        v["report"]["summary"][sev] = json!(1);
        v["report"]["errors"][0]["errors"][0]["errors"][0]["severity"] = json!(sev);
        let a = session(v).assess(src).unwrap();
        let one = inv.link(&a).unwrap().at(1).unwrap();
        for (threshold, policy) in [
            Policy::NoCritical,
            Policy::NoErrors,
            Policy::NoWarnings,
            Policy::Clean,
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                one.decide(Scope::Organisation, policy),
                if threshold > i {
                    Decision::Fail
                } else {
                    Decision::Pass
                }
            );
        }
        let reject_rule = |_: Scope, a: &Assessment| {
            if a.issues()
                .any(|f| f.issue.id == "0.3.1" && f.category == "schema")
            {
                Decision::Fail
            } else {
                Decision::Pass
            }
        };
        assert_eq!(
            one.evaluate(Scope::Organisation, &reject_rule),
            Decision::Fail
        );
        assert_eq!(
            a.evaluate(Scope::Organisation, &reject_rule),
            Decision::Unknown
        );
    }
}
#[test]
fn replay_protects_metadata_and_bytes() {
    let e = Evidence::parse(&serde_json::to_vec(&mixed(1, 0)).unwrap()).unwrap();
    let (mut body, pin) = e.snapshot().unwrap();
    let replay = Evidence::replay(&body, pin).unwrap();
    assert_eq!(replay.received_at(), e.received_at());
    assert_eq!(replay.response_sha256(), e.response_sha256());
    let mut s = Session::new(Offline, Detail::Full, Default::default());
    s.seed(replay).unwrap();
    assert!(s.assess(source()).unwrap().evidence().replayed());
    assert_eq!(s.stats().lookups, 0);
    s.invalidate("a", "b");
    assert!(matches!(s.assess(source()), Err(Error::OfflineMiss)));
    for i in [4, 6, body.len() - 1] {
        body[i] ^= 1;
        assert!(matches!(
            Evidence::replay(&body, pin),
            Err(Error::CorruptSnapshot)
        ));
        body[i] ^= 1;
    }
}
#[test]
fn ambiguous_future_fields_and_legacy_advisories() {
    let raw = serde_json::to_string(&mixed(1, 0)).unwrap();
    for incoming in [r#""more":1,"mo\u0072e":2,"#, r#""more":{"a":[],"a":true},"#] {
        assert!(
            Published::parse(raw.replacen('{', &format!("{{{incoming}"), 1).as_bytes()).is_err()
        );
    }
    let mut old = mixed(1, 0);
    old["report"]["summary"]
        .as_object_mut()
        .unwrap()
        .remove("advisory");
    let a = session(old).assess(source()).unwrap();
    assert_eq!(a.file_decision(Policy::Clean), Decision::Unknown);
    assert_eq!(a.file_decision(Policy::NoWarnings), Decision::Pass);
}

#[test]
fn isolate_ambiguous_occurrences_without_guessing_from_suffixes() {
    let mut v = mixed(4, 1);
    v["report"]["iati-activities"] = json!([
        {"index":0,"identifier":"same","valid":true},
        {"index":1,"identifier":"same(2)","valid":false},
        {"index":2,"identifier":"noIdentifier","valid":true},
        {"index":3,"identifier":"sibling","valid":true}
    ]);
    v["report"]["errors"][0]["identifier"] = json!("same(2)");
    let a = session(v.clone()).assess(source()).unwrap();
    let inv = Inventory::from_complete(
        source(),
        [Some("same"), Some("same"), None, Some("sibling")],
    )
    .unwrap();
    let linked = inv.link(&a).unwrap();
    for ordinal in 1..=3 {
        let record = linked.at(ordinal).unwrap();
        assert_eq!(record.schema_status(), None);
        assert_eq!(
            record.decide(Scope::Activity, Policy::NoCritical),
            Decision::Unknown
        );
        assert!(record.record_findings().is_err());
    }
    assert_eq!(
        linked
            .at(4)
            .unwrap()
            .decide(Scope::Activity, Policy::NoCritical),
        Decision::Pass
    );
    v["report"]["iati-activities"][3]["identifier"] = json!("different");
    assert!(matches!(
        inv.link(&session(v).assess(source()).unwrap()),
        Err(Error::SourceMismatch)
    ));
}

#[test]
fn advisory_coverage_survives_every_status_conversion() {
    use Decision::*;
    for full in [true, false] {
        for count in [None, Some(0), Some(1)] {
            let mut raw = mixed(1, 0);
            let report = &mut raw["report"];
            if count == Some(1) {
                report["errors"] = json!([{"identifier":"0","errors":[{"category":"schema","errors":[{"id":"1","message":"m","severity":"advisory","context":[]}]}]}]);
            }
            if !full {
                report.as_object_mut().unwrap().remove("errors");
            }
            if let Some(n) = count {
                report["summary"]["advisory"] = json!(n);
            } else {
                report["summary"]
                    .as_object_mut()
                    .unwrap()
                    .remove("advisory");
            }
            let published = Published::parse(raw.to_string().as_bytes()).unwrap();
            let clean = match count {
                None => Unknown,
                Some(0) => Pass,
                _ => Fail,
            };
            for (policy, expected) in [
                (Policy::NoCritical, Pass),
                (Policy::NoErrors, Pass),
                (Policy::NoWarnings, Pass),
                (Policy::Clean, clean),
            ] {
                assert_eq!(published.status().decide(policy), expected);
                assert_eq!(published.report.status().decide(policy), expected);
                assert_eq!(published.decide(policy), expected);
                if full {
                    let a = session(raw.clone()).assess(source()).unwrap();
                    assert_eq!(a.file_decision(policy), expected);
                    let inv = Inventory::from_complete(source(), [Some("0")]).unwrap();
                    assert_eq!(
                        inv.link(&a)
                            .unwrap()
                            .at(1)
                            .unwrap()
                            .decide(Scope::Activity, policy),
                        expected
                    );
                    assert!(
                        session(raw.clone())
                            .assess(Source {
                                registry_hash: "stale",
                                ..source()
                            })
                            .is_err()
                    );
                }
                let mut conflict = Published::parse(raw.to_string().as_bytes()).unwrap();
                conflict.valid = false;
                assert_eq!(conflict.status().decide(policy), Unknown);
            }
            for bad in [json!(-1), json!("0"), Value::Null, json!(0.5)] {
                raw["report"]["summary"]["advisory"] = bad;
                assert!(Published::parse(raw.to_string().as_bytes()).is_err());
            }
        }
    }
}
