// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_schema::{Content, Error, Limits, Node, Version, parse, parse_fragment, v203, visit};
use std::collections::BTreeSet;

const ACT: &[u8] = include_bytes!("data/v203-iati-activities.xml");
const ORG: &[u8] = include_bytes!("data/v203-iati-organisations.xml");
fn read(x: &[u8]) -> Node {
    parse(x, Limits::default()).unwrap()
}
fn check(version: Version, documents: [&[u8]; 2], expected: (usize, usize)) {
    fn walk(n: &Node, paths: &mut BTreeSet<&'static str>, attrs: &mut usize) {
        let Some(r) = n.rule() else { return };
        assert!(paths.insert(r.path));
        for (name, _, _) in r.attrs {
            assert!(n.attribute(name).is_some(), "{}/@{}", r.path, name);
            *attrs += 1
        }
        if r.other_attrs {
            assert_eq!(n.attribute("ext:attr"), Some("preserved"))
        }
        assert_eq!(
            n.extensions().count(),
            r.sequence
                .iter()
                .filter(|p| matches!(p, iati_schema::Particle::Foreign))
                .count()
        );
        for c in n.children() {
            walk(c, paths, attrs)
        }
    }
    let mut paths = BTreeSet::new();
    let mut attrs = 0;
    for doc in documents {
        let root = read(doc);
        assert_eq!(root.rule().unwrap().version, version);
        walk(&root, &mut paths, &mut attrs);
    }
    assert_eq!(paths.len(), version.rules().len());
    assert_eq!((paths.len(), attrs), expected);
}
#[test]
fn all_203_paths() {
    check(Version::V203, [ACT, ORG], (259, 313))
}
#[cfg(feature = "legacy")]
#[test]
fn earlier_versions_use_their_own_rules() {
    let a = include_bytes!("data/v201-iati-activities.xml");
    check(
        Version::V201,
        [a, include_bytes!("data/v201-iati-organisations.xml")],
        (180, 201),
    );
    check(
        Version::V202,
        [
            include_bytes!("data/v202-iati-activities.xml"),
            include_bytes!("data/v202-iati-organisations.xml"),
        ],
        (210, 260),
    );
    assert!(v203::Activities::get(&read(a)).is_none());
}
#[cfg(not(feature = "legacy"))]
#[test]
fn legacy_is_opt_in() {
    assert!(
        parse(
            &include_bytes!("data/v201-iati-activities.xml")[..],
            Limits::default()
        )
        .is_err()
    );
}
#[test]
fn financial_and_result_paths() {
    let doc = read(ACT);
    let root = v203::Activities::get(&doc).unwrap();
    assert_eq!(root.attr_version().as_str(), "2.03");
    let a = root.iati_activity().next().unwrap();
    assert_eq!(a.iati_identifier().text().as_str(), "A & B");
    assert!(a.attr_humanitarian().unwrap().as_bool());
    assert_eq!(a.attr_hierarchy().unwrap().as_i32(), -2);
    assert_eq!(
        a.title()
            .narrative()
            .next()
            .unwrap()
            .attr_xml_lang()
            .unwrap()
            .as_str(),
        "fr"
    );
    let t = a.transaction().next().unwrap();
    assert_eq!(
        t.value().text().as_str(),
        "-123.456789012345678901234567890"
    );
    assert_eq!(t.value().attr_value_date().as_str(), "2024-02-29+02:00");
    assert_eq!(t.transaction_type().attr_code().as_str(), "A & B");
    assert!(t.provider_org().is_some() && t.receiver_org().is_some());
    let b = a.budget().next().unwrap();
    assert_eq!(b.attr_status().unwrap().as_str(), "A & B");
    assert_eq!(b.period_end().attr_iso_date().as_str(), "2024-02-29+02:00");
    assert!(v203::TransactionValue::get(b.value().node()).is_none());
    let i = a.result().next().unwrap().indicator().next().unwrap();
    let p = i.period().next().unwrap();
    assert_eq!(
        p.actual().next().unwrap().attr_value().unwrap().as_str(),
        "A & B"
    );
    assert_eq!(p.target().count(), 1);
    assert_eq!(i.baseline().count(), 1);
}
#[test]
fn organisation_accounts_and_inherited_document_link_fields() {
    let root = read(ORG);
    let org = v203::Organisations::get(&root)
        .unwrap()
        .iati_organisation()
        .next()
        .unwrap();
    assert_eq!(
        org.organisation_identifier().text().unwrap().as_str(),
        "GB-TEST-2026"
    );
    assert_eq!(org.recipient_org_budget().count(), 1);
    assert_eq!(org.recipient_country_budget().count(), 1);
    assert_eq!(org.recipient_region_budget().count(), 1);
    assert_eq!(org.total_budget().next().unwrap().budget_line().count(), 1);
    assert_eq!(
        org.total_expenditure()
            .next()
            .unwrap()
            .expense_line()
            .count(),
        1
    );
    let link = org.document_link().next().unwrap();
    assert_eq!(link.attr_url().as_str(), "https://example.org/a");
    assert_eq!(link.recipient_country().count(), 1);
    assert_eq!(link.category().count(), 1);
}
const TX: &str = r#"<transaction ref="R"><transaction-type code="3"/><transaction-date iso-date="2024-02-29"/><value value-date="2024-01-31">-1&#50;.30</value></transaction>"#;
fn fragment(s: &str) -> iati_schema::Result<Node> {
    parse_fragment(s.as_bytes(), Version::V203, Limits::default())
}
#[test]
fn explicit_fragments_and_repeated_siblings() {
    let s = TX.replace(
        "</transaction>",
        "<sector code='1'/><sector code='2'/></transaction>",
    );
    let n = fragment(&s).unwrap();
    let t = v203::Transaction::get(&n).unwrap();
    assert_eq!(t.value().text().as_str(), "-12.30");
    assert_eq!(
        t.sector()
            .map(|s| s.attr_code().as_str())
            .collect::<Vec<_>>(),
        ["1", "2"]
    );
    assert!(parse(TX.as_bytes(), Limits::default()).is_err());
    let b=fragment("<budget><period-start iso-date='2024-01-01'/><period-end iso-date='2024-12-31'/><value value-date='2024-02-29'>.50</value></budget>").unwrap();
    assert_eq!(
        v203::Budget::get(&b).unwrap().value().text().as_str(),
        ".50"
    );
}
#[test]
fn no_loss_or_namespace_substitution() {
    let n = read(ACT);
    let foreign = n.extensions().next().unwrap();
    assert_eq!(
        foreign.name().namespace.as_deref(),
        Some("urn:iati-crates:probe")
    );
    assert!(
        matches!(foreign.content(),[Content::Text(a),Content::Child(n),Content::Text(b)] if a=="before"&&b=="after"&&n.name().local()=="marker")
    );
    let x = TX.replace(
        "</transaction>",
        "<a:value xmlns:a='urn:other'>999</a:value></transaction>",
    );
    let n = fragment(&x).unwrap();
    assert_eq!(
        v203::Transaction::get(&n).unwrap().value().text().as_str(),
        "-12.30"
    );
    assert_eq!(n.extensions().count(), 1);
    assert!(
        fragment(
            &TX.replace("<value ", "<a:value xmlns:a='urn:e' ")
                .replace("</value>", "</a:value>")
        )
        .is_err()
    );
    assert!(
        fragment(&TX.replace(
            "ref=\"R\"",
            "xmlns:a='urn:test' xmlns:b='urn:test' a:k='X' b:k='Y'"
        ))
        .is_err()
    );
}
#[test]
fn rejects_bad_structure_and_lexical_values() {
    for broken in [
        TX.replace("2024-02-29", "2023-02-29"),
        TX.replace("2024-01-31", "2024-01-31+14:20"),
        TX.replace("-1&#50;.30", "1e2"),
        TX.replace(" code=\"3\"", ""),
        TX.replace("ref=", "unknown="),
        TX.replace("<value ", "<transaction-type code='D'/><value "),
        TX.replace("</transaction>", "<bad/></transaction>"),
        format!("<!DOCTYPE transaction>{TX}"),
        format!("{TX}{TX}"),
        TX.replace("&#50;", "&bad;"),
    ] {
        assert!(fragment(&broken).is_err(), "{broken}")
    }
    for n in 0..TX.len() {
        assert!(fragment(&TX[..n]).is_err())
    }
    for d in [
        "0000-02-10",
        "1900-02-29",
        "2017-13-01",
        "2019-01-01T00:00:00",
    ] {
        assert!(fragment(&TX.replace("2024-02-29", d)).is_err());
    }
    assert!(fragment(&TX.replace("2024-02-29", "10000-02-29Z")).is_ok());
}
#[test]
fn stream_completion_and_resource_limits() {
    let mut events = Vec::new();
    let h = visit(ACT, Limits::default(), |attrs, n| {
        assert!(attrs.iter().any(|a| a.name.qualified == "version"));
        events.push(n.name().qualified.clone());
        Ok(())
    })
    .unwrap();
    assert_eq!(events, ["iati-activity", "ext:extra"]);
    assert_eq!((h.records, h.extensions), (1, 1));
    let mut seen = 0;
    assert!(
        visit(&ACT[..ACT.len() - 4], Limits::default(), |_, _| {
            seen += 1;
            Ok(())
        })
        .is_err()
    );
    assert!(seen >= 1);
    assert!(
        visit(ACT, Limits::default(), |_, _| Err(Error::new(
            "consumer failed"
        )))
        .is_err()
    );
    for limits in [
        Limits {
            depth: 1,
            ..Default::default()
        },
        Limits {
            token_bytes: 10,
            ..Default::default()
        },
        Limits {
            record_bytes: 60,
            ..Default::default()
        },
        Limits {
            text_bytes: 4,
            ..Default::default()
        },
        Limits {
            nodes: 5,
            ..Default::default()
        },
        Limits {
            attributes: 1,
            ..Default::default()
        },
        Limits {
            decoded_bytes: 30,
            ..Default::default()
        },
    ] {
        assert!(visit(ACT, limits, |_, _| Ok(())).is_err())
    }
}
#[test]
fn latin1_is_explicit_and_does_not_use_windows1252() {
    let mut input = b"<?xml version='1.0' encoding='ISO-8859-1'?>".to_vec();
    input.extend(TX.replace("ref=\"R\"", "ref=\"TEST\"").as_bytes());
    let i = input.windows(4).position(|s| s == b"TEST").unwrap();
    input[i..i + 4].copy_from_slice(b"Caf\xe9");
    let n = parse_fragment(input.as_slice(), Version::V203, Limits::default()).unwrap();
    assert_eq!(n.attribute("ref"), Some("Café"));
    input[i + 3] = 0x80;
    let n = parse_fragment(input.as_slice(), Version::V203, Limits::default()).unwrap();
    assert_eq!(n.attribute("ref"), Some("Caf\u{80}"));
}

#[test]
fn declaration_prefix_and_reserved_namespaces() {
    for bad in [
        format!(" <?xml version='1.0'?>{TX}"),
        format!("<?XML version='1.0'?>{TX}"),
        TX.replace(
            "ref=",
            "xmlns:foo='http://www.w3.org/XML/1998/namespace' ref=",
        ),
        TX.replace("ref=", "xmlns:xml='urn:pretend' ref="),
        TX.replace("ref=", "xmlns:p='' ref="),
        TX.replace("ref=", "xmlns:xmlns='urn:bad' ref="),
        TX.replace("ref=", "xmlns='urn:shadow' ref="),
        TX.replace("ref=", "xmlns:a:b='urn:example' ref="),
        TX.replace("ref=", "q:not_bound="),
        TX.replace("ref=", "xmlns:foo='http://www.w3.org/2000/xmlns/' ref="),
    ] {
        assert!(fragment(&bad).is_err(), "{bad}");
    }
    assert!(fragment(&format!("\u{feff}<?xml version='1.0'?>{TX}")).is_ok());
}
#[test]
fn large_record_is_bounded_independently_of_document() {
    let large = TX.replace(
        "</transaction>",
        &format!(
            "<p:x xmlns:p='urn:test'>{}</p:x></transaction>",
            "z".repeat(1 << 17)
        ),
    );
    for (nodes, text, record, pass) in [
        (5, 1 << 17, large.len(), true),
        (4, 1 << 17, large.len(), false),
        (5, (1 << 17) - 1, large.len(), false),
        (5, 1 << 17, large.len() - 1, false),
    ] {
        assert_eq!(
            parse_fragment(
                large.as_bytes(),
                Version::V203,
                Limits {
                    nodes,
                    text_bytes: text,
                    record_bytes: record as u64,
                    ..Default::default()
                }
            )
            .is_ok(),
            pass
        );
    }
    let deep = TX.replace(
        "</transaction>",
        &format!(
            "<p:x xmlns:p='urn:example'>{}{}</p:x></transaction>",
            "<x>".repeat(98),
            "</x>".repeat(98)
        ),
    );
    assert!(fragment(&deep).is_err());
}

#[test]
fn utf16_is_streamed_strictly_in_both_byte_orders() {
    for be in [false, true] {
        let bytes = |text: &str| {
            std::iter::once(0xfeffu16)
                .chain(text.encode_utf16())
                .flat_map(|u| if be { u.to_be_bytes() } else { u.to_le_bytes() })
                .collect::<Vec<_>>()
        };
        let tx = "<transaction ref='✈𐀀'><transaction-type code='3'/><transaction-date iso-date='2020-01-01'/><value value-date='2020-01-02'>-0.01</value></transaction>";
        let parse_one = |data: &[u8]| {
            parse_fragment(
                std::io::BufReader::with_capacity(1, data),
                Version::V203,
                Limits::default(),
            )
        };
        let good = bytes(tx);
        let n = parse_one(&good).unwrap();
        assert_eq!(n.attribute("ref"), Some("✈𐀀"));
        let mut odd = good.clone();
        odd.push(0);
        assert!(parse_one(&odd).is_err());
        for unit in [0xd800u16, 0xdc00] {
            let mut broken = good.clone();
            broken.extend(if be {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            });
            broken.extend([0, 0]);
            assert!(parse_one(&broken).is_err());
        }
        let s = std::str::from_utf8(ACT).unwrap();
        assert!(parse(&bytes(s)[..], Limits::default()).is_err());
        let mut seen = 0;
        let xml = bytes(&s.replace("utf-8", "UTF-16"));
        visit(&xml[..], Limits::default(), |_, _| {
            seen += 1;
            Ok(())
        })
        .unwrap();
        assert!(seen >= 1);
        assert!(
            parse(
                &xml[..],
                Limits {
                    token_bytes: 32,
                    ..Default::default()
                }
            )
            .is_err()
        );
    }
}
