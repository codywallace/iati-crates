// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Export independent full-model occurrences for the Polars and PostgreSQL example.
use iati_crates::{arrow::relational::Source, schema};
use std::{fs::File, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("expected new output directory")?,
    );
    std::fs::create_dir(&dir)?;
    if let Some(file) = std::env::args_os().nth(2) {
        let dataset = std::env::args().nth(3).unwrap_or_else(|| "loans".into());
        let snapshot = std::env::args()
            .nth(4)
            .unwrap_or_else(|| "illustration".into());
        let doc = schema::parse(
            std::io::BufReader::new(File::open(file)?),
            Default::default(),
        )?;
        for (index, record) in doc
            .named("iati-activity")
            .chain(doc.named("iati-organisation"))
            .enumerate()
        {
            let tables = Source {
                snapshot: &snapshot,
                dataset: &dataset,
                ordinal: index as u64 + 1,
            }
            .tables(record, "en")?;
            let out = |name: &str| File::create_new(dir.join(format!("{index}-{name}.parquet")));
            tables.write_parquet([out("nodes")?, out("fields")?, out("money")?])?;
        }
        return Ok(());
    }
    for (dataset, xml) in [
        ("activity", include_str!("../tests/data/full-activity.xml")),
        (
            "organisation",
            include_str!("../tests/data/full-organisation.xml"),
        ),
    ] {
        let doc = schema::parse(xml.as_bytes(), Default::default())?;
        let record = doc.children().next().ok_or("empty document")?;
        let tables = Source {
            snapshot: "example-v2",
            dataset,
            ordinal: 1,
        }
        .tables(record, "en")?;
        let output = |name: &str| File::create_new(dir.join(format!("{dataset}-{name}.parquet")));
        tables.write_parquet([output("nodes")?, output("fields")?, output("money")?])?;
    }
    Ok(())
}
