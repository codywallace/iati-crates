// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "schema")]
use iati_crates::schema::{self, Inherited, v203::Organisation};
const XML: &str = include_str!("data/zambia-2.03.xml");

#[test]
fn native_headers_and_partial_lines_are_distinct() {
    let root = schema::parse(XML.as_bytes(), Default::default()).unwrap();
    let node = root.child("iati-organisation").unwrap();
    let org = Organisation::get(node).unwrap();
    let ctx = Inherited::default().at(node);
    let mut matches = org.country_budgets_for("ZM", "2027-01-01", "2027-12-31");
    let (index, b) = matches.next().unwrap();
    assert_eq!(index, 1);
    assert!(matches.next().is_none());
    assert_eq!(
        org.country_budgets_for("ZM", "2028-01-01", "2028-12-31")
            .count(),
        0
    );
    assert_eq!(b.effective_status(), "2");
    assert_eq!(b.value().text().as_str(), "250000.00");
    assert_eq!(b.value().attr_value_date().as_str(), "2026-10-01");
    assert!(b.value().attr_currency().is_none());
    assert_eq!(ctx.currency(b.value().node()), Some("USD"));
    let lines = b
        .budget_line()
        .map(|line| {
            let v = line.value();
            assert_eq!(ctx.currency(v.node()), Some("USD"));
            (
                line.attr_ref().unwrap().as_str(),
                v.text().as_str(),
                v.attr_currency().is_some(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        [("ZM-01", "75000.00", false), ("ZM-02", "75000.00", true)]
    );
    assert_eq!(
        org.recipient_region_budget()
            .next()
            .unwrap()
            .value()
            .attr_currency()
            .unwrap()
            .as_str(),
        "EUR"
    );
    assert_eq!(
        org.total_expenditure()
            .next()
            .unwrap()
            .value()
            .text()
            .as_str(),
        "760000.00"
    );
    assert_eq!(
        org.total_budget().next().unwrap().value().text().as_str(),
        "1000000.00"
    );
    assert_eq!(
        org.recipient_org_budget()
            .next()
            .unwrap()
            .value()
            .text()
            .as_str(),
        "80000.00"
    );
    assert!(node.child("transaction").is_none());
}

#[test]
fn overlapping_periods_zero_and_repeated_ids_do_not_collapse() {
    let start = XML.find("<recipient-country-budget").unwrap();
    let end =
        XML.find("</recipient-country-budget>").unwrap() + "</recipient-country-budget>".len();
    let header = &XML[start..end];
    let zero = header
        .replace("250000.00", "0.00")
        .replace(" status=\"2\"", "");
    let fiscal = zero
        .replace("2027-01-01", "2027-04-01")
        .replace("2027-12-31", "2028-03-31");
    let input = XML.replace(header, &format!("{fiscal}{header}{zero}"));
    let org = &input
        [input.find("<iati-organisation ").unwrap()..input.find("</iati-organisations>").unwrap()];
    let both = input.replace(org, &org.repeat(2));
    for revision in ["v1", "v2"] {
        let root = schema::parse(both.as_bytes(), Default::default()).unwrap();
        let mut records = 0;
        for node in root.named("iati-organisation") {
            records += 1;
            let o = Organisation::get(node).unwrap();
            assert_eq!(o.recipient_country_budget().count(), 3);
            let values = o
                .country_budgets_for("ZM", "2027-01-01", "2027-12-31")
                .map(|(n, b)| {
                    (
                        n,
                        b.value().text().as_str(),
                        b.attr_status().is_some(),
                        b.effective_status(),
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(
                values,
                [(2, "250000.00", true, "2"), (3, "0.00", false, "1")]
            );
            #[cfg(feature = "analytics")]
            {
                use iati_crates::arrow::relational::Source;
                let t = Source {
                    snapshot: revision,
                    dataset: "demo",
                    ordinal: records,
                }
                .tables(node, "en")
                .unwrap();
                assert_eq!(t.money.num_rows(), 14);
                assert_eq!(t.money.column_by_name("field_id").unwrap().null_count(), 0);
            }
        }
        assert_eq!(records, 2, "{revision}");
    }
    assert!(
        schema::parse(
            XML.replace("<period-start iso-date=\"2027-01-01\"/>", "")
                .as_bytes(),
            Default::default()
        )
        .is_err()
    );
}
