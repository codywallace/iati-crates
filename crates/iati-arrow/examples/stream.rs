// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Stream one XML source to native Parquet. Publish the output only at clean EOF.
use iati_arrow::{Occurrence, batch};
use parquet::arrow::ArrowWriter;
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args.next().ok_or("expected XML path")?;
    let output = args.next().ok_or("expected new Parquet path")?;
    let snapshot = args.next().ok_or("expected immutable snapshot ID")?;
    let dataset = args.next().ok_or("expected dataset ID")?;
    if snapshot.trim().is_empty() || dataset.trim().is_empty() {
        return Err("empty snapshot or dataset ID".into());
    }
    let dir = Path::new(&output)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut out = ArrowWriter::try_new(tmp.as_file(), batch(&[], None)?.schema(), None)?;
    let (mut activities, mut flows) = (0_u64, 0_usize);
    for item in iati_xml::open(&input)? {
        let activity = item?;
        activities += 1;
        let mut rows = Occurrence {
            snapshot: &snapshot,
            dataset: &dataset,
            activity_ordinal: activities,
            activity: &activity,
        }
        .rows();
        loop {
            let chunk = rows.by_ref().take(4096).collect::<Vec<_>>();
            if chunk.is_empty() {
                break;
            }
            let record_batch = batch(&chunk, None)?;
            flows += record_batch.num_rows();
            out.write(&record_batch)?;
            if out.in_progress_rows() >= 16384 {
                out.flush()?;
            }
        }
    }
    out.close()?;
    tmp.persist_noclobber(&output)?;
    println!("{activities} activities, {flows} transactions");
    Ok(())
}
