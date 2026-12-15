// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Two complete synthetic publications and offline report replay.
use iati_crates::{
    Publication, Review, bulk::Dataset, publication::Item, schema, validation, validator::*,
};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::io::Cursor;
#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    for (dataset, kind, xml) in [
        (
            "activity",
            Kind::Activity,
            include_str!("../tests/data/full-activity.xml"),
        ),
        (
            "organisation",
            Kind::Organisation,
            include_str!("../tests/data/full-organisation.xml"),
        ),
    ] {
        // These controls have no generated-datetime. For real data use the
        // original full BDS index and the Outcome returned by a verified sync.
        let hash = format!("{:x}", Sha1::digest(xml));
        let meta: Dataset = serde_json::from_value(json!({
            "id":dataset,"short_name":dataset,"reporting_org_id":"fixture","reporting_org_short_name":"demo",
            "last_known_good_dataset":{"hash":hash,"hash_excluding_generated_timestamp":hash,"cached_dataset_xml_url":"https://example.org/demo"}
        }))?;
        let mut input = Cursor::new(xml.as_bytes());
        let source = meta.verify_local(xml.as_bytes(), 1 << 20)?;
        let id = if kind == Kind::Activity {
            "GB-CHC-999999-01"
        } else {
            "GB-CHC-999999"
        };
        let body = serde_json::to_vec(
            &json!({"registry_id":dataset,"registry_hash":hash,"document_url":"https://example.org/demo","valid":true,
            "report":{"valid":true,"fileType":kind.file_type(),"iatiVersion":"2.03",
             (kind.file_type()):[{"index":0,"identifier":id,"valid":true}],
             "summary":{"critical":0,"error":0,"warning":1,"advisory":0},
             "errors":[{"identifier":id,"errors":[{"category":"demo","errors":[{"id":"example","severity":"warning","message":"Review this code","codelist":"Country","context":[{"lineNumber":2,"columnNumber":1,"text":"fixture"}]}]}]}]}}),
        )?;
        let (saved, pin) = Evidence::parse(&body)?.snapshot()?;
        let mut offline = Session::new(Offline, Detail::Full, Default::default());
        offline.seed(Evidence::replay(&saved, pin)?)?;
        let mut enriched = Publication::new(&source, &mut input)
            .with_validation(&mut offline)
            .await?;
        let policy = Review::default()
            .policy(kind.into(), Policy::NoCritical)
            .unknown(Unknown::Abort);
        let (scan, stats) = enriched.visit(&policy, |item| {
            if let Item::Included(row) = item {
                let a = row
                    .validation()
                    .map_err(|e| schema::Error::new(e.to_string()))?;
                let local = validation::Validator::default().check(&row.row);
                println!(
                    "{dataset} file {} record {:?} schema {:?} local errors {}",
                    a.published().report.summary,
                    a.summary(),
                    a.schema_status(),
                    local.errors
                );
                for f in a.issues() {
                    println!(
                        "{} {} {} {} {:?}",
                        f.issue.severity, f.issue.id, f.category, f.issue.message, f.issue.codelist
                    );
                    for c in &f.issue.context {
                        println!("{:?} {:?} {:?}", c.line_number, c.column_number, c.text)
                    }
                }
            }
            Ok(())
        })?;
        assert_eq!(
            (
                stats.included,
                stats.unresolved,
                scan.rejected,
                offline.stats().lookups
            ),
            (1, 0, 0, 0)
        );
    }
    Ok(())
}
