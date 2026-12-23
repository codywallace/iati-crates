// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Offline inventory and transactional parse audit. Never extracts ZIP entries.
use iati_bulk::{Scope, Snapshot};
use std::collections::BTreeMap;
use std::io::BufReader;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let snapshot = Snapshot::open(args.next().ok_or("expected ZIP path")?)?;
    let mut inventory = BTreeMap::new();
    let legacy = std::env::var_os("IATI_INCLUDE_LEGACY").is_some();
    let audit = snapshot.verify_with(|d, file| {
        let opts = iati_xml::Options {
            strict: true,
            legacy,
            source: d.id.clone(),
            ..Default::default()
        };
        let mut rows = iati_xml::records(BufReader::with_capacity(65536, file), opts);
        let (mut acts, mut tx, mut orgs) = (0, 0, 0);
        let mut reason = None;
        for r in &mut rows {
            match r {
                Ok(iati_xml::Record::Activity(a)) => {
                    acts += 1;
                    tx += a.transactions.len()
                }
                Ok(iati_xml::Record::Organisation(_)) => orgs += 1,
                // Records are only left out when `Options::recover` is set.
                Ok(iati_xml::Record::Omitted(_)) => {}
                Err(e) => {
                    reason = Some(e.to_string());
                    acts = 0;
                    tx = 0;
                    orgs = 0;
                    break;
                }
            }
        }
        let unnamed = if rows.document().complete {
            rows.document().unnamed_organisations
        } else {
            0
        };
        inventory.insert(d.id.clone(), (acts, tx, orgs, reason, unnamed));
        Ok(())
    })?;
    let mut roots = BTreeMap::new();
    for o in &audit.outcomes {
        if !matches!(
            o.status,
            iati_bulk::Status::Verified | iati_bulk::Status::Unavailable
        ) {
            inventory.insert(
                o.id.clone(),
                (0, 0, 0, Some(format!("archive {:?}", o.status)), 0),
            );
        }
        *roots.entry((&o.root, &o.version)).or_insert(0) += 1
    }
    let totals = inventory
        .values()
        .fold((0, 0, 0, 0), |(a, b, c, e), (x, y, z, w, _)| {
            (a + x, b + y, c + z, e + usize::from(w.is_some()))
        });
    println!(
        "index {} {} archive {:?} members {} registered {} unavailable {} stale {} audit {}",
        audit.index_created,
        audit.index_sha256,
        audit.archive_sha256,
        audit.members,
        audit.outcomes.len(),
        audit.unavailable(),
        audit.outcomes.iter().filter(|o| o.stale).count(),
        audit.digest()?
    );
    println!("roots {roots:?}");
    println!(
        "accepted activities {} transactions {} organisations {} unsupported or invalid files {}",
        totals.0, totals.1, totals.2, totals.3
    );
    println!(
        "organisation records with empty names {}",
        inventory.values().map(|row| row.4).sum::<usize>()
    );
    if let Some(path) = args.next() {
        use std::io::Write;
        let mut w = std::io::BufWriter::new(std::fs::File::create_new(path)?);
        serde_json::to_writer(&mut w, &(&audit, &inventory))?;
        w.flush()?;
    }
    audit.require_complete(Scope::Cached)?;
    Ok(())
}
