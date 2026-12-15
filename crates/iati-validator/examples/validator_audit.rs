// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Read one grouped Existing Report from stdin. Output contains counts, never report text.
use iati_validator::{Evidence, MAX_BYTES, Severity};
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    io::stdin()
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut input)?;
    let doc = Evidence::parse(&input)?;
    let p = doc.published();
    let r = &p.report;
    let mut counts = [0usize; 5];
    let mut contexts = 0;
    let mut file = 0;
    if let Ok(entries) = r.findings() {
        for f in entries {
            file += usize::from(f.is_file());
            contexts += f.issue.context.len();
            counts[match f.issue.level() {
                Severity::Critical => 0,
                Severity::Error => 1,
                Severity::Warning => 2,
                Severity::Advisory => 3,
                Severity::Unknown => 4,
            }] += 1;
        }
    }
    let input_value = serde_json::from_slice::<serde_json::Value>(&input)?;
    let same = serde_json::to_value(p)? == input_value;
    println!(
        "{}",
        serde_json::json!({
            "valid": p.valid, "status":format!("{:?}",doc.status()), "integrity":format!("{:?}",doc.integrity()),
            "groups":r.groups().ok().map(|a|a.len()), "counts":counts,"contexts":contexts,
            "file":file, "fields_equal":same
        })
    );
    Ok(())
}
