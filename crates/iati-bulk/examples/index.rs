// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Inspect a pinned BDS datasets-full index without any network access.
use iati_bulk::Index;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("expected index JSON path")?;
    let index = Index::parse(&std::fs::read(path)?)?;
    let registered = index.datasets().len();
    let cached = index.cached();
    let stale = index.datasets().iter().filter(|d| d.stale()).count();
    println!(
        "{} {} registered {registered} cached {cached} unavailable {} stale {stale}",
        index.index_created,
        index.digest(),
        registered - cached
    );
    Ok(())
}
