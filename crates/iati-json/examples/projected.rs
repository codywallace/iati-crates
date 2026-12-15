// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Read one extracted nested activity payload from standard input.
use std::io::Read;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    for a in iati_json::datastore::projected(&input)? {
        println!("{}", iati_json::financial_json(&a)?);
    }
    Ok(())
}
