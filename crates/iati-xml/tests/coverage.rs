// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_types::{DateKind, TxType};
use iati_xml::*;

fn fragment(children: &str) -> String {
    format!(
        r#"<iati-activity xml:lang="en" default-currency="EUR" hierarchy="2"><iati-identifier>G</iati-identifier><reporting-org ref="FR"><narrative>Names &amp; Numbers</narrative></reporting-org>{children}</iati-activity>"#
    )
}
fn extended(s: &str) -> Result<Vec<Record>> {
    records(
        s.as_bytes(),
        Options {
            extended: true,
            strict: true,
            ..Options::default()
        },
    )
    .collect()
}
#[test]
fn organisation_is_not_an_empty_activity_collection() {
    let one = r#"<iati-organisation xml:lang="en"><organisation-identifier>AA</organisation-identifier><name><narrative>One</narrative><narrative xml:lang="fr">Un</narrative></name><reporting-org ref="AA"/><e:name xmlns:e="urn:e"><narrative>skip</narrative></e:name></iati-organisation>"#;
    let xml = format!("<iati-organisations version='2.03'>{one}{one}</iati-organisations>");
    assert!(parse_activities(&xml).is_err());
    let items = extended(&xml).unwrap();
    assert_eq!(items.len(), 2);
    let Record::Organisation(o) = &items[0] else {
        panic!("organisation expected")
    };
    assert_eq!(o.names.len(), 2);
    assert_eq!(o.names[0].language.as_deref(), Some("en"));
    assert_eq!(o.names[1].language.as_deref(), Some("fr"));
    assert!(extended(&xml.replace(">AA<", "><")).is_err());
}
#[test]
fn explicit_legacy_profiles() {
    for v in ["1.03", "2.01", "2.02", "2.03", "3.00"] {
        let s = format!(
            "<iati-activities version='{v}'>{}</iati-activities>",
            fragment("")
        );
        assert_eq!(parse_activities(&s).is_ok(), v == "2.03");
        let result = with_options(
            s.as_bytes(),
            Options {
                legacy: true,
                ..Default::default()
            },
        )
        .collect::<Result<Vec<_>>>();
        assert_eq!(result.is_ok(), v.starts_with("2."));
    }
}
#[test]
fn repeated_children_and_extensions() {
    let body = r#"<title><narrative>Test</narrative><narrative xml:lang='fr'>Essai</narrative></title>
 <activity-date type='2' iso-date='2020-01-02'/><activity-date type='1' iso-date='2020-01-01'/>
 <recipient-country percentage='40' code='BR'/><recipient-country percentage='60' code='PT'/>
 <budget><period-start iso-date='2020-01-01'/><period-end iso-date='2020-12-31'/><value value-date='2020-01-01'>100</value></budget>
 <planned-disbursement><period-start iso-date='2020-01-01'/><value value-date='2020-01-01'>10</value><provider-org ref='ignore'/></planned-disbursement>
 <transaction ref='payment' humanitarian='1'><transaction-type code='3'></transaction-type><transaction-date iso-date='2020-01-02Z'/><value value-date='2020-01-01-03:00'>10</value><provider-org ref='P' provider-activity-id='PA'/><receiver-org ref='R'><narrative>Rio</narrative></receiver-org></transaction>
 <result type='1'><title><narrative>Outputs</narrative></title><indicator/><indicator/></result>
 <result type='2'><title><narrative>Outcomes</narrative></title><indicator/></result>
 <extra xmlns='urn:custom'><transaction/><result/><value>9999</value></extra>"#;
    let v = extended(&fragment(body)).unwrap();
    let Record::Activity(a) = &v[0] else {
        panic!("activity expected")
    };
    assert_eq!(a.transactions.len(), 1);
    let t = &a.transactions[0];
    assert_eq!(t.details.reference.as_deref(), Some("payment"));
    assert_eq!(t.details.provider_activity.as_deref(), Some("PA"));
    assert_eq!(
        t.receiver_org.as_ref().unwrap().name.as_deref(),
        Some("Rio")
    );
    assert_eq!(t.details.value_offset, Some(-180));
    assert_eq!(t.details.date_offset, Some(0));
    assert_eq!(a.details.planned.len(), 2);
    assert_eq!(a.details.planned[1].end, None);
    assert_eq!(a.details.allocations.len(), 2);
    assert_eq!(a.details.dates[0].kind, DateKind::ActualStart);
    assert_eq!(a.activity_start.unwrap().to_string(), "2020-01-02");
    assert_eq!(a.details.results.len(), 2);
    assert_eq!(a.details.results[0].indicators, 2);
    assert_eq!(a.details.narratives[2].text, "Essai");
    for malformed in [
        body.replace("'40'", "'101'"),
        body.replace("result type='2'", "result"),
        body.replace("2020-12-31", "2019-12-31"),
        body.replace("type='1' iso-date", "type='X' iso-date"),
        body.replace("2020-01-01-03:00", "bad"),
    ] {
        assert!(extended(&fragment(&malformed)).is_err())
    }
}
#[test]
fn explicit_limits_codes_and_dates() {
    let f = |code: &str| {
        format!(
            "<transaction><transaction-type code='{code}'/><transaction-date iso-date='2024-03-01'/><value value-date='2024-02-29'>0</value></transaction>"
        )
    };
    let a = fragment(&f("unknown-0001"));
    assert!(extended(&a).is_err());
    let t = parse_activity(&a).unwrap().transactions.remove(0);
    assert!(matches!(t.tx_type, TxType::Unknown(_)));
    assert_eq!(t.code_text(), "unknown-0001");
    let a = fragment(&f("3").repeat(256));
    for (limit, ok) in [(255, false), (256, true)] {
        let mut rows = with_options(
            a.as_bytes(),
            Options {
                max_transactions: limit,
                ..Default::default()
            },
        );
        assert_eq!(rows.next().unwrap().is_ok(), ok);
    }
    assert!(
        with_options(
            a.as_bytes(),
            Options {
                as_of: Some("2024-02-29".parse().unwrap()),
                ..Default::default()
            }
        )
        .next()
        .unwrap()
        .is_err()
    );
    let bom = format!("\u{feff}{}", fragment(""));
    assert!(parse_activity(&bom).is_ok());
}

#[test]
fn strict_metadata_and_planning_cardinality() {
    let good = "<planned-disbursement><period-start iso-date='2020-01-01'/><value value-date='2020-01-02'>2</value></planned-disbursement>";
    let xml = fragment(&good.repeat(2));
    assert!(extended(&xml).is_ok());
    for s in [
        xml.replace("ref=\"FR\"", "ref=\" \""),
        xml.replace(" default-currency=\"EUR\"", ""),
        xml.replace(
            "</planned-disbursement>",
            "<period-start iso-date='2020-01-01'/></planned-disbursement>",
        ),
        fragment("<result type='1'/>"),
        fragment(
            "<result type='2'><title><narrative>X</narrative></title><title><narrative>Y</narrative></title></result>",
        ),
        fragment(
            "<title><narrative>one</narrative></title><title><narrative>two</narrative></title>",
        ),
        fragment("<value value-date='2020-01-01'>10</value>"),
        fragment(
            "<transaction><transaction-type code='3'/><transaction-date iso-date='2020-01-01'/><value value-date='2020-01-01'>2</value><extra><value value-date='2020-01-01'>90</value></extra></transaction>",
        ),
    ] {
        assert!(extended(&s).is_err(), "{s}");
    }
    let org = "<iati-organisation><organisation-identifier>ABC</organisation-identifier><name><narrative>Org</narrative></name><reporting-org ref='ORG'/></iati-organisation>";
    for bad in [
        org.replace("<narrative>Org</narrative>", ""),
        org.replace("<reporting-org ref='ORG'/>", ""),
        org.replace(
            "</name>",
            "</name><name><narrative>again</narrative></name>",
        ),
    ] {
        assert!(extended(&bad).is_err(), "{bad}");
    }
}

#[test]
fn lenient_reading_keeps_unusable_classifications_as_written() {
    let payment = "<transaction><transaction-type code='3'/><transaction-date iso-date='2024-02-29'/><value value-date='2024-02-29'>5</value></transaction>";
    let cases = [
        (
            "<sector percentage='50'/><sector code='11110' percentage='50'/>",
            "code",
        ),
        (
            "<recipient-country code='KE' percentage='150'/>",
            "percentage",
        ),
        ("<recipient-region code=' ' vocabulary='1'/>", "code"),
        (
            "<budget><period-start iso-date='2021-01-01'/><period-end iso-date='2020-12-31'/><value value-date='2021-01-01'>9</value></budget>",
            "reversed planned period",
        ),
    ];
    for (declared, problem) in cases {
        let xml = fragment(&format!("{declared}{payment}"));
        // A strict reader names the problem and stops.
        let refused = extended(&xml).unwrap_err().to_string();
        assert!(refused.contains(problem), "{refused}");
        // A lenient reader keeps the money and the declaration for the caller to judge.
        let lenient = Options {
            extended: true,
            ..Options::default()
        };
        let activity = with_options(xml.as_bytes(), lenient)
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(activity.transactions.len(), 1, "{declared}");
        let details = &activity.details;
        match problem {
            "code" => assert!(details.allocations.iter().any(|a| a.code.is_empty())),
            "percentage" => {
                assert_eq!(details.allocations[0].percentage, Some(150.into()))
            }
            _ => assert!(details.planned[0].end.unwrap() < details.planned[0].start),
        }
    }
    // Text that is not a number has no faithful representation, so it still fails.
    let xml = fragment("<sector code='11110' percentage='half'/>");
    let lenient = Options {
        extended: true,
        ..Options::default()
    };
    assert!(
        with_options(xml.as_bytes(), lenient)
            .next()
            .unwrap()
            .is_err()
    );
}

#[test]
fn legacy_extension_and_financial_projection_are_independent() {
    for version in ["2.01", "2.02", "2.03"] {
        let row = "<transaction><transaction-type code='3'/><transaction-date iso-date='2024-02-29'/><value value-date='2024-02-29'>-3.00</value><sector code='01'/><sector code='02'/><extra xmlns='urn:foreign'><value>42</value></extra></transaction>";
        let doc = format!(
            "<iati-activities version='{version}'>{}</iati-activities>",
            fragment(&row.repeat(2))
        );
        let parse = |s: &str| {
            with_options(
                s.as_bytes(),
                Options {
                    strict: true,
                    extended: true,
                    legacy: true,
                    ..Default::default()
                },
            )
            .collect::<Result<Vec<_>>>()
        };
        let activities = parse(&doc).unwrap();
        assert_eq!(activities[0].transactions.len(), 2);
        assert_eq!(activities[0].transactions[1].details.allocations.len(), 2);
        assert!(parse(&doc.replace("code='01'", "code=''")).is_err());
        assert!(parse(&doc.replace("-3.00", "10e2")).is_err());
    }
}

#[test]
fn empty_organisation_text_is_preserved_and_counted() {
    let xml = "<iati-organisation><organisation-identifier>ABC</organisation-identifier><name><narrative/></name><reporting-org ref='ORG'><narrative>Other</narrative></reporting-org></iati-organisation>";
    let mut rows = records(
        xml.as_bytes(),
        Options {
            strict: true,
            ..Default::default()
        },
    );
    let Record::Organisation(org) = rows.next().unwrap().unwrap() else {
        panic!()
    };
    assert_eq!(org.names[0].text, "");
    assert_eq!(org.reporting_org.unwrap().name.as_deref(), Some("Other"));
    assert!(rows.next().is_none());
    assert_eq!(rows.document().unnamed_organisations, 1);
}
