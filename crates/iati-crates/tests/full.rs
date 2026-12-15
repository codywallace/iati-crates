// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(all(feature = "finance", feature = "validation", feature = "full-json"))]
use iati_crates::{
    TxType,
    fx::Snapshot,
    json::full,
    schema::{
        self, v203,
        validation::{Layer, Mode, Validator},
    },
    transform, xml,
};
const INPUT: &str = include_str!("data/full-activity.xml");
fn parse(s: &str) -> schema::Node {
    schema::parse(s.as_bytes(), Default::default()).unwrap()
}
fn policy() -> Validator<'static> {
    Validator {
        as_of: Some("2025-01-01".parse().unwrap()),
        ..Default::default()
    }
}
#[test]
fn checked_projection() {
    let root = parse(INPUT);
    let activity = root.child("iati-activity").unwrap();
    let v = v203::Activity::get(activity).unwrap();
    assert_eq!(v.sector().count(), 2);
    let mut titles = vec![];
    activity.walk(|n, c| {
        if n.rule()
            .is_some_and(|r| r.path.ends_with("/iati-activity/title/narrative"))
        {
            titles.push(c.language.unwrap())
        }
    });
    assert_eq!(titles, ["en", "fr"]);
    let report = policy().check(&root);
    assert!(
        report.accepts(Mode::Strict) && report.fully_checked(),
        "{report:?}"
    );
    let a = xml::from_schema(activity).unwrap();
    assert_eq!(
        a,
        xml::activities(INPUT.as_bytes()).next().unwrap().unwrap()
    );
    let opts = xml::Options {
        strict: true,
        extended: true,
        ..Default::default()
    };
    let extended = xml::from_schema_with(activity, &opts).unwrap();
    assert_eq!(extended.details.planned.len(), 2);
    assert_eq!(extended.details.results[0].indicators, 1);
    assert_eq!(extended.transactions.len(), 2);
    assert_eq!(
        extended,
        xml::with_options(INPUT.as_bytes(), opts)
            .next()
            .unwrap()
            .unwrap()
    );
    let json = full::encode(activity).unwrap();
    let back = full::decode(&json, Default::default()).unwrap();
    assert_eq!(a, xml::from_schema(&back).unwrap());
    let rates = Snapshot::read(&include_bytes!("data/rates.json")[..]).unwrap();
    let usd = "USD".parse().unwrap();
    let units = transform::disbursements_in(&a, &usd, &rates).unwrap();
    let report = transform::Totals::new()
        .only(TxType::Disbursement)
        .by_transaction_year()
        .in_currency(&usd, &rates)
        .for_activity(&a)
        .unwrap()
        .require_complete()
        .unwrap();
    assert_eq!(report.groups.len(), 1);
    assert_eq!(report.coverage().converted, 1);
    assert_eq!(report.coverage().identity, 1);
    let quote = rates
        .value(
            &a.transactions[0],
            a.default_currency.as_ref(),
            &usd,
            Default::default(),
        )
        .unwrap();
    let mut expect = quote.units;
    expect.add(
        &rates
            .value(
                &a.transactions[1],
                a.default_currency.as_ref(),
                &usd,
                Default::default(),
            )
            .unwrap()
            .units,
    );
    assert_eq!(units, expect);
    let org = parse(include_str!("data/full-organisation.xml"));
    let record = org.child("iati-organisation").unwrap();
    let report = policy().check(record);
    assert!(report.accepts(Mode::Strict), "{report:?}");
    assert!(xml::from_schema(record).is_err());
}
#[test]
fn layers() {
    let raw = INPUT
        .replace("11110", "bad")
        .replace(
            "percentage=\"60\"",
            "percentage=\"60.000000000000000000000000000001\"",
        )
        .replace(
            "100.00</value>",
            "100.00000000000000000000000000001</value>",
        )
        .replace("2020-12-31", "2022-12-31");
    let n = parse(&raw);
    let diagnostics = policy().check(&n);
    assert!(diagnostics.accepts(Mode::Permissive) && !diagnostics.accepts(Mode::Strict));
    for layer in [Layer::Business, Layer::Financial, Layer::Codelist] {
        assert!(
            diagnostics
                .issues
                .iter()
                .any(|i| i.layer == layer && i.offset.is_some()),
            "{diagnostics:?}"
        );
    }
    for code in ["2.1.2", "7.5.3", "amount", "unknown"] {
        assert!(
            diagnostics.issues.iter().any(|i| i.code == code),
            "{diagnostics:?}"
        );
    }
    assert!(xml::from_schema(n.child("iati-activity").unwrap()).is_err());
    let tiny = Validator {
        limit: 0,
        ..policy()
    }
    .check(&n);
    assert!(!tiny.accepts(Mode::Strict) && tiny.issues.is_empty() && tiny.omitted > 0);
    let future = parse(&INPUT.replace("2020-01-03", "2030-01-03"));
    assert!(
        policy()
            .check(&future)
            .issues
            .iter()
            .any(|i| i.code == "11.2.1")
    );
}
#[test]
fn inherited_language_survives_detachment() {
    let raw = INPUT
        .replace("version=\"2.03\"", "version=\"2.03\" xml:lang=\"es\"")
        .replace("xml:lang=\"en\" ", "");
    let projected = xml::activities(raw.as_bytes()).next().unwrap().unwrap();
    schema::visit(raw.as_bytes(), Default::default(), |_, a| {
        assert_eq!(a.inherited_language(), Some("es"));
        assert_eq!(a.attribute("xml:lang"), None);
        let b = full::decode(&full::encode(&a)?, Default::default())?;
        assert_eq!(xml::from_schema(&b).unwrap(), projected);
        Ok(())
    })
    .unwrap();
}
#[test]
fn financial_regressions_pass_through_qualified_records() {
    let rates = Snapshot::read(&include_bytes!("data/rates.json")[..]).unwrap();
    for (file, expected) in [
        (include_str!("data/wwf.xml"), "51014.00"),
        (include_str!("data/malaria.xml"), "979.00"),
        (include_str!("data/usaid.xml"), "20010.00"),
    ] {
        let n = parse(file);
        let mut units = iati_crates::fx::Units::default();
        for (record, projection) in n
            .named("iati-activity")
            .zip(xml::activities(file.as_bytes()))
        {
            let a = xml::from_schema(record).unwrap();
            assert_eq!(a.transactions, projection.unwrap().transactions);
            if a.transactions.is_empty() {
                continue;
            }
            units.add(&transform::disbursements_in(&a, &"USD".parse().unwrap(), &rates).unwrap());
        }
        assert_eq!(units.text(2).unwrap(), expected);
    }
}
#[cfg(feature = "analytics")]
#[test]
fn relational_occurrences() {
    use iati_crates::arrow::relational::Source;
    let source = Source {
        snapshot: "s",
        dataset: "d",
        ordinal: 2,
    };
    let n = parse(INPUT);
    let activity = n.child("iati-activity").unwrap();
    let tables = source.tables(activity, "fr").unwrap();
    assert_eq!(tables.money.num_rows(), 4);
    assert!(tables.nodes.num_rows() > 30);
    assert_eq!(tables.money.schema().metadata()["iati.table"], "v3/money");
    assert!(
        Source {
            ordinal: 0,
            ..source
        }
        .tables(activity, "en")
        .is_err()
    );
    let bad = parse(&INPUT.replace("100.00</value>", "100.0000000000001</value>"));
    assert!(
        source
            .tables(bad.child("iati-activity").unwrap(), "en")
            .is_err()
    );
}
#[test]
fn eligibility_and_list_membership_are_independent() {
    use iati_crates::{
        CurrencyCode,
        codelists::{List, Version},
    };
    for row in &List::Currency.catalog(Version::V203).unwrap().entries {
        assert!(row.code.parse::<CurrencyCode>().is_ok());
    }
    let bad = INPUT
        .replace("GB-CHC-999999-01", " GB-CHC-999999-01 ")
        .replace("percentage=\"60\"", "percentage=\"101\"")
        .replace("2020-01-03", "2032-12-31")
        .replace("11110", "00000");
    let r = policy().check(&parse(&bad));
    for id in ["normalisation", "1.3.1", "12.3.1", "11.2.1", "unknown"] {
        assert!(r.issues.iter().any(|i| i.code == id), "{r:?}");
    }
    let n = parse(
        &INPUT
            .replace("11110", "custom")
            .replace("<sector code=", "<sector vocabulary=\"99\" code="),
    );
    let r = policy().check(&n);
    assert!(r.unchecked > 0 && r.issues.iter().any(|i| i.code == "2.2.1"));
}
#[test]
fn strict_and_permissive_pipeline() {
    let example = INPUT.replace("11110", "missing");
    let mut seen = 0;
    for mode in [Mode::Strict, Mode::Permissive] {
        let result = policy().visit(
            example.as_bytes(),
            Default::default(),
            mode,
            |_, node, report| {
                assert_eq!(
                    node.child("sector").unwrap().attribute("code"),
                    Some("missing")
                );
                assert!(report.errors > 0);
                seen += 1;
                Ok(())
            },
        );
        assert_eq!(result.is_ok(), mode == Mode::Permissive);
    }
    assert_eq!(seen, 1);
}
