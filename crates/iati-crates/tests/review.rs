// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(all(
    feature = "validator",
    any(feature = "datastore", all(feature = "schema", feature = "bulk"))
))]
use iati_crates::{Review, validator::*};
use serde_json::json;
const ID: &str = "GB-CHC-999999-01";
#[cfg(all(feature = "bulk", feature = "schema"))]
const GOOD: &str = include_str!("data/full-activity.xml");
const REV: &str = "0123456789012345678901234567890123456789";
fn provider(_: Selector<'_>, _: Detail) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&json!({
        "registry_id":"demo","registry_hash":REV,"document_url":"https://example.org/fixture","valid":false,
        "report":{"valid":false,"fileType":"iati-activities","iatiVersion":"2.03",
        "summary":{"critical":1,"error":1,"warning":0,"advisory":0},
        "iati-activities":[{"identifier":"bad","index":0,"valid":false},{"identifier":ID,"index":1,"valid":true}],
        "errors":[
            {"identifier":"bad","errors":[{"category":"schema","errors":[{"id":"0.3.1","severity":"critical","message":"schema failure","context":[]}]}]},
            {"identifier":ID,"errors":[{"category":"business","errors":[{"id":"demo","severity":"error","message":"inspect","context":[]}]}]}
        ]}
    })).unwrap())
}
#[cfg(all(feature = "bulk", feature = "schema"))]
mod publication {
    use super::*;
    use iati_crates::{
        Publication,
        bulk::Dataset,
        publication::{Error as ImportError, Item},
    };
    use sha1::{Digest, Sha1};
    use std::io::Cursor;
    fn dataset(xml: &str) -> Dataset {
        serde_json::from_value(json!({"id":"demo","reporting_org_id":"p","reporting_org_short_name":"p","short_name":"f",
            "last_known_good_dataset":{"cached_dataset_xml_url":"https://example.org/fixture","hash":format!("{:x}",Sha1::digest(xml)),"hash_excluding_generated_timestamp":REV}
        })).unwrap()
    }
    #[tokio::test]
    async fn organisation_and_document_gates_on_verified_bulk() {
        let xml = include_str!("data/zambia-2.03.xml");
        let record = &xml
            [xml.find("<iati-organisation ").unwrap()..xml.find("</iati-organisations>").unwrap()];
        let xml = xml.replace(
            record,
            &format!("{}{record}", record.replace("XM-DEMO-1001", "bad")),
        );
        let mut outcome = dataset(&xml).verify_local(xml.as_bytes(), 1 << 20).unwrap();
        let mut file = Cursor::new(xml.as_bytes());
        let mut s = Session::new(
            |selector: Selector<'_>, detail| {
                let body = String::from_utf8(provider(selector, detail)?)
                    .unwrap()
                    .replace("iati-activities", "iati-organisations")
                    .replace(ID, "XM-DEMO-1001");
                Ok(body.into_bytes())
            },
            Detail::Full,
            Default::default(),
        );
        let mut publication = Publication::new(&outcome, &mut file);
        assert_eq!(publication.visit(|_| Ok(())).unwrap().header.records, 2);
        assert_eq!(s.stats().lookups, 0);
        for stale in [false, true] {
            outcome.stale = stale;
            let mut scan = Publication::new(&outcome, &mut file)
                .with_validation(&mut s)
                .await
                .unwrap();
            for (scope, known) in [
                (None, 2),
                (Some(Scope::Organisation), 1),
                (Some(Scope::Document), 0),
            ] {
                let review = scope.map_or_else(Review::default, |scope| {
                    Review::default()
                        .policy(scope, Policy::NoCritical)
                        .unknown(Unknown::Exclude)
                });
                let (_, c) = scan
                    .visit(&review, |item| {
                        if scope == Some(Scope::Organisation)
                            && let Item::Included(row) = item
                        {
                            assert_eq!(row.ordinal, Some(2));
                            assert_eq!(
                                row.validation().unwrap().issues().next().unwrap().issue.id,
                                "demo"
                            );
                        }
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(c.included, if stale && scope.is_some() { 0 } else { known });
                assert_eq!(c.unresolved, if stale { 2 } else { 0 });
            }
            assert_eq!(s.stats().lookups, 1);
        }
    }

    #[tokio::test]
    async fn recovered_and_strict_inputs_are_distinct() {
        let source=GOOD.replacen("<iati-activity ",r#"<iati-activity><iati-identifier>bad</iati-identifier></iati-activity><iati-activity "#,1);
        let bytes = source.as_bytes();
        let outcome = dataset(&source).verify_local(bytes, 1 << 20).unwrap();
        let mut file = Cursor::new(bytes);
        let mut s = Session::new(provider, Detail::Full, Default::default());
        assert!(matches!(
            Publication::new(&outcome, &mut file)
                .with_validation(&mut s)
                .await,
            Err(ImportError::Structure(_))
        ));
        assert_eq!(s.stats().lookups, 0);
        let scan = Publication::new(&outcome, &mut file)
            .inspection()
            .visit(|_| Ok(()))
            .unwrap();
        assert_eq!((scan.accepted(), scan.rejected), (1, 1));
        assert_eq!(s.stats().lookups, 0);
        let inv = Publication::new(&outcome, &mut file)
            .inspection()
            .inventory()
            .unwrap();
        assert_eq!(inv.len(), 2);
        let mut publication = Publication::new(&outcome, &mut file)
            .inspection()
            .with_validation(&mut s)
            .await
            .unwrap();
        for (policy, expected) in [
            (None, 2),
            (Some(Policy::NoCritical), 1),
            (Some(Policy::NoErrors), 0),
        ] {
            let mut decisions = 0;
            let review = policy.map_or_else(Review::default, |p| {
                Review::default().policy(Scope::Activity, p)
            });
            let (scan, coverage) = publication
                .visit(&review, |item| {
                    match item {
                        Item::Rejected {
                            diagnostic,
                            ordinal,
                            identifier,
                        } => {
                            assert_eq!(ordinal, 1);
                            assert_eq!(identifier.as_deref(), Some("bad"));
                            assert_eq!(
                                diagnostic.validation().unwrap().schema_status(),
                                Some(false)
                            )
                        }
                        Item::Included(row) | Item::Excluded(row) => {
                            assert_eq!(row.ordinal, Some(2));
                            assert_eq!(row.row.named("transaction").count(), 2);
                            assert_eq!(row.validation().unwrap().summary().error, 1);
                            decisions += 1
                        }
                        Item::Extension(_) => panic!(),
                    }
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                (
                    coverage.included,
                    coverage.unresolved,
                    scan.rejected,
                    decisions
                ),
                (expected, 0, 1, 1)
            )
        }
        assert_eq!(s.stats().lookups, 1);
        assert_eq!(*file.get_ref(), bytes);
    }

    #[tokio::test]
    async fn no_lookup_for_changed_stale_unsupported_or_missing_revision() {
        let out = dataset(GOOD)
            .verify_local(GOOD.as_bytes(), 1 << 20)
            .unwrap();
        let changed = GOOD.replace("Education", "EdUcation");
        let mut file = Cursor::new(changed.as_bytes());
        let mut s = Session::new(provider, Detail::Full, Default::default());
        assert!(matches!(
            Publication::new(&out, &mut file)
                .with_validation(&mut s)
                .await,
            Err(ImportError::Integrity(_))
        ));
        for stale in [true, false] {
            let mut out = out.clone();
            if stale {
                out.stale = true
            } else {
                out.registry_hash = None
            }
            let mut file = Cursor::new(GOOD.as_bytes());
            let mut review = Publication::new(&out, &mut file)
                .with_validation(&mut s)
                .await
                .unwrap();
            let (_, c) = review
                .visit(&Review::default(), |item| {
                    let Item::Included(row) = item else { panic!() };
                    assert_eq!(row.ordinal, Some(1));
                    assert_eq!(
                        row.validation().err(),
                        Some(if stale {
                            Error::Stale
                        } else {
                            Error::MissingSource
                        })
                    );
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                (c.included, c.unresolved, c.unavailable, c.stale),
                (1, 1, 1, stale as u64)
            );
            assert!(matches!(
                review.visit(
                    &Review::default()
                        .policy(Scope::Activity, Policy::Clean)
                        .unknown(Unknown::Abort),
                    |_| Ok(())
                ),
                Err(ImportError::Validation(Error::Unresolved))
            ));
        }
        for bad in [GOOD.replace("2.03", "1.05"), format!("{GOOD}broken")] {
            let out = dataset(&bad).verify_local(bad.as_bytes(), 1 << 20).unwrap();
            let mut file = Cursor::new(bad.as_bytes());
            assert!(matches!(
                Publication::new(&out, &mut file)
                    .inspection()
                    .with_validation(&mut s)
                    .await,
                Err(ImportError::Structure(_))
            ));
        }
        assert_eq!(s.stats().lookups, 0)
    }
}

#[cfg(feature = "datastore")]
#[tokio::test]
async fn datastore_preserves_original_order_and_parent_scope() {
    use iati_crates::{
        gateway::{Collection, Progress, Record},
        retrieve::reviewed::annotate,
    };
    let bytes=serde_json::to_vec(&json!({"responseHeader":{"status":0},"response":{"numFoundExact":true,"start":0,"numFound":3,"docs":[
        {"id":"1","iati_identifier":ID,"transaction_value":[-4.25],"iati_activities_document_id":"demo","iati_activities_document_hash":REV},
        {"id":"2","iati_identifier":ID,"transaction_value":[7],"iati_activities_document_id":"other","iati_activities_document_hash":REV},
        {"id":"3","iati_identifier":ID,"transaction_value":[0]}
    ]}})).unwrap();
    let page = || {
        Progress::new(Collection::Transaction, 3)
            .unwrap()
            .accept(&bytes, Ok)
            .unwrap()
    };
    let mut s = Session::new(provider, Detail::Full, Default::default());
    let raw = page();
    assert_eq!(s.stats().lookups, 0);
    let out = annotate(page(), &mut s, Review::default()).await.unwrap();
    assert!(out.rows.iter().map(|r| &r.row).eq(&raw.rows));
    assert!(matches!(out.rows[0].row.record, Record::Transaction { .. }));
    assert_eq!(
        out.rows[0].validation().unwrap().attribution(),
        Attribution::IdentifierOnly
    );
    assert_eq!(out.rows[1].validation().err(), Some(Error::SourceMismatch));
    assert_eq!(out.rows[2].validation().err(), Some(Error::MissingSource));
    assert_eq!((out.coverage.unresolved, out.coverage.unavailable), (3, 2));
    let gate = || Review::default().policy(Scope::Activity, Policy::NoCritical);
    let filtered = annotate(page(), &mut s, gate().unknown(Unknown::Exclude))
        .await
        .unwrap();
    assert_eq!((filtered.rows.len(), filtered.excluded.len()), (0, 3));
    assert!(
        annotate(page(), &mut s, gate().unknown(Unknown::Abort))
            .await
            .is_err()
    );
    let docs = annotate(
        page(),
        &mut s,
        Review::default().policy(Scope::Document, Policy::NoCritical),
    )
    .await
    .unwrap();
    assert_eq!(docs.excluded[0].row.id, "1");
    assert_eq!(s.stats().lookups, 2);
}

#[cfg(feature = "quality")]
#[test]
fn normalized_tables_preserve_grain_and_refuse_cross_links() {
    use iati_crates::arrow::quality::{Record, Tables};
    let base = Source {
        version: Some("2.03"),
        ..Source::activity("demo", REV, None)
    };
    let inventory = Inventory::from_complete(base, [Some("bad"), Some(ID)]).unwrap();
    let mut session = Session::new(provider, Detail::Full, Default::default());
    let linked = inventory.link(&session.assess(base).unwrap()).unwrap();
    let a = linked.at(1).unwrap();
    let b = linked.at(2).unwrap();
    let row = |ordinal| Record {
        snapshot: "one",
        dataset: "demo",
        publisher: None,
        source_sha256: None,
        ordinal,
        source: Source {
            identifier: Some(if ordinal == 1 { "bad" } else { ID }),
            ..base
        },
        official: Ok(if ordinal == 1 { &a } else { &b }),
        local: None,
        structural: None,
        scope: Scope::Activity,
        policy: None,
        selection: Selection {
            include: true,
            decision: None,
        },
    };
    let tables = Tables::new(&[row(1), row(2)]).unwrap();
    assert_eq!(
        (
            tables.documents.num_rows(),
            tables.records.num_rows(),
            tables.issues.num_rows(),
            tables.contexts.num_rows()
        ),
        (1, 2, 2, 0)
    );
    assert_eq!(
        tables
            .records
            .column_by_name("group_ordinal")
            .unwrap()
            .null_count(),
        0
    );
    assert!(Tables::new(&[row(1), row(1)]).is_err());
    assert!(
        Tables::new(&[Record {
            official: Ok(&a),
            ..row(2)
        }])
        .is_err()
    );
    let missing = Tables::new(&[Record {
        official: Err(Error::Pending),
        ..row(1)
    }])
    .unwrap();
    assert_eq!(missing.documents.num_rows(), 0);
    let pending = || Record {
        official: Err(Error::Pending),
        ..row(1)
    };
    assert!(matches!(
        Tables::with_policy(&[pending()], Policy::NoErrors, Unknown::Abort),
        Err(iati_crates::arrow::Error::Unresolved)
    ));
    for unknown in [Unknown::Exclude, Unknown::Keep] {
        let gated = Tables::with_policy(&[pending()], Policy::NoErrors, unknown).unwrap();
        for name in [
            "gate_policy",
            "gate_decision",
            "gate_included",
            "unknown_disposition",
        ] {
            assert_eq!(gated.records.column_by_name(name).unwrap().null_count(), 0);
        }
        assert_eq!(
            gated
                .records
                .column_by_name("decision")
                .unwrap()
                .null_count(),
            1
        );
    }
    for scope in [Scope::Document, Scope::Activity] {
        let known = Tables::with_policy(
            &[Record { scope, ..row(1) }],
            Policy::NoCritical,
            Unknown::Abort,
        )
        .unwrap();
        assert_eq!(known.records.num_rows(), 1);
    }
    assert_eq!(
        missing
            .records
            .column_by_name("critical")
            .unwrap()
            .null_count(),
        1
    );
}

#[tokio::test]
async fn the_same_publication_can_have_two_immutable_reports() {
    let mut old: serde_json::Value =
        serde_json::from_slice(&provider(Selector::Id("demo"), Detail::Full).unwrap()).unwrap();
    old["validation_created"] = json!("2026-01-01T00:00:00Z");
    old["report"]["apiVersion"] = json!("before");
    old["report"]["errors"][0]["errors"][0]["errors"][0]["id"] = json!("future.unknown");
    let mut new = old.clone();
    new["validation_created"] = json!("2026-02-01T00:00:00Z");
    new["report"]["apiVersion"] = json!("after");
    new["report"]["valid"] = json!(true);
    new["valid"] = json!(true);
    new["report"]["iati-activities"][0]["valid"] = json!(true);
    new["report"]["summary"] = json!({"critical":0,"warning":1,"error":1,"advisory":0});
    let issue = &mut new["report"]["errors"][0]["errors"][0]["errors"][0];
    issue["severity"] = json!("warning");
    issue["message"] = json!("New definition");
    let mut responses = [old, new].into_iter();
    let mut s = Session::new(
        move |_: Selector<'_>, _: Detail| {
            responses
                .next()
                .map(|v| serde_json::to_vec(&v).unwrap())
                .ok_or(Error::OfflineMiss)
        },
        Detail::Full,
        Default::default(),
    );
    let src = Source::activity("demo", REV, None);
    let first = s.assess(src).unwrap();
    let (saved, pin) = first.evidence().snapshot().unwrap();
    let second = s.refresh(src).await.unwrap();
    assert_ne!(
        first.evidence().response_sha256(),
        second.evidence().response_sha256()
    );
    assert_eq!(second.file_decision(Policy::NoCritical), Decision::Pass);
    assert_eq!(
        second
            .published()
            .report
            .findings()
            .unwrap()
            .next()
            .unwrap()
            .issue
            .message,
        "New definition"
    );
    assert_eq!(s.refresh(src).await.err(), Some(Error::OfflineMiss));
    assert_eq!(s.cached_assessment(src).err(), Some(Error::OfflineMiss));
    let original = Evidence::replay(&saved, pin).unwrap();
    assert_eq!(original.validation_created(), Some("2026-01-01T00:00:00Z"));
    assert_eq!(original.received_at(), first.evidence().received_at());
    assert_eq!(original.snapshot().unwrap(), (saved, pin));
    assert_eq!(
        original.published().report.api_version.as_deref(),
        Some("before")
    );
    let issue = original
        .published()
        .report
        .findings()
        .unwrap()
        .next()
        .unwrap()
        .issue;
    assert_eq!(
        (issue.id.as_str(), issue.level()),
        ("future.unknown", Severity::Critical)
    );
    assert_eq!(first.file_decision(Policy::NoCritical), Decision::Fail);
    assert_eq!(s.stats().lookups, 3);
}
