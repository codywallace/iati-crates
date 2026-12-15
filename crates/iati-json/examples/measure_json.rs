// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args().nth(1).ok_or("missing file")?;
    for _ in 0..5 {
        let start = std::time::Instant::now();
        let mut n = 0;
        iati_json::visit(std::fs::File::open(&file)?, iati_json::Shape::Array, |_| {
            n += 1;
            Ok(())
        })?;
        println!("{n} {}", start.elapsed().as_micros());
    }
    Ok(())
}
