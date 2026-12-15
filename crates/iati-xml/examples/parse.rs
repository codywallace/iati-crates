// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for item in iati_xml::activities(std::io::stdin().lock()) {
        println!("{}", serde_json::to_string(&item?)?);
    }
    Ok(())
}
