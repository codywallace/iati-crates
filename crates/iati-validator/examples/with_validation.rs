// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Run offline. Only synthetic data in this example are printed.
use iati_validator::{
    DatastoreRow, Detail, LookupBudget, Policy, Result, Selector, Session, Sourced,
};

fn sample(_: Selector<'_>, _: Detail) -> Result<Vec<u8>> {
    Ok(include_bytes!("../tests/data/published.json").to_vec())
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let rows: Vec<DatastoreRow> =
        serde_json::from_slice(include_bytes!("../tests/data/rows.json"))?;
    let mut session = Session::new(sample, Detail::Full, LookupBudget::default());
    for (i, row) in rows.into_iter().enumerate() {
        let checked = row.with_validation(&mut session);
        let receipt = checked.assessment?;
        if i == 0 {
            let doc = receipt.published();
            println!(
                "Document {} · service valid={} · {}",
                doc.registry_name.as_deref().unwrap_or("?"),
                doc.valid,
                doc.report.summary
            );
            println!(
                "NoCritical {:?} · NoErrors {:?}",
                receipt.file_decision(Policy::NoCritical),
                receipt.file_decision(Policy::NoErrors)
            );
            for f in receipt.file_findings()? {
                println!("  File · {} · {}", f.issue.severity, f.issue.message);
            }
        }
        println!(
            "{} · {:?}",
            checked.row.iati_identifier.as_deref().unwrap_or("?"),
            receipt.attribution()
        );
        if let Ok(group) = receipt.identifier_group() {
            for f in group.findings() {
                println!(
                    "  {} · {} · {} · {}",
                    f.issue.severity, f.category, f.issue.id, f.issue.message
                );
                for c in &f.issue.context {
                    if let Some(text) = &c.text {
                        println!("    {text}");
                    }
                }
            }
        }
    }
    println!(
        "{} lookup · {} cache hits",
        session.stats().lookups,
        session.stats().cache_hits
    );
    Ok(())
}
