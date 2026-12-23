// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Passing over individually unacceptable records. Every fixture is synthetic.
use iati_xml::{Omitted, Options, ParseError, Record, RecordKind, records, with_options};

fn activity(id: &str, body: &str) -> String {
    format!(
        "<iati-activity default-currency=\"USD\"><iati-identifier>{id}</iati-identifier>{body}\
         </iati-activity>"
    )
}
fn transaction(amount: &str) -> String {
    format!(
        "<transaction><transaction-type code=\"3\"/><transaction-date iso-date=\"2020-01-02\"/>\
         <value value-date=\"2020-01-02\">{amount}</value></transaction>"
    )
}
fn document(records: &[String]) -> String {
    format!(
        "<iati-activities version=\"2.03\">{}</iati-activities>",
        records.concat()
    )
}
fn recovering() -> Options {
    Options {
        recover: true,
        source: "demo.xml".into(),
        ..Options::default()
    }
}
fn strict() -> Options {
    Options {
        source: "demo.xml".into(),
        ..Options::default()
    }
}

/// What a reading yielded: identifiers of accepted activities, the omitted
/// records and the error that stopped it, if one did.
struct Seen {
    accepted: Vec<String>,
    amounts: Vec<String>,
    omitted: Vec<Omitted>,
    stopped: Option<String>,
    complete: bool,
    counts: (usize, usize, usize),
}
fn read(xml: &str, options: Options) -> Seen {
    let mut rows = records(xml.as_bytes(), options);
    let mut seen = Seen {
        accepted: vec![],
        amounts: vec![],
        omitted: vec![],
        stopped: None,
        complete: false,
        counts: (0, 0, 0),
    };
    for row in &mut rows {
        match row {
            Ok(Record::Activity(a)) => {
                seen.amounts
                    .extend(a.transactions.iter().map(|t| t.value.amount.to_string()));
                seen.accepted.push(a.iati_identifier);
            }
            Ok(Record::Organisation(o)) => seen.accepted.push(o.identifier),
            Ok(Record::Omitted(o)) => seen.omitted.push(*o),
            Err(e) => seen.stopped = Some(e.to_string()),
        }
    }
    let d = rows.document();
    seen.complete = d.complete;
    seen.counts = (d.activity_count, d.organisation_count, d.omitted_count);
    // A document has ended exactly when no error stopped the reading, and it is
    // complete exactly when it has ended with nothing left out.
    assert_eq!(d.ended, seen.stopped.is_none(), "{xml}");
    assert_eq!(d.complete, d.ended && d.omitted_count == 0, "{xml}");
    seen
}

/// One fault in what the middle record says, for each rule a publisher can break.
fn faults() -> Vec<(&'static str, String, &'static str)> {
    let good = transaction("5");
    vec![
        (
            "a value without its value date",
            activity("B", &good.replace(" value-date=\"2020-01-02\"", "")),
            "missing value-date",
        ),
        (
            "an impossible date",
            activity(
                "B",
                &good.replace("iso-date=\"2020-01-02\"", "iso-date=\"2020-02-30\""),
            ),
            "invalid ISO civil date \"2020-02-30\"",
        ),
        (
            "a repeated transaction type",
            activity(
                "B",
                &good.replace(
                    "<transaction-type code=\"3\"/>",
                    "<transaction-type code=\"3\"/><transaction-type code=\"4\"/>",
                ),
            ),
            "duplicate transaction-type",
        ),
        (
            "an amount that is not a number",
            activity("B", &transaction("12,5")),
            "invalid or unrepresentable decimal \"12,5\"",
        ),
        (
            "a transaction without a date",
            activity(
                "B",
                &good.replace("<transaction-date iso-date=\"2020-01-02\"/>", ""),
            ),
            "missing transaction-date",
        ),
        (
            "text where only elements belong",
            activity("B", &good.replace("<transaction>", "<transaction>stray")),
            "malformed XML: text in element-only content",
        ),
        (
            "markup inside a scalar",
            activity("B", &good.replace(">5<", "><b>5</b><")),
            "malformed XML: nested markup in scalar",
        ),
        (
            "an invalid currency on the record itself",
            activity("B", &good).replace(
                "<iati-activity default-currency=\"USD\">",
                "<iati-activity default-currency=\"dollars\">",
            ),
            "invalid currency \"DOLLARS\"",
        ),
        (
            "no identifier at all",
            activity("B", &good).replace("<iati-identifier>B</iati-identifier>", ""),
            "missing iati-identifier",
        ),
    ]
}

#[test]
fn the_default_still_refuses_the_whole_document() {
    for (what, broken, reason) in faults() {
        let xml = document(&[
            activity("A", &transaction("1")),
            broken,
            activity("C", &transaction("3")),
        ]);
        let seen = read(&xml, strict());
        assert_eq!(seen.accepted, ["A"], "{what}");
        assert!(seen.omitted.is_empty(), "{what}");
        let stopped = seen.stopped.expect(what);
        assert!(
            stopped.ends_with(&format!(": {reason}")),
            "{what}: {stopped}"
        );
        assert!(stopped.contains(", record 2"), "{what}: {stopped}");
        assert!(!seen.complete, "{what}");
        assert_eq!(seen.counts, (1, 0, 0), "{what}");
    }
}

#[test]
fn recovery_passes_over_one_record_and_says_so() {
    for (what, broken, reason) in faults() {
        let xml = document(&[
            activity("A", &transaction("1")),
            broken.clone(),
            activity("C", &transaction("3")),
        ]);
        let seen = read(&xml, recovering());
        assert_eq!(seen.stopped, None, "{what}");
        assert_eq!(seen.accepted, ["A", "C"], "{what}");
        // The amount of the omitted record is in no total.
        assert_eq!(seen.amounts, ["1", "3"], "{what}");
        assert_eq!(seen.counts, (2, 0, 1), "{what}");
        // A reading that left a record out is not a complete one.
        assert!(!seen.complete, "{what}");
        let [omitted] = seen.omitted.as_slice() else {
            panic!("{what}: one omitted record expected");
        };
        assert_eq!(omitted.kind, RecordKind::Activity, "{what}");
        assert_eq!(omitted.ordinal, 2, "{what}");
        let anonymous = !broken.contains("<iati-identifier>B</iati-identifier>");
        assert_eq!(
            omitted.identifier.as_deref(),
            if anonymous { None } else { Some("B") },
            "{what}"
        );
        let text = omitted.error.to_string();
        assert!(text.starts_with("demo.xml: byte "), "{what}: {text}");
        assert!(text.ends_with(&format!(": {reason}")), "{what}: {text}");
        assert!(
            text.contains(if anonymous {
                ", record 2"
            } else {
                ", record 2 (B)"
            }),
            "{what}: {text}"
        );
        // The report matches what the strict reading says, apart from an identifier
        // that only became known after the fault.
        let refusal = read(&xml, strict()).stopped.expect(what);
        assert_eq!(
            text.replace("record 2 (B)", "record 2"),
            refusal.replace("record 2 (B)", "record 2"),
            "{what}"
        );
    }
}

#[test]
fn positions_keep_counting_past_an_omitted_record() {
    let bad = activity("B", &transaction("x"));
    // The first and the last record are faulty too, and two faulty ones are adjacent.
    let xml = document(&[
        bad.replace(">B<", ">A<"),
        activity("OK-1", &transaction("1")),
        bad.clone(),
        bad.replace(">B<", ">C<"),
        activity("OK-2", &transaction("2")),
        bad.replace(">B<", ">Z<"),
    ]);
    let seen = read(&xml, recovering());
    assert_eq!(seen.stopped, None);
    assert_eq!(seen.accepted, ["OK-1", "OK-2"]);
    let positions: Vec<_> = seen
        .omitted
        .iter()
        .map(|o| (o.ordinal, o.identifier.clone().unwrap()))
        .collect();
    assert_eq!(
        positions,
        [
            (1, "A".to_owned()),
            (3, "B".to_owned()),
            (4, "C".to_owned()),
            (6, "Z".to_owned())
        ]
    );
    assert_eq!(seen.counts, (2, 0, 4));
    assert!(!seen.complete);

    // A fault that cannot be passed over still names the true position.
    let xml = document(&[
        bad,
        activity("OK", &transaction("1")),
        "<iati-activity><iati-identifier>T".into(),
    ]);
    let xml = xml.strip_suffix("</iati-activities>").unwrap();
    let seen = read(xml, recovering());
    assert_eq!(seen.accepted, ["OK"]);
    assert_eq!(seen.omitted.len(), 1);
    let stopped = seen.stopped.unwrap();
    assert!(stopped.contains(", record 3"), "{stopped}");
    assert!(
        stopped.ends_with(": malformed XML: premature EOF"),
        "{stopped}"
    );
    assert!(!seen.complete);
}

#[test]
fn every_record_omitted_is_a_clean_but_incomplete_end() {
    let xml = document(&[
        activity("A", &transaction("x")),
        activity("B", &transaction("y")),
    ]);
    let seen = read(&xml, recovering());
    assert_eq!(seen.stopped, None);
    assert!(seen.accepted.is_empty());
    assert_eq!(seen.counts, (0, 0, 2));
    assert!(!seen.complete);
    // Without recovery the same input is an error, and an empty collection still is.
    assert!(read(&xml, strict()).stopped.is_some());
    let empty = read("<iati-activities version=\"2.03\"/>", recovering());
    assert!(empty.stopped.unwrap().ends_with(": missing record"));
}

#[test]
fn a_clean_document_is_complete_with_or_without_recovery() {
    let xml = document(&[
        activity("A", &transaction("1")),
        activity("B", &transaction("-2")),
    ]);
    for options in [strict(), recovering()] {
        let seen = read(&xml, options);
        assert_eq!(seen.stopped, None);
        assert_eq!(seen.accepted, ["A", "B"]);
        assert_eq!(seen.amounts, ["1", "-2"]);
        assert!(seen.omitted.is_empty());
        assert!(seen.complete);
        assert_eq!(seen.counts, (2, 0, 0));
    }
}

#[test]
fn malformed_xml_stops_the_document_even_under_recovery() {
    let good = transaction("5");
    let cases = [
        (
            "a tag that closes the wrong element",
            activity("B", &good.replace("</transaction>", "</value>")),
        ),
        (
            "an attribute without its closing quote",
            activity("B", &good.replace("code=\"3\"", "code=\"3")),
        ),
        (
            "two attributes of the same name",
            activity("B", &good.replace("code=\"3\"", "code=\"3\" code=\"4\"")),
        ),
        (
            "a character XML forbids",
            activity("B", &good.replace(">5<", ">5\u{1}<")),
        ),
        (
            "an undeclared namespace prefix",
            activity(
                "B",
                &good.replace("<transaction>", "<transaction><x:note/>"),
            ),
        ),
        (
            "an entity that is not defined",
            activity("B", &good.replace(">5<", ">&nbsp;5<")),
        ),
        (
            "a record inside a record",
            activity("B", &format!("{good}{}", activity("INNER", &good))),
        ),
        (
            "a record inside a scalar",
            activity(
                "B",
                &good.replace(">5<", &format!(">{}<", activity("INNER", ""))),
            ),
        ),
    ];
    for (what, broken) in cases {
        let xml = document(&[
            activity("A", &transaction("1")),
            broken,
            activity("C", &transaction("3")),
        ]);
        let seen = read(&xml, recovering());
        assert_eq!(seen.accepted, ["A"], "{what}");
        assert!(seen.omitted.is_empty(), "{what}");
        assert!(seen.stopped.is_some(), "{what}");
        assert!(!seen.complete, "{what}");
        // The strict reading stops in the same way.
        assert_eq!(read(&xml, strict()).stopped, seen.stopped, "{what}");
    }
}

#[test]
fn a_faulty_record_is_still_checked_as_xml_to_its_end() {
    // The record has a fault that could be passed over, and then stops being XML.
    let first_fault = transaction("x");
    let cases = [
        (
            "a wrong closing tag",
            "<title><narrative>t</title></narrative>".to_owned(),
        ),
        (
            "a forbidden character",
            "<title><narrative>\u{b}</narrative></title>".to_owned(),
        ),
        ("a nested record", activity("INNER", "")),
        (
            "an unclosed attribute",
            "<title xml:lang=\"en><narrative>t</narrative></title>".to_owned(),
        ),
    ];
    for (what, later) in cases {
        let xml = document(&[
            activity("A", &transaction("1")),
            activity("B", &format!("{first_fault}{later}")),
            activity("C", &transaction("3")),
        ]);
        let seen = read(&xml, recovering());
        assert_eq!(seen.accepted, ["A"], "{what}");
        // Nothing is reported as omitted until the record has closed properly.
        assert!(seen.omitted.is_empty(), "{what}");
        assert!(seen.stopped.is_some(), "{what}");
        assert!(!seen.complete, "{what}");
    }

    // The document ends inside the faulty record, at every possible byte.
    let whole = document(&[
        activity("A", &transaction("1")),
        activity("B", &first_fault),
        activity("C", &transaction("3")),
    ]);
    let begin = whole
        .find("<iati-activity default-currency=\"USD\"><iati-identifier>B")
        .unwrap();
    let end = whole
        .find("<iati-activity default-currency=\"USD\"><iati-identifier>C")
        .unwrap();
    for cut in begin + 1..end {
        let seen = read(&whole[..cut], recovering());
        assert_eq!(seen.accepted, ["A"], "cut at {cut}");
        assert!(seen.omitted.is_empty(), "cut at {cut}");
        assert!(seen.stopped.is_some(), "cut at {cut}");
        assert!(!seen.complete, "cut at {cut}");
    }
    // Cut after the faulty record has closed, the omission is reported and the
    // document is still refused as truncated.
    for cut in end..whole.len() - 1 {
        let seen = read(&whole[..cut], recovering());
        assert_eq!(seen.omitted.len(), 1, "cut at {cut}");
        assert!(seen.stopped.is_some(), "cut at {cut}");
        assert!(!seen.complete, "cut at {cut}");
    }
}

#[test]
fn limits_stop_the_document_even_under_recovery() {
    let many = activity("B", &transaction("5").repeat(4));
    let xml = document(&[
        activity("A", &transaction("1")),
        many,
        activity("C", &transaction("3")),
    ]);
    let options = Options {
        max_transactions: 3,
        ..recovering()
    };
    let seen = read(&xml, options);
    assert_eq!(seen.accepted, ["A"]);
    assert!(seen.omitted.is_empty());
    let stopped = seen.stopped.unwrap();
    assert!(
        stopped.ends_with(": reader limit: transactions"),
        "{stopped}"
    );

    // A faulty record cannot be used to read past the size allowed for one record.
    let large = activity(
        "B",
        &format!(
            "{}{}",
            transaction("x"),
            "<title><narrative>t</narrative></title>".repeat(64)
        ),
    );
    let xml = document(&[
        activity("A", &transaction("1")),
        large,
        activity("C", &transaction("3")),
    ]);
    let options = Options {
        max_record: 1024,
        ..recovering()
    };
    let seen = read(&xml, options);
    assert_eq!(seen.accepted, ["A"]);
    assert!(seen.omitted.is_empty());
    let stopped = seen.stopped.unwrap();
    assert!(
        stopped.ends_with(": reader limit: token or record bytes"),
        "{stopped}"
    );
    assert!(!seen.complete);
}

#[test]
fn faults_outside_a_record_are_never_passed_over() {
    let cases = [
        (
            "an unexpected child of the collection",
            format!(
                "<iati-activities version=\"2.03\">{}<note/>{}</iati-activities>",
                activity("A", &transaction("1")),
                activity("C", &transaction("3"))
            ),
            "malformed XML: unexpected child or nested record",
        ),
        (
            "text between records",
            format!(
                "<iati-activities version=\"2.03\">{}stray{}</iati-activities>",
                activity("A", &transaction("1")),
                activity("C", &transaction("3"))
            ),
            "malformed XML: text in element-only content",
        ),
        (
            "a version this reader does not map",
            format!(
                "<iati-activities version=\"1.05\">{}</iati-activities>",
                activity("A", &transaction("1"))
            ),
            "unsupported version 1.05. This reader accepts IATI 2.03, and 2.01 and 2.02 with the legacy option",
        ),
    ];
    for (what, xml, reason) in cases {
        let seen = read(&xml, recovering());
        assert!(seen.omitted.is_empty(), "{what}");
        let stopped = seen.stopped.expect(what);
        assert!(
            stopped.ends_with(&format!(": {reason}")),
            "{what}: {stopped}"
        );
        assert!(!seen.complete, "{what}");
    }
}

#[test]
fn organisations_are_passed_over_the_same_way() {
    let organisation = |id: &str, name: &str| {
        format!(
            "<iati-organisation><organisation-identifier>{id}</organisation-identifier>{name}\
             </iati-organisation>"
        )
    };
    let named = "<name><narrative>Example</narrative></name>";
    let xml = format!(
        "<iati-organisations version=\"2.03\">{}{}{}</iati-organisations>",
        organisation("XM-A", named),
        organisation("XM-B", ""),
        organisation("XM-C", named),
    );
    let seen = read(&xml, recovering());
    assert_eq!(seen.stopped, None);
    assert_eq!(seen.accepted, ["XM-A", "XM-C"]);
    assert_eq!(seen.counts, (0, 2, 1));
    let [omitted] = seen.omitted.as_slice() else {
        panic!("one omitted record expected");
    };
    assert_eq!(omitted.kind, RecordKind::Organisation);
    assert_eq!(omitted.ordinal, 2);
    assert_eq!(omitted.identifier.as_deref(), Some("XM-B"));
    assert!(
        omitted
            .error
            .to_string()
            .ends_with(": missing organisation name")
    );
    assert!(matches!(omitted.error, ParseError::At { .. }));
}

#[test]
fn the_activity_iterator_skips_omitted_records_and_counts_them() {
    let xml = document(&[
        activity("A", &transaction("1")),
        activity("B", &transaction("x")),
        activity("C", &transaction("3")),
    ]);
    let mut rows = with_options(xml.as_bytes(), recovering());
    let ids: Vec<String> = rows
        .by_ref()
        .map(|a| a.map(|a| a.iati_identifier))
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(ids, ["A", "C"]);
    assert_eq!(rows.document().omitted_count, 1);
    assert!(!rows.document().complete);
}

#[test]
fn a_single_record_document_can_be_omitted_whole() {
    let seen = read(&activity("ONLY", &transaction("x")), recovering());
    assert_eq!(seen.stopped, None);
    assert!(seen.accepted.is_empty());
    assert_eq!(seen.counts, (0, 0, 1));
    assert_eq!(seen.omitted[0].identifier.as_deref(), Some("ONLY"));
    assert!(!seen.complete);
}
