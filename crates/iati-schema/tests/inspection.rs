// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_schema::{Inspected, Limits, identifier, inspect, visit};
const XML: &str = include_str!("data/v203-iati-activities.xml");
fn mixed(bad: &str) -> String {
    let pos = XML.find("</iati-activity>").unwrap() + "</iati-activity>".len();
    let start = XML.find("<iati-activity ").unwrap();
    format!("{}{}{}{}", &XML[..pos], bad, &XML[start..pos], &XML[pos..])
}
#[test]
fn only_structural_errors_recover() {
    for bad in [
        r#"<iati-activity><iati-identifier>X</iati-identifier></iati-activity>"#,
        r#"<iati-activity bogus="x"><iati-identifier>X</iati-identifier></iati-activity>"#,
        r#"<iati-activity>bad<iati-identifier>X</iati-identifier></iati-activity>"#,
        r#"<iati-activity><iati-identifier>X</iati-identifier><bad/></iati-activity>"#,
    ] {
        let xml = mixed(bad);
        assert!(visit(xml.as_bytes(), Limits::default(), |_, _| Ok(())).is_err());
        let mut good = Vec::new();
        let result = inspect(xml.as_bytes(), Limits::default(), |_, event| {
            match event {
                Inspected::Record { ordinal, node } => {
                    assert_eq!(identifier(&node), Some("A & B"));
                    good.push(ordinal)
                }
                Inspected::Rejected {
                    ordinal,
                    identifier,
                    error,
                } => {
                    assert_eq!(ordinal, 2);
                    assert_eq!(identifier.as_deref(), Some("X"));
                    assert!(error.offset > 0 && !error.path.is_empty())
                }
                Inspected::Extension(_) => {}
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(good, [1, 3]);
        assert_eq!(
            (
                result.header.records,
                result.rejected,
                result.header.extensions
            ),
            (3, 1, 1)
        );
    }
}
#[test]
fn corruption_even_after_rejection_is_fatal() {
    for bad in [
        "<iati-activity invalid='t'><unclosed></iati-activity>",
        "<iati-activity bogus='x'>&bad;</iati-activity>",
        "<iati-activity><x:bad/></iati-activity>",
        "<iati-activity b='1' b='2'/>",
        "<other/>",
        "<!DOCTYPE o>",
    ] {
        assert!(inspect(mixed(bad).as_bytes(), Limits::default(), |_, _| Ok(())).is_err());
    }
    let valid = mixed("<iati-activity/>");
    for limits in [
        Limits {
            nodes: 1,
            ..Limits::default()
        },
        Limits {
            record_bytes: 100,
            ..Limits::default()
        },
        Limits {
            token_bytes: 12,
            ..Limits::default()
        },
    ] {
        assert!(inspect(valid.as_bytes(), limits, |_, _| Ok(())).is_err())
    }
    let mut n = 0;
    assert!(
        inspect(
            format!("{valid}trailing").as_bytes(),
            Limits::default(),
            |_, _| {
                n += 1;
                Ok(())
            }
        )
        .is_err()
    );
    assert_eq!(n, 4);
    assert!(
        inspect(valid.as_bytes(), Limits::default(), |_, _| Err(
            iati_schema::Error::new("rollback")
        ))
        .is_err()
    );
}
