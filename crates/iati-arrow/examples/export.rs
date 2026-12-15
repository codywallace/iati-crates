// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_arrow::{Occurrence, write_parquet};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(
        args.next()
            .ok_or("provide a directory with rates.json and XML")?,
    );
    let out = args.next().ok_or("provide a Parquet output path")?;
    let rates = iati_fx::Snapshot::open(dir.join("rates.json"))?;
    let mut inputs = vec![];
    for dataset in ["malaria", "wwf"] {
        for (n, r) in iati_xml::open(dir.join(format!("{dataset}.xml")))?.enumerate() {
            inputs.push((dataset, n as u64 + 1, r?))
        }
    }
    let rows = inputs.iter().flat_map(|(dataset, ordinal, a)| {
        Occurrence {
            snapshot: "review",
            dataset,
            activity_ordinal: *ordinal,
            activity: a,
        }
        .rows()
    });
    let temp = tempfile::NamedTempFile::new_in(
        std::path::Path::new(&out)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new(".")),
    )?;
    let n = write_parquet(temp.as_file(), rows, 64, Some((&"USD".into(), &rates)))?;
    temp.persist_noclobber(out)?;
    println!("{n} transactions");
    Ok(())
}
