// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Bounded existing-report and Datastore GETs. No raw service output.
#![cfg(all(
    feature = "datastore",
    feature = "bulk",
    feature = "schema",
    feature = "validator-http"
))]
use iati_crates::{Datastore, Publication, Review, bulk::Dataset, publication::Item, validator::*};
use std::{
    fs::File,
    io::{Cursor, Read},
};
#[tokio::test]
#[ignore = "run scripts/validator_live.py --live ARCHIVE"]
async fn gateway_reports() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut key = String::new();
    std::io::stdin().read_to_string(&mut key)?;
    let datastore = Datastore::new(&key);
    let client = Client::new(&key)?;
    let mut session = client
        .clone()
        .session(Detail::Full, LookupBudget::default());
    let mut archive = zip::ZipArchive::new(File::open(std::env::var("SOURCE_ARCHIVE")?)?)?;
    let index = iati_crates::bulk::Index::parse(&{
        let mut bytes = Vec::new();
        archive
            .by_name("iati-data/datasets-full.json")?
            .take(128 << 20)
            .read_to_end(&mut bytes)?;
        bytes
    })?;
    for (n, (id, expected, retained)) in [
        ("6aa73716-4b4e-4eff-a7e6-c1ce769fcb43", 5, 5),
        ("eec2f0d3-7224-9340-c7ca-697d00ea899f", 3, 2),
        ("142e0105-f2b6-4b9b-bf74-397088797fd3", 1, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let d: &Dataset = index
            .datasets()
            .iter()
            .find(|d| d.id == id)
            .ok_or("dataset")?;
        let mut data = Vec::new();
        archive
            .by_name(&d.member())?
            .take(2 << 20)
            .read_to_end(&mut data)?;
        let out = d.verify_local(data.as_slice(), 2 << 20)?;
        let mut reader = Cursor::new(data);
        let mut publication = Publication::new(&out, &mut reader)
            .inspection()
            .with_validation(&mut session)
            .await?;
        let ev = publication.report()?.evidence();
        assert_eq!(ev.integrity(), Integrity::Consistent);
        let (bytes, sha) = ev.snapshot()?;
        let replay = Evidence::replay(&bytes, sha)?;
        assert_eq!(replay.origin(), Origin::Gateway);
        assert_eq!(ev.response_sha256(), replay.response_sha256());
        if n == 0 {
            let summary = client.get(Selector::Id(id), Detail::Summary).await?;
            assert_eq!(summary.published().report.detail(), Detail::Summary);
            assert_eq!(
                summary.published().registry_hash,
                ev.published().registry_hash
            );
            assert_eq!(
                summary.published().report.summary,
                ev.published().report.summary
            );
            assert_eq!(ev.status(), Status::Error);
        }
        let scope = if n == 2 {
            Scope::Organisation
        } else {
            Scope::Activity
        };
        let policy = Review::default()
            .policy(scope, Policy::NoCritical)
            .unknown(Unknown::Abort);
        let mut kept = std::collections::BTreeSet::new();
        let (scan, cov) = publication.visit(&policy, |item| {
            match item {
                Item::Included(row) => {
                    let a = row.validation().unwrap();
                    if n == 1 {
                        assert_eq!(a.schema_status(), Some(true))
                    }
                    assert!(kept.insert(a.identifier().unwrap().to_owned()));
                }
                Item::Rejected { diagnostic, .. } => {
                    let a = diagnostic.validation().unwrap();
                    assert_eq!(a.schema_status(), Some(false));
                    assert!(a.summary().critical > 0);
                }
                _ => {}
            }
            Ok(())
        })?;
        assert_eq!((scan.header.records, scan.accepted()), (expected, retained));
        assert_eq!((cov.included, cov.unresolved), (retained as u64, 0));
        let (_, doc) = publication.visit(
            &Review::default().policy(Scope::Document, Policy::NoCritical),
            |_| Ok(()),
        )?;
        assert_eq!(doc.included, if n == 1 { 0 } else { expected as u64 });
        println!("verified bulk {n} records {expected} included {retained}");
        if n == 2 {
            continue;
        }
        let before = session.stats();
        let rows = datastore.activities().document(id).fetch().await?;
        assert_eq!(before, session.stats());
        assert_eq!(
            rows.iter()
                .map(|r| r.iati_identifier.clone())
                .collect::<std::collections::BTreeSet<_>>(),
            kept
        );
        let enriched = datastore
            .activities()
            .document(id)
            .page_size(2)
            .with_validation(&mut session)
            .inventory(publication.inventory()?)
            .fetch()
            .await?;
        assert!(enriched.rows.iter().map(|r| &r.row).eq(rows.iter()));
        assert_eq!(enriched.coverage.unresolved, 0);
        assert_eq!(session.stats().lookups, before.lookups);
        if n == 1 {
            assert!(
                enriched
                    .rows
                    .iter()
                    .all(|r| r.validation().unwrap().schema_status() == Some(true))
            );
        } else {
            assert!(
                enriched
                    .rows
                    .iter()
                    .any(|r| r.validation().unwrap().summary().error > 0)
            );
            let hit = enriched
                .rows
                .iter()
                .find(|r| r.validation().unwrap().summary().error > 0)
                .unwrap();
            let single = datastore
                .activity(&hit.row.iati_identifier)
                .document(id)
                .with_validation(&mut session)
                .fetch()
                .await?;
            assert_eq!(
                single.rows[0].validation()?.attribution(),
                Attribution::IdentifierOnly
            );
            assert_eq!(single.rows[0].validation()?.summary().error, 1);
            for q in [datastore.transactions(), datastore.budgets()] {
                let mut pager = q
                    .document(id)
                    .page_size(2)
                    .with_validation(&mut session)
                    .pager()?;
                let batch = pager.next_page(Ok).await?.ok_or("page")?;
                assert!(!batch.rows.is_empty());
                for r in batch.rows {
                    assert_eq!(r.validation()?.published().registry_id, id);
                }
            }
        }
        println!("verified datastore {n} matched {retained}");
    }
    assert_eq!(session.stats().lookups, 3);
    println!(
        "verified requests {} hits {}",
        session.stats().lookups,
        session.stats().cache_hits
    );
    Ok(())
}
