// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "finance")]
use iati_crates::{schema, xml};
use std::io::BufReader;
const SRC: &str = include_str!("data/country.xml");

#[test]
fn strict_xml_boundaries() {
    let check = |s: &str, valid: bool| {
        let input = || BufReader::with_capacity(1, s.as_bytes());
        let mut light = xml::with_options(input(), Default::default());
        assert_eq!(light.by_ref().all(|x| x.is_ok()), valid);
        assert_eq!(light.document().complete, valid);
        assert_eq!(schema::parse(input(), Default::default()).is_ok(), valid);
        assert_eq!(
            schema::inspect(input(), Default::default(), |_, _| Ok(())).is_ok(),
            valid
        );
    };
    check(SRC, true);
    for decl in [
        "version='1.0' standalone='perhaps'",
        "version='1.0'encoding='UTF-8'",
        "version='1.0' standalone='yes' encoding='UTF-8'",
        "version='1.0' version='1.0'",
    ] {
        check(&format!("<?xml {decl}?>{SRC}"), false);
    }
    check(
        &format!("<?xml version = '1.0' encoding='UTF-8' standalone='no'?>{SRC}"),
        true,
    );
    check(&SRC.replace(" xml:lang", "xml:lang"), false);
    for attrs in [
        "p:x='a'",
        "xmlns:p='urn:x' xmlns:q='urn:x' p:x='a' q:x='b'",
        "xmlns:p='urn:x' xmlns:q='urn:&#120;' p:x='a' q:x='b'",
    ] {
        check(
            &SRC.replace("ref=\"XM-DEMO\"", &format!("ref=\"XM-DEMO\" {attrs}")),
            false,
        );
    }
    check(
        &SRC.replace(" version=", " xmlns:p='urn:one' version=")
            .replace(" xml:lang", " xmlns:p='urn:two' p:x='ok' xml:lang"),
        true,
    );
    let late = SRC.to_owned();
    let at = late.rfind(" xml:lang").unwrap();
    let mut input = late;
    input.remove(at);
    check(&input, false);
    for (ws, expected) in [("\n", " "), ("\r\n", " "), ("&#10;", "\n"), ("\t", " ")] {
        let doc = SRC.replace("ref=\"XM-DEMO\"", &format!("ref=\"XM{ws}DEMO\""));
        let projected = xml::with_options(
            BufReader::with_capacity(1, doc.as_bytes()),
            Default::default(),
        )
        .next()
        .unwrap()
        .unwrap();
        let full = schema::parse(doc.as_bytes(), Default::default()).unwrap();
        let bridge = xml::from_schema(full.child("iati-activity").unwrap()).unwrap();
        assert_eq!(projected.reporting_org, bridge.reporting_org);
        assert_eq!(
            full.child("iati-activity")
                .unwrap()
                .child("reporting-org")
                .unwrap()
                .attribute("ref"),
            Some(format!("XM{expected}DEMO").as_str())
        );
    }
}
