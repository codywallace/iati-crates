// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_validator::*;
use serde_json::{Value, json};

const FULL: &[u8] = include_bytes!("data/published.json");
fn fixture() -> Value {
    serde_json::from_slice(FULL).unwrap()
}
fn value(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}
fn replay(_: Selector<'_>, _: Detail) -> Result<Vec<u8>> {
    Ok(FULL.to_vec())
}
fn base() -> Source<'static> {
    Source::activity("demo-id", "demo-hash", Some("XM-DEMO-01"))
}
fn budget() -> LookupBudget {
    LookupBudget::default()
}
fn replay_session() -> Session<impl Provider> {
    Session::new(replay, Detail::Full, budget())
}

#[test]
fn service_valid_is_not_clean() {
    let p = Published::parse(FULL).unwrap();
    assert!(p.valid && p.report.valid);
    assert_eq!(p.status(), Status::Error);
    assert_eq!(p.decide(Policy::NoCritical), Decision::Pass);
    for policy in [Policy::NoErrors, Policy::NoWarnings, Policy::Clean] {
        assert_eq!(p.decide(policy), Decision::Fail);
    }
    let v = fixture();
    assert_eq!(serde_json::to_value(&p).unwrap(), v);
    let hits = p.report.findings().unwrap().collect::<Vec<_>>();
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[1].category, "financial");
    assert_eq!(hits[1].issue.codelist.as_deref(), Some("Sector"));
    assert_eq!(hits[1].issue.context.len(), 2);
    assert_eq!(hits[1].issue.context[1].line_number, Some(14));
    assert_eq!(hits[1].issue.details.as_ref().unwrap()["fixture"], true);
    assert_eq!(hits[2].issue.level(), Severity::Advisory);
    assert_eq!(p.report.file_findings().unwrap().count(), 1);
}
#[test]
fn compact_reports_have_no_implicit_empty_findings() {
    let mut v = fixture();
    v["report"].as_object_mut().unwrap().remove("errors");
    let bytes = value(&v);
    let p = Published::parse(&bytes).unwrap();
    assert!(matches!(p.report.findings(), Err(Error::SummaryOnly)));
    assert_eq!(p.status(), Status::Error);
    let fetch = |_: Selector<'_>, _: Detail| Ok(bytes.clone());
    let mut session = Session::new(fetch, Detail::Summary, budget());
    let summary = session.assess(base()).unwrap();
    assert_eq!(summary.attribution(), Attribution::SummaryOnly);
    assert!(matches!(
        summary.identifier_group(),
        Err(Error::SummaryOnly)
    ));
    assert!(matches!(
        Session::new(fetch, Detail::Full, budget()).assess(base()),
        Err(Error::SummaryOnly)
    ));
}
#[test]
fn adverse_reports_and_thresholds() {
    let critical = Report::parse(include_bytes!("data/critical.json")).unwrap();
    assert_eq!(critical.status(), Status::Critical);
    assert_eq!(critical.decide(Policy::NoCritical), Decision::Fail);
    for (error, warning, advisory, expected, decisions) in [
        (0, 0, 0, Status::Clear, [true, true, true, true]),
        (0, 0, 2, Status::Advisory, [true, true, true, false]),
        (0, 2, 5, Status::Warning, [true, true, false, false]),
        (1, 2, 3, Status::Error, [true, false, false, false]),
    ] {
        let r = json!({"valid":true,"iatiVersion":"2.03","fileType":"iati-activities","summary":{"critical":0,"error":error,"warning":warning,"advisory":advisory}});
        let r = Report::parse(&value(&r)).unwrap();
        assert_eq!(r.status(), expected);
        for (p, ok) in [
            Policy::NoCritical,
            Policy::NoErrors,
            Policy::NoWarnings,
            Policy::Clean,
        ]
        .into_iter()
        .zip(decisions)
        {
            assert_eq!(
                r.decide(p),
                if ok { Decision::Pass } else { Decision::Fail }
            );
        }
    }
}
#[test]
fn declines_inconsistencies_and_new_severities_without_discarding_messages() {
    for (key, item, expected) in [
        ("/valid", json!(false), Integrity::ConflictingFlags),
        ("/report/valid", json!(false), Integrity::ConflictingFlags),
        (
            "/report/summary/critical",
            json!(1),
            Integrity::ConflictingFlags,
        ),
        (
            "/report/summary/warning",
            json!(0),
            Integrity::CountMismatch,
        ),
        ("/report/fileType", json!("new"), Integrity::UnknownDocument),
        (
            "/report/errors/1/errors/0/errors/0/severity",
            json!("urgent"),
            Integrity::UnknownSeverity,
        ),
    ] {
        let mut v = fixture();
        *v.pointer_mut(key).unwrap() = item;
        let p = Published::parse(&value(&v)).unwrap();
        assert_eq!(p.integrity(), expected);
        assert_eq!(p.status(), Status::Indeterminate);
        assert_eq!(p.decide(Policy::NoCritical), Decision::Unknown);
        assert_eq!(p.report.findings().unwrap().count(), 3);
    }
    let mut v = fixture();
    v["report"]["summary"]["future"] = json!(2);
    v["report"]["futureMetadata"] = json!([1, 2]);
    let p = Published::parse(&value(&v)).unwrap();
    assert_eq!(p.integrity(), Integrity::UnknownSeverity);
    assert_eq!(serde_json::to_value(p).unwrap(), v);
    let mut v = fixture();
    v["report"]["errors"][1]["errors"][0]["errors"][0]["severity"] = json!("danger");
    let p = Published::parse(&value(&v)).unwrap();
    assert_eq!(p.status(), Status::Error);
    assert_eq!(
        p.report.findings().unwrap().nth(1).unwrap().issue.severity,
        "danger"
    );
}
#[test]
fn malformed_duplicate_truncated_and_excessive_inputs() {
    for path in [
        "/registry_id",
        "/report",
        "/report/summary/critical",
        "/report/errors",
        "/report/summary/advisory",
        "/report/errors/0/errors/0/errors/0/context",
    ] {
        let mut v = fixture();
        *v.pointer_mut(path).unwrap() = Value::Null;
        assert!(Published::parse(&value(&v)).is_err(), "{path}");
    }
    for s in [
        r#"{"valid":true,"valid":false}"#,
        r#"{"valid":true,"fileType":"iati-activities","iatiVersion":"2.03","summary":{"error":0,"warning":0,"critical":-1}}"#,
    ] {
        assert!(Report::parse(s.as_bytes()).is_err())
    }
    let s = std::str::from_utf8(FULL).unwrap().replacen(
        "\"valid\": true",
        "\"valid\": true, \"valid\": false",
        1,
    );
    assert!(Published::parse(s.as_bytes()).is_err());
    assert!(Published::parse(&FULL[..FULL.len() / 2]).is_err());
    assert!(Published::parse(&[FULL, b"[]"].concat()).is_err());
    assert!(matches!(
        Published::parse(&vec![b' '; MAX_BYTES + 1]),
        Err(Error::TooLarge)
    ));
    assert!(matches!(
        Published::parse(&vec![b'['; 500_001]),
        Err(Error::TooLarge)
    ));
    let mut v = fixture();
    v["unexpected"] = json!("a\",[]{}\\b".repeat(170000));
    assert!(Published::parse(&value(&v)).is_ok());
}
#[test]
fn exact_selector_checks() {
    for sel in [
        Selector::Id("demo-id"),
        Selector::Hash("demo-hash"),
        Selector::Name("demo-data"),
        Selector::Url("https://example.org/demo.xml"),
    ] {
        let ev = lookup(&mut replay, sel, Detail::Full).unwrap();
        assert_ne!(ev.response_sha256(), [0; 32]);
    }
    for sel in [
        Selector::Id("solr-1"),
        Selector::Hash("other"),
        Selector::Name("other"),
        Selector::Url("https://example.org/other.xml"),
    ] {
        assert!(matches!(
            lookup(&mut replay, sel, Detail::Full),
            Err(Error::SourceMismatch)
        ));
    }
    assert!(matches!(
        lookup(&mut replay, Selector::Id(" "), Detail::Full),
        Err(Error::InvalidSelector)
    ));
}
#[test]
fn datastore_rows_keep_source_and_share_a_report() {
    let rows: Vec<DatastoreRow> = serde_json::from_slice(include_bytes!("data/rows.json")).unwrap();
    let mut session = replay_session();
    let rows = rows
        .into_iter()
        .map(|r| r.with_validation(&mut session))
        .collect::<Vec<_>>();
    assert_eq!(
        session.stats(),
        Stats {
            lookups: 1,
            cache_hits: 2,
            retained_bytes: FULL.len()
        }
    );
    assert_eq!(rows[0].row.id, "solr-1");
    let a = rows[0].assessment.as_ref().unwrap();
    assert_eq!(a.attribution(), Attribution::IdentifierOnly);
    assert_eq!(a.identifier_group().unwrap().findings().count(), 1);
    assert_eq!(a.file_findings().unwrap().count(), 1);
    assert!(matches!(a.record_findings(), Err(Error::Ambiguous)));
    assert_eq!(
        rows[2].assessment.as_ref().unwrap().attribution(),
        Attribution::NotListed
    );
    assert_eq!(rows[2].file_decision(Policy::NoErrors), Decision::Fail);
    let mut src = base();

    src.version = Some("2.03");
    let a = session.assess(src).unwrap();
    let inventory =
        Inventory::from_complete(src, [Some("XM-DEMO-01"), Some("XM-DEMO-02")]).unwrap();
    let a = inventory.link(&a).unwrap().for_source(src).unwrap();
    assert_eq!(a.attribution(), Attribution::Unique);
    assert_eq!(a.record_findings().unwrap().count(), 1);
    src.multiplicity = Multiplicity::Duplicate;
    assert!(matches!(
        session.assess(src).unwrap().identifier_group(),
        Err(Error::Ambiguous)
    ));
}
#[test]
fn unlisted_file_and_ambiguous_records_never_gain_certificates() {
    let mut session = replay_session();
    for id in [None, Some("file"), Some(""), Some("noIdentifier")] {
        let receipt = session
            .assess(Source {
                identifier: id,
                ..base()
            })
            .unwrap();
        assert_eq!(receipt.attribution(), Attribution::NoIdentifier);
        assert_eq!(receipt.file_findings().unwrap().count(), 1);
    }
    for dup in ["XM-DEMO-01", "XM-DEMO-01(2)"] {
        let mut v = fixture();
        v["report"]["errors"][2]["identifier"] = json!(dup);
        let mut s = Session::new(
            |_: Selector<'_>, _: Detail| Ok(value(&v)),
            Detail::Full,
            budget(),
        );
        let a = s.assess(Source { ..base() }).unwrap();
        assert_eq!(a.attribution(), Attribution::Ambiguous);
        assert!(matches!(a.record_findings(), Err(Error::Ambiguous)));
    }
}
#[test]
fn guard_document_kind_version_id_hash_and_missing_provenance() {
    let mut session = replay_session();
    for src in [
        Source {
            registry_id: "another",
            ..base()
        },
        Source {
            registry_hash: "stale",
            ..base()
        },
        Source {
            kind: Kind::Organisation,
            ..base()
        },
        Source {
            version: Some("2.01"),
            ..base()
        },
    ] {
        let row = src.with_validation(&mut session);
        assert_eq!(row.file_decision(Policy::NoCritical), Decision::Unknown);
        assert!(matches!(row.assessment, Err(Error::SourceMismatch)));
    }
    assert_eq!(session.stats().lookups, 3);
    let hit: DatastoreRow = serde_json::from_str(r#"{"id":"solr"}"#).unwrap();
    let out = hit.with_validation(&mut session);
    assert_eq!(out.row.id, "solr");
    assert!(matches!(out.assessment, Err(Error::MissingSource)));
    assert_eq!(session.stats().lookups, 3);
}
#[test]
fn unavailable_is_memoised_and_budget_is_hard() {
    let mut s = Session::new(
        |_: Selector<'_>, _: Detail| Err(Error::Pending),
        Detail::Full,
        LookupBudget {
            max_lookups: 1,
            ..budget()
        },
    );
    for _ in 0..3 {
        let out = base().with_validation(&mut s);
        assert_eq!(out.file_decision(Policy::Clean), Decision::Unknown);
        assert!(matches!(out.assessment, Err(Error::Pending)));
    }
    assert!(matches!(
        s.assess(Source {
            registry_id: "second",
            ..base()
        }),
        Err(Error::CallLimit)
    ));
    assert_eq!(s.stats().lookups, 1);
    assert_eq!(s.stats().cache_hits, 2);
    let mut s = Session::new(
        replay,
        Detail::Full,
        LookupBudget {
            max_response_bytes: FULL.len() - 1,
            ..budget()
        },
    );
    assert!(matches!(s.assess(base()), Err(Error::CacheLimit)));
    assert_eq!(s.stats().retained_bytes, 0);
    let mut s = Session::new(
        |_: Selector<'_>, _: Detail| {
            Err(Error::Throttled {
                retry_after_seconds: Some(60),
            })
        },
        Detail::Full,
        budget(),
    );
    for id in ["aa", "bb", "aa"] {
        assert!(matches!(
            s.assess(Source {
                registry_id: id,
                ..base()
            }),
            Err(Error::Throttled { .. })
        ));
    }
    assert_eq!(s.stats().lookups, 1);
}
#[test]
fn explicit_element_schema_needs_both_identifier_and_one_based_ordinal() {
    let first = std::num::NonZeroUsize::new(1).unwrap();
    let mut v = fixture();
    let mut r = v["report"].take();
    assert_eq!(
        Report::parse(&value(&r))
            .unwrap()
            .schema_at(first, "XM-DEMO-01"),
        Ok(None)
    );
    r["iati-activities"] = json!([{"index":0,"identifier":"XM-DEMO-01","valid":true}]);
    let e = Report::parse(&value(&r)).unwrap();
    assert_eq!(e.schema_at(first, "XM-DEMO-01"), Ok(Some(true)));
    assert_eq!(e.schema_at(first, "XM-DEMO-02"), Err(Error::SourceMismatch));
    assert_eq!(e.status(), Status::Error);
    r["iati-activities"][0]["index"] = json!(1);
    let e = Report::parse(&value(&r)).unwrap();
    assert_eq!(e.integrity(), Integrity::InvalidMetadata);
    assert_eq!(e.schema_at(first, "XM-DEMO-01"), Err(Error::SourceMismatch));
}
#[test]
fn organisations_use_their_own_file_type() {
    let mut v = fixture();
    v["report"]["fileType"] = json!("iati-organisations");
    let mut session = Session::new(
        |_: Selector<'_>, _: Detail| Ok(value(&v)),
        Detail::Full,
        budget(),
    );
    assert!(matches!(session.assess(base()), Err(Error::SourceMismatch)));
    let org = Source::organisation("demo-id", "demo-hash", Some("XM-DEMO-01"));
    assert!(session.assess(org).unwrap().identifier_group().is_ok());
    assert_eq!(session.stats().lookups, 1);
}

#[test]
fn iterator_is_lazy_and_preserves_errors_and_all_rows() {
    let mut s = replay_session();
    let input = [
        Ok(base()),
        Err("late paging error"),
        Ok(Source {
            registry_id: "other",
            ..base()
        }),
    ];
    assert_eq!(input.into_iter().with_validation(&mut s).take(0).count(), 0);
    assert_eq!(s.stats().lookups, 0);
    let mut annotated = input.into_iter().with_validation(&mut s);
    assert_eq!(
        annotated
            .next()
            .unwrap()
            .unwrap()
            .file_decision(Policy::NoCritical),
        Decision::Pass
    );
    assert!(matches!(annotated.next(), Some(Err("late paging error"))));
    assert_eq!(
        annotated
            .next()
            .unwrap()
            .unwrap()
            .file_decision(Policy::NoCritical),
        Decision::Unknown
    );
    assert!(annotated.next().is_none());
}

#[test]
fn scoped_display_keeps_the_file_summary_untouched() {
    let p = Published::parse(FULL).unwrap();
    let f = Filter {
        identifier: Some("XM-DEMO-02"),
        include_file: true,
        ..Default::default()
    };
    assert_eq!(p.report.select(f).unwrap().count(), 2);
    let f = Filter {
        severity: Some(Severity::Warning),
        ..f
    };
    assert!(p.report.select(f).unwrap().next().unwrap().is_file());
    let f = Filter {
        rule: Some("9.90.1"),
        category: Some("financial"),
        ..Default::default()
    };
    assert_eq!(p.report.select(f).unwrap().count(), 1);
    assert_eq!(p.report.summary.error, 1);
    assert_eq!(p.decide(Policy::NoErrors), Decision::Fail);
}

#[test]
fn critical_schema_finding_is_local_to_its_record_but_blocks_file_policy() {
    let mut data = fixture();
    data["valid"] = json!(false);
    let r = &mut data["report"];
    r["valid"] = json!(false);
    r["summary"]["critical"] = json!(1);
    r["summary"]["error"] = json!(0);
    r["errors"][1]["errors"][0] = json!({"category":"schema","errors":[{"id":"0.3.1","severity":"critical","context":[{"text":"At line 22"}],"details":[{"error":{"line":22}}],"message":"Fixture schema error"}]});
    r["iati-activities"] = json!([{"index":0,"identifier":"XM-DEMO-01","valid":false},{"index":1,"identifier":"XM-DEMO-02","valid":true}]);
    let mut session = Session::new(
        |_: Selector<'_>, _: Detail| Ok(value(&data)),
        Detail::Full,
        budget(),
    );
    let one = session.assess(Source { ..base() }).unwrap();
    let two = session
        .assess(Source {
            identifier: Some("XM-DEMO-02"),
            ..base()
        })
        .unwrap();
    let inventory = Inventory::from_complete(
        Source {
            version: Some("2.03"),
            ..base()
        },
        [Some("XM-DEMO-01"), Some("XM-DEMO-02")],
    )
    .unwrap();
    let linked = inventory.link(&one).unwrap();
    assert_eq!(two.attribution(), Attribution::IdentifierOnly);
    let one = linked.at(1).unwrap();
    let two = linked.at(2).unwrap();
    let r = &one.published().report;
    assert_eq!(
        r.schema_at(1usize.try_into().unwrap(), "XM-DEMO-01"),
        Ok(Some(false))
    );
    assert_eq!(
        r.schema_at(2usize.try_into().unwrap(), "XM-DEMO-02"),
        Ok(Some(true))
    );
    assert_eq!(
        one.record_findings().unwrap().next().unwrap().category,
        "schema"
    );
    assert_eq!(
        two.record_findings().unwrap().next().unwrap().issue.level(),
        Severity::Advisory
    );
    assert_eq!(two.file_decision(Policy::NoCritical), Decision::Fail);
}
