// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Time either streaming or collecting the same deterministic input.
use std::{fs::File, io::BufReader, time::Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let file = args.next().ok_or("missing file")?;
    let mode = args.next();
    if mode.as_deref() == Some("preloaded") {
        let xml = std::fs::read_to_string(&file)?;
        let now = Instant::now();
        let rows = iati_xml::parse_activities(&xml)?;
        let transactions: usize = rows.iter().map(|a| a.transactions.len()).sum();
        println!(
            "{} {} {}",
            rows.len(),
            transactions,
            now.elapsed().as_micros()
        );
        return Ok(());
    }
    let collect = mode.as_deref() == Some("collect");
    for _ in 0..5 {
        let reader = BufReader::new(File::open(&file)?);
        let now = Instant::now();
        let mut rows = iati_xml::activities(reader);
        let count = if collect {
            std::hint::black_box(rows.collect::<Result<Vec<_>, _>>()?).len()
        } else {
            rows.try_fold(0, |n, a| a.map(|_| n + 1))?
        };
        println!("{count} {}", now.elapsed().as_micros());
    }
    Ok(())
}
