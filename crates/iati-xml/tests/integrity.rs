// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_xml::{parse_activities, parse_activity};

fn fixture(body: &str) -> String {
    format!(
        r#"<iati-activity default-currency="usd"><iati-identifier>M&amp;E</iati-identifier><transaction><transaction-type code="3"/><transaction-date iso-date="2024-02-29"/>{body}</transaction></iati-activity>"#
    )
}
fn doc(fragment: &str) -> String {
    format!(r#"<iati-activities version="2.03">{fragment}</iati-activities>"#)
}
#[test]
fn decoded_without_rewriting() {
    for v in ["1&#50;3", "<![CDATA[123]]>", "1<!-- note -->2&#x33;"] {
        let f = fixture(&format!(
            r#"<value value-date="2024-03-01+02:00">{v}</value>"#
        ));
        let a = parse_activity(&f).unwrap();
        let b = parse_activities(&doc(&f)).unwrap();
        assert_eq!(a, b[0]);
        assert_eq!(a.iati_identifier, "M&E");
        assert_eq!(a.transactions[0].value.amount.to_string(), "123");
        assert_eq!(a.default_currency.unwrap().as_str(), "USD");
    }
}
#[test]
fn structural_and_financial_failures() {
    let f = fixture(r#"<value value-date="2019-02-14">12</value>"#);
    assert!(parse_activity(&doc(&format!("{f}{f}"))).is_err());
    for bad in [
        f.split("</transaction>").next().unwrap().to_string(),
        format!("{f}{f}"),
        f.replace("M&amp;E", " "),
        f.replace("M&amp;E", "&unknown;"),
        f.replace("usd", "USD\" default-currency=\"GBP"),
        f.replace("default-currency", "xmlns"),
        f.replace("2019-02-14", "2019-02-29"),
        f.replace("2019-02-14", "2019-02-14+15:00"),
        f.replace("2019-02-14", "2019-02-14+02:90"),
        f.replace("M&amp;E", "<b>wrong</b>"),
        f.replace("M&amp;E", "M\u{0001}E"),
        format!("<!DOCTYPE x>{f}"),
        format!("<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>{f}"),
        format!("<wrong>{f}</wrong>"),
        f.replace("<transaction>", "<transaction/><transaction>"),
        fixture("<value>12</value>"),
        fixture("<value value-date='2024-03-01'>1</value><value>2</value>"),
    ] {
        assert!(parse_activity(&bad).is_err(), "{bad}");
        assert!(
            parse_activities(&doc(&bad)).is_err() || bad == format!("{f}{f}"),
            "{bad}"
        );
    }
    for num in [
        "NaN",
        "1e3",
        "1_0",
        "1.123456789123456789123456789123",
        "",
        "--2",
    ] {
        assert!(parse_activity(&f.replace(">12<", &format!(">{num}<"))).is_err());
    }
    for bad in [
        "<iati-activities/>",
        "<iati-organisations/>",
        "<iati-activities version='1.03'/>",
        "<x/>",
        "",
    ] {
        assert!(parse_activities(bad).is_err());
    }
}
#[test]
fn no_wrong_parent_or_namespace() {
    let extra = "<budget><value>2000</value></budget><x:transaction xmlns:x='urn:ext'><value>10</value></x:transaction>";
    let f = fixture("<value value-date='2024-01-01'>-0.2500</value>")
        .replace("<transaction>", &format!("{extra}<transaction>"));
    let a = parse_activity(&f).unwrap();
    assert_eq!(a.transactions.len(), 1);
    assert_eq!(a.transactions[0].value.amount.to_string(), "-0.2500");
}

#[test]
fn reject_malformed_declarations_references_and_financial_structure() {
    let f = fixture("<value value-date='2024-03-01'>12</value>");
    for bad in [
        format!("<?xml encoding='UTF-8'?>{f}"),
        format!(" <?xml version='1.0'?>{f}"),
        f.replace("M&amp;E", "M]]>E"),
        f.replace("M&amp;E", "M&#0;E"),
        f.replace("<transaction>", "<transaction ref='a<b'>"),
        f.replace("<transaction>", "<transaction>100"),
        f.replace("<transaction>", "<transaction><transaction-type code='4'/>"),
        f.replace(
            "</transaction>",
            "<transaction-date iso-date='2020-01-01'/></transaction>",
        ),
        f.replace("</transaction>", "</transaction><transaction/>"),
    ] {
        assert!(parse_activity(&bad).is_err(), "{bad}");
    }
    assert!(parse_activity(&format!("\u{feff}<?xml version='1.0'?>{f}")).is_ok());
}
