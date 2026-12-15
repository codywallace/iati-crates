// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Offline value-date pricing from a pinned monthly rate snapshot.
use iati_crates::{TxType, fx::Snapshot, transform::Totals, xml};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let xml_path = args.next().ok_or("expected XML path")?;
    let rates = Snapshot::open(args.next().ok_or("expected rates.json")?)?;
    let target = args.next().unwrap_or_else(|| "USD".into()).parse()?;
    let totals = Totals::new()
        .only(TxType::Disbursement)
        .in_currency(&target, &rates);
    for item in xml::open(xml_path)? {
        let activity = item?;
        let report = totals.for_activity(&activity)?.require_complete()?;
        let selected = report.coverage().selected;
        if selected == 0 {
            println!("{} no disbursements", activity.iati_identifier);
        } else if let Some(iati_crates::transform::Amount::Converted(units)) =
            report.groups.values().next()
        {
            println!(
                "{} {} {} ({} disbursements)",
                activity.iati_identifier,
                target,
                units.text(2)?,
                selected
            );
        } else {
            return Err("expected a single valued disbursement group".into());
        }
    }
    Ok(())
}
