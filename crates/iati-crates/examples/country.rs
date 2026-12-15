// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Conservative country selection on a small, synthetic IATI 2.03 publication.
use iati_crates::{
    TxType, decimal,
    fx::Snapshot,
    schema::{self, v203},
    transform::{Amount, Totals},
    xml,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_bytes!("../tests/data/country.xml");
    let root = schema::parse(&source[..], Default::default())?;
    let doc = v203::Activities::get(&root).ok_or("expected a 2.03 activity file")?;
    let rates = Snapshot::read(&include_bytes!("../tests/data/rates.json")[..])?;
    let usd = "USD".parse()?;
    let query = Totals::new()
        .only(TxType::Disbursement)
        .by_transaction_year()
        .in_currency(&usd, &rates);
    let mut direct = query.accumulator()?;
    let mut review = query.accumulator()?;

    for activity in doc.iati_activity() {
        // Restrict this example to activity-level country matches.
        let Some(zambia) = activity
            .recipient_country()
            .find(|r| r.attr_code().as_str() == "ZM")
        else {
            continue;
        };
        let share = zambia
            .attr_percentage()
            .map(|p| decimal(p.as_str()))
            .transpose()?;
        let exclusive = activity.recipient_country().count() == 1
            && share.is_none_or(|p| p == 100.into())
            && activity.recipient_region().next().is_none()
            && activity
                .transaction()
                .all(|t| t.recipient_country().is_none() && t.recipient_region().is_none());
        let bucket = if exclusive { &mut direct } else { &mut review };
        bucket.push(&xml::from_schema(activity.node())?)?;
    }

    for (label, bucket) in [("ZM only", direct), ("Pending allocation", review)] {
        let report = bucket.finish()?.require_complete()?;
        match report.amount_at(Some((2020, 0)), TxType::Disbursement, &usd) {
            Some(Amount::Converted(net)) => println!("{label} · 2020 · USD {}", net.text(2)?),
            None => println!("{label} · 2020 · no matching disbursements"),
            _ => return Err("expected converted disbursements".into()),
        }
    }
    Ok(())
}
