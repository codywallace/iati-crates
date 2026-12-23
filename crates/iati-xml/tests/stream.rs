// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_xml::{Options, with_options};
use std::io::{BufReader, Cursor, Read};
const ONE: &str = "<iati-activity><iati-identifier>A</iati-identifier></iati-activity>";
#[test]
fn prefix_is_not_completion() {
    let start = format!("<iati-activities version='2.03'>{ONE}");
    let tail = "<iati-activity>";
    let input = Cursor::new(start.as_bytes()).chain(Cursor::new(tail.as_bytes()));
    let mut r = with_options(BufReader::with_capacity(4, input), Options::default());
    assert_eq!(r.next().unwrap().unwrap().iati_identifier, "A");
    assert_eq!(r.offset(), start.len() as u64);
    assert!(!r.document().complete);
    assert!(r.next().unwrap().is_err());
    assert!(r.next().is_none());
    assert!(!r.document().complete);
}
#[test]
fn bounded() {
    for opts in [
        Options {
            max_record: 10,
            ..Default::default()
        },
        Options {
            max_token: 9,
            ..Default::default()
        },
        Options {
            max_depth: 1,
            ..Default::default()
        },
        Options {
            max_text: 0,
            ..Default::default()
        },
    ] {
        assert!(with_options(ONE.as_bytes(), opts).next().unwrap().is_err());
    }
    let mut it = with_options(
        ONE.as_bytes(),
        Options {
            max_record: ONE.len() as u64,
            ..Default::default()
        },
    );
    assert!(it.next().unwrap().is_ok());
    assert!(it.next().is_none());
    assert!(it.document().complete);
}

#[test]
#[ignore = "allocates a full 64 MiB activity and 250,000 transaction records"]
fn default_limits_at_and_over_boundary() {
    let options = Options::default();
    let end = "</iati-activity>";
    let mut doc = String::with_capacity(options.max_record as usize + 1);
    doc.push_str("<iati-activity default-currency='USD'><iati-identifier>A</iati-identifier>");
    for _ in 0..options.max_transactions {
        doc.push_str("<transaction><transaction-type code='3'/><transaction-date iso-date='2024-01-01'/><value value-date='2024-01-01'>1</value></transaction>");
    }
    let tx_end = doc.len();
    let total = options.max_record as usize;
    while doc.len() + end.len() < total {
        let left = total - doc.len() - end.len();
        let n = left.min(1 << 20);
        assert!(n >= 7);
        doc.push_str("<!--");
        doc.extend(std::iter::repeat_n('x', n - 7));
        doc.push_str("-->");
    }
    doc.push_str(end);
    assert_eq!(doc.len(), total);
    assert_eq!(
        iati_xml::parse_activity(&doc).unwrap().transactions.len(),
        options.max_transactions
    );
    doc.insert(total - end.len(), ' ');
    assert!(
        iati_xml::parse_activity(&doc)
            .unwrap_err()
            .to_string()
            .contains("record bytes")
    );
    doc.truncate(tx_end);
    doc.push_str("<transaction><transaction-type code='3'/><transaction-date iso-date='2024-01-01'/><value value-date='2024-01-01'>2</value></transaction></iati-activity>");
    assert!(
        iati_xml::parse_activity(&doc)
            .unwrap_err()
            .to_string()
            .contains("transaction")
    );
}

#[test]
fn first_record_never_reads_the_tail() {
    struct Blocked;
    impl Read for Blocked {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("no tail supplied"))
        }
    }
    let start = format!("<iati-activities version='2.03'>{ONE}");
    let mut rows = iati_xml::activities(BufReader::new(start.as_bytes().chain(Blocked)));
    assert_eq!(rows.next().unwrap().unwrap().iati_identifier, "A");
    assert!(
        rows.next()
            .unwrap()
            .unwrap_err()
            .to_string()
            .contains("no tail supplied")
    );
    assert!(!rows.document().complete);
}

#[test]
fn every_truncation_is_fatal_even_after_a_complete_record() {
    let tx = "<transaction><transaction-type code='3'/><transaction-date iso-date='2024-02-29'/><value value-date='2024-01-01'>1&#50;3</value></transaction>";
    let activity = ONE
        .replace(">A<", ">Å&amp;B<")
        .replace("</iati-activity>", &format!("{tx}</iati-activity>"));
    let doc = format!("<iati-activities version='2.03'>{activity}{activity}</iati-activities>");
    for cut in 0..doc.len() {
        let mut rows = iati_xml::activities(BufReader::with_capacity(3, &doc.as_bytes()[..cut]));
        assert!(
            rows.by_ref().collect::<Result<Vec<_>, _>>().is_err(),
            "cut at {cut}"
        );
        assert!(!rows.document().complete);
        assert!(rows.next().is_none());
    }
    assert_eq!(iati_xml::parse_activities(&doc).unwrap().len(), 2);
}

#[test]
fn a_failure_says_where_it_is_in_plain_words() {
    let bad = ONE.replace("A</iati-identifier>", "B</iati-identifier>").replace(
        "</iati-activity>",
        "<transaction><transaction-type code='3'/><transaction-date iso-date='2024-13-01'/><value value-date='2024-01-01'>1</value></transaction></iati-activity>",
    );
    let doc = format!("<iati-activities version='2.03'>{ONE}{bad}</iati-activities>");
    let options = iati_xml::Options {
        source: "example.xml".into(),
        ..Default::default()
    };
    let error = iati_xml::with_options(doc.as_bytes(), options)
        .find_map(Result::err)
        .unwrap()
        .to_string();
    // The second record and its failing transaction, without debug formatting.
    assert!(error.starts_with("example.xml: byte "), "{error}");
    assert!(error.contains(", record 2 (B), transaction "), "{error}");
    assert!(
        error.ends_with(r#": invalid ISO civil date "2024-13-01""#),
        "{error}"
    );
    assert!(!error.contains("Some("), "{error}");

    // A fault in the record itself names no transaction, even after one was read.
    let outside = ONE.replace("A</iati-identifier>", "B</iati-identifier>").replace(
        "</iati-activity>",
        "<transaction><transaction-type code='3'/><transaction-date iso-date='2024-01-01'/><value value-date='2024-01-01'>1</value></transaction><iati-identifier>C</iati-identifier></iati-activity>",
    );
    let doc = format!("<iati-activities version='2.03'>{ONE}{outside}</iati-activities>");
    let error = iati_xml::activities(doc.as_bytes())
        .find_map(Result::err)
        .unwrap();
    // The field still counts the transactions read so far, as it did in 0.2.0.
    assert!(matches!(
        &error,
        iati_xml::ParseError::At {
            transaction: 2,
            ordinal: 2,
            ..
        }
    ));
    let error = error.to_string();
    assert!(
        error.ends_with("iati-identifier, record 2 (B): duplicate identifier"),
        "{error}"
    );
    assert!(!error.contains("transaction"), "{error}");

    // Outside any record there is no record or transaction to name.
    let error = iati_xml::activities("<iati-activities version='1.05'/>".as_bytes())
        .find_map(Result::err)
        .unwrap()
        .to_string();
    assert!(error.starts_with("input: byte "), "{error}");
    assert!(
        error.ends_with(
            ": unsupported version 1.05. This reader accepts IATI 2.03, and 2.01 and 2.02 with \
             the legacy option"
        ),
        "{error}"
    );
    assert!(
        !error.contains("record") && !error.contains("transaction"),
        "{error}"
    );
}
