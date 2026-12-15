// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Two offline publications. Preserve plans, annual accounts and actual flows separately.
use iati_crates::{
    codelists::{List, Version},
    fx::Snapshot,
    json::full,
    schema::{
        self, v203,
        validation::{Mode, Validator},
    },
    transform, xml,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = schema::parse(
        &include_bytes!("../tests/data/full-activity.xml")[..],
        Default::default(),
    )?;
    let rates = Snapshot::read(&include_bytes!("../tests/data/rates.json")[..])?;
    let usd = "USD".parse()?;
    let validator = Validator {
        as_of: Some("2025-01-01".parse()?),
        ..Default::default()
    };
    for a in v203::Activities::get(&root)
        .ok_or("expected 2.03")?
        .iati_activity()
    {
        let report = validator.check(a.node());
        if !report.accepts(Mode::Strict) {
            return Err(format!("{report:?}").into());
        }
        let id = a.iati_identifier().text().as_str();
        for result in a.result() {
            for indicator in result.indicator() {
                for actual in indicator.period().flat_map(|period| period.actual()) {
                    if let Some(value) = actual.attr_value() {
                        println!("{id} actual {}", value.as_str());
                    }
                }
            }
        }
        for budget in a.budget() {
            println!("{id} budget {}", budget.value().text().as_str());
        }
        for tx in a.transaction() {
            let raw = tx.transaction_type().attr_code().as_str();
            println!(
                "{id} {} {}",
                List::TransactionType
                    .label(Version::V203, raw, "en")
                    .unwrap_or(raw),
                tx.value().text().as_str()
            );
        }
        let encoded = full::encode(a.node())?;
        let decoded = full::decode(&encoded, Default::default())?;
        let activity = xml::from_schema(&decoded)?;
        let total = transform::disbursements_in(&activity, &usd, &rates)?;
        println!("{id} net disbursements USD {}", total.text(2)?);
    }
    let root = schema::parse(
        &include_bytes!("../tests/data/full-organisation.xml")[..],
        Default::default(),
    )?;
    for org in v203::Organisations::get(&root)
        .ok_or("expected 2.03")?
        .iati_organisation()
    {
        for budget in org.total_budget() {
            println!("Organisation budget {}", budget.value().text().as_str());
        }
        for spent in org.total_expenditure() {
            println!("Expenditure {}", spent.value().text().as_str());
        }
    }
    Ok(())
}
