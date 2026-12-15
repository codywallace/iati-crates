// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_crates::{transform, xml};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "activities.xml".into());
    for row in xml::open(path)? {
        let a = row?;
        let report = transform::native_totals(&a)?;
        println!("{} {:?}", a.iati_identifier, report);
    }
    Ok(())
}
