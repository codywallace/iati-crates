// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Stream a whole publication into three bounded Parquet files.
//!
//! One record is in memory at a time. Output is staged and renamed only after the
//! reader certifies a clean end of input. A failure removes the new directory, so
//! a late error leaves nothing behind and the same command can be run again.
use iati_crates::{
    arrow::relational::{Source, Writer},
    schema,
};
use std::{
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
};
const TABLES: [&str; 3] = ["nodes", "fields", "money"];
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("expected new output directory")?);
    let input = args.next().ok_or("expected an IATI XML file")?;
    let dataset = args.next().unwrap_or_else(|| "example".into());
    let snapshot = args.next().unwrap_or_else(|| "illustration".into());
    // The directory is new, so everything in it is ours to remove after a failure.
    fs::create_dir(&dir)?;
    let written = write(&dir, &input, &dataset, &snapshot);
    if written.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    println!("{} records in {} files", written?, TABLES.len());
    Ok(())
}

fn write(
    dir: &Path,
    input: &str,
    dataset: &str,
    snapshot: &str,
) -> Result<usize, Box<dyn std::error::Error>> {
    let staged = |table: &str| dir.join(format!("{dataset}-{table}.parquet.part"));
    let mut out = Writer::new([
        File::create_new(staged("nodes"))?,
        File::create_new(staged("fields"))?,
        File::create_new(staged("money"))?,
    ])?;
    let mut ordinal = 0;
    let header = schema::visit(
        BufReader::new(File::open(input)?),
        Default::default(),
        |_, record| {
            // Elements from other namespaces are delivered too. They are not records.
            if record.rule().is_none() {
                return Ok(());
            }
            ordinal += 1;
            let source = Source {
                snapshot,
                dataset,
                ordinal,
            };
            let tables = source
                .tables(&record, "en")
                .map_err(|e| schema::Error::new(e.to_string()))?;
            out.write(&tables)
                .map_err(|e| schema::Error::new(e.to_string()))
        },
    )?;
    for file in out.close()? {
        file.sync_all()?;
    }
    for table in TABLES {
        fs::rename(
            staged(table),
            dir.join(format!("{dataset}-{table}.parquet")),
        )?;
    }
    Ok(header.records)
}
