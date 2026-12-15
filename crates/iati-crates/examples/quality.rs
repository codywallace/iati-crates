// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Reproducible synthetic report controls over the existing financial and
//! full-model fixtures. None of these messages are real publisher findings.
use iati_crates::{
    arrow::quality::{Record, Tables},
    schema::{self, Inspected},
    validation,
    validator::*,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs::File, path::PathBuf, sync::Arc};

struct Sample {
    dataset: &'static str,
    snapshot: &'static str,
    kind: Kind,
    sha: String,
    identifier: String,
    assessment: Result<Assessment>,
    local: Option<validation::Report>,
    structural: Option<schema::Error>,
}
impl Sample {
    fn read(
        snapshot: &'static str,
        dataset: &'static str,
        xml: &str,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let mut identifier = None;
        let mut local = None;
        let mut structural = None;
        let scan = schema::inspect(xml.as_bytes(), Default::default(), |_, item| {
            match item {
                Inspected::Record { node, .. } => {
                    identifier = schema::identifier(&node).map(String::from);
                    local = Some(validation::Validator::default().check(&node));
                }
                Inspected::Rejected {
                    identifier: id,
                    error,
                    ..
                } => {
                    identifier = id;
                    structural = Some(error)
                }
                Inspected::Extension(_) => {}
            }
            Ok(())
        })?;
        assert_eq!(scan.header.records, 1);
        let kind = if scan.header.wrapper == "iati-activities" {
            Kind::Activity
        } else {
            Kind::Organisation
        };
        let mut sample = Self {
            dataset,
            snapshot,
            kind,
            sha: format!("{:x}", Sha256::digest(xml)),
            identifier: identifier.ok_or("no identifier")?,
            assessment: Err(Error::Pending),
            local,
            structural,
        };
        if snapshot != "pending" {
            sample.assessment = sample.synthetic(false);
        }
        Ok(sample)
    }
    fn source(&self) -> Source<'_> {
        Source {
            kind: self.kind,
            version: Some("2.03"),
            ..Source::activity(self.dataset, &self.sha, Some(&self.identifier))
        }
    }
    fn synthetic(&self, critical: bool) -> Result<Assessment> {
        let error = self.dataset != "malaria";
        let fixed = self.snapshot == "corrected";
        let mut issues = vec![
            json!({"id":"demo-code","severity":if critical{"critical"}else if error{"error"}else{"warning"},"message":"Synthetic vocabulary diagnostic","codelist":"Sector","context":[{"lineNumber":12,"columnNumber":4,"text":"first"},{"lineNumber":14,"text":"second"}]}),
            json!({"id":"demo-review","severity":"advisory","message":"Synthetic follow-up","context":[{"text":"third"}]}),
        ];
        if fixed {
            issues.clear()
        }
        let response = json!({"registry_id":self.dataset,"registry_hash":self.sha,"document_url":"https://example.org/synthetic","valid":!critical,
          "report":{"valid":!critical,"fileType":self.kind.file_type(),"iatiVersion":"2.03",
           "summary":{"critical":u8::from(critical),"error":u8::from(!critical&&!fixed&&error),"warning":u8::from(!critical&&!fixed&&!error),"advisory":u8::from(!fixed)},
           "errors":[{"identifier":self.identifier,"errors":[{"category":"example","errors":issues}]}]}});
        let ev = Arc::new(Evidence::parse(&serde_json::to_vec(&response).unwrap())?);
        let source = self.source();
        let inv = Inventory::from_complete(source, [source.identifier])?;
        inv.link(&ev.attach(source)?)?.at(1)
    }
    fn record(&self) -> Record<'_> {
        let source = self.source();
        Record {
            snapshot: self.snapshot,
            dataset: self.dataset,
            ordinal: 1,
            publisher: Some("fixture"),
            source_sha256: Some(&self.sha),
            source,
            official: self.assessment.as_ref().map_err(|e| *e),
            local: self.local.as_ref(),
            structural: self.structural.as_ref(),
            scope: self.kind.into(),
            policy: None,
            selection: Selection {
                include: true,
                decision: None,
            },
        }
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("expected new output directory")?,
    );
    let activity = include_str!("../tests/data/full-activity.xml");
    let mut samples = [
        Sample::read("review", "wwf", include_str!("../tests/data/wwf.xml"))?,
        Sample::read(
            "review",
            "malaria",
            include_str!("../tests/data/malaria.xml"),
        )?,
        Sample::read(
            "example-v2",
            "organisation",
            include_str!("../tests/data/full-organisation.xml"),
        )?,
        Sample::read("example-v2", "activity", activity)?,
        Sample::read(
            "corrected",
            "activity",
            &activity.replace("Education", "Education project"),
        )?,
        Sample::read(
            "pending",
            "activity",
            &activity.replace("code=\"KE\"", "code=\"XX\""),
        )?,
    ];
    // Mutate the input reports, never the exported decisions.
    let mode = std::env::args().nth(2);
    for sample in &mut samples[..2] {
        match mode.as_deref() {
            Some("critical") => sample.assessment = sample.synthetic(true),
            Some("unresolved") => sample.assessment = Err(Error::Pending),
            None | Some("original") => {}
            _ => return Err("expected original, critical or unresolved".into()),
        }
    }
    let unknown = match std::env::args().nth(3).as_deref() {
        None | Some("exclude") => Unknown::Exclude,
        Some("keep") => Unknown::Keep,
        Some("abort") => Unknown::Abort,
        _ => return Err("expected keep, exclude or abort".into()),
    };
    let tables = Tables::with_policy(
        &samples.iter().map(Sample::record).collect::<Vec<_>>(),
        Policy::NoErrors,
        unknown,
    )?;
    std::fs::create_dir(&dir)?;
    let output = |name: &str| File::create_new(dir.join(format!("{name}.parquet")));
    tables.write_parquet([
        output("documents")?,
        output("issues")?,
        output("contexts")?,
        output("records")?,
        output("local")?,
    ])?;
    println!(
        "{} records, {} reports, {} synthetic messages, {} contexts, {} local diagnostics",
        tables.records.num_rows(),
        tables.documents.num_rows(),
        tables.issues.num_rows(),
        tables.contexts.num_rows(),
        tables.local.num_rows()
    );
    Ok(())
}
