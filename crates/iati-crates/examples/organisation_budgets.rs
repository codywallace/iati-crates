// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Exact-period, native-currency headers. No Validator or rate provider.
use iati_crates::schema::{self, Inherited, v203::Organisation};
use std::{
    fs::File,
    io::{BufRead, BufReader},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (xml, dataset, revision): (Box<dyn BufRead>, &str, &str) = match args.as_slice() {
        [] => (
            Box::new(&include_bytes!("../tests/data/zambia-2.03.xml")[..]),
            "demo",
            "v1",
        ),
        [path, id, rev] if !id.is_empty() && !rev.is_empty() => {
            (Box::new(BufReader::new(File::open(path)?)), id, rev)
        }
        _ => return Err("expected [organisation.xml dataset immutable-revision]".into()),
    };
    // Stage only the matches until the strict reader confirms the complete document.
    let mut answers = Vec::new();
    let mut ordinal = 0;
    let header = schema::visit(xml, Default::default(), |_, node| {
        if node.rule().is_none() {
            return Ok(()); // Foreign wrapper extension.
        }
        let org = Organisation::get(&node)
            .ok_or_else(|| schema::Error::new("expected 2.03 organisation"))?;
        ordinal += 1;
        let context = Inherited::default().at(&node);
        for (position, budget) in org.country_budgets_for("ZM", "2027-01-01", "2027-12-31") {
            let value = budget.value();
            let currency = context.currency(value.node()).unwrap_or("unknown");
            let origin = if value.attr_currency().is_some() {
                "explicit"
            } else if context.default_currency.is_some() {
                "inherited"
            } else {
                "missing"
            };
            let status = match budget.effective_status() {
                "1" => "indicative",
                "2" => "committed",
                _ => "unknown",
            };
            answers.push(format!(
                "{dataset}@{revision} record {ordinal} budget {position} | {} via {} | ZM 2027-01-01..2027-12-31 | {currency} {} ({origin}) | status {} ({status}) | value-date {}",
                org.organisation_identifier().text().map_or("(unavailable)", |s| s.as_str()), org.reporting_org().attr_ref().as_str(),
                value.text().as_str(), budget.attr_status().map_or("omitted", |s| s.as_str()),
                value.attr_value_date().as_str()
            ));
        }
        Ok(())
    })?;
    if header.records != ordinal || ordinal == 0 {
        return Err("expected organisation records".into());
    }
    if answers.is_empty() {
        println!("No matching ZM 2027 calendar-year budget reported");
    }
    for answer in answers {
        println!("{answer}");
    }
    Ok(())
}
