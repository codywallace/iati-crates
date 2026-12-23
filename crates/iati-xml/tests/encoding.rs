// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Input encodings. Every fixture is synthetic.
use iati_types::Activity;
use iati_xml::{Options, ParseError, activities, with_options};
use std::io::BufReader;

/// Text beyond ASCII, beyond Latin-1 and beyond the Basic Multilingual Plane, so a
/// UTF-16 reading has to join a surrogate pair.
const TITLE: &str = "Caf\u{e9} \u{4e16}\u{754c} \u{1f30d}";

fn document(declaration: &str, title: &str) -> String {
    format!(
        "{declaration}<iati-activities version=\"2.03\">\
         <iati-activity default-currency=\"USD\"><iati-identifier>XM-DEMO-1</iati-identifier>\
         <title><narrative>{title}</narrative></title>\
         <transaction><transaction-type code=\"3\"/><transaction-date iso-date=\"2020-01-02\"/>\
         <value value-date=\"2020-01-02\">5</value></transaction></iati-activity>\
         <iati-activity default-currency=\"USD\"><iati-identifier>XM-DEMO-2</iati-identifier>\
         <transaction><transaction-type code=\"3\"/><transaction-date iso-date=\"2020-02-03\"/>\
         <value value-date=\"2020-02-03\">-7.25</value></transaction></iati-activity>\
         </iati-activities>\n"
    )
}

fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
    let mark: u16 = 0xfeff;
    std::iter::once(mark)
        .chain(text.encode_utf16())
        .flat_map(|unit| {
            if big_endian {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            }
        })
        .collect()
}

fn read(bytes: &[u8]) -> Result<Vec<Activity>, ParseError> {
    activities(bytes).collect()
}

/// The cause without its location.
fn cause(bytes: &[u8]) -> String {
    match read(bytes).expect_err("the input must be refused") {
        ParseError::At { cause, .. } => cause.to_string(),
        other => other.to_string(),
    }
}

#[test]
fn utf16_with_a_byte_order_mark_reads_the_same_in_both_byte_orders() {
    let expected = read(document("", TITLE).as_bytes()).unwrap();
    assert_eq!(expected.len(), 2);
    assert_eq!(expected[0].details.narratives[0].text, TITLE);
    assert_eq!(
        expected[1].transactions[0].value.amount.to_string(),
        "-7.25"
    );
    for big_endian in [false, true] {
        let order = if big_endian { "UTF-16BE" } else { "UTF-16LE" };
        for declaration in [
            String::new(),
            "<?xml version=\"1.0\"?>".to_owned(),
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>".to_owned(),
            "<?xml version='1.0' encoding='utf-16'?>".to_owned(),
            format!("<?xml version=\"1.0\" encoding=\"{order}\"?>"),
        ] {
            let bytes = utf16(&document(&declaration, TITLE), big_endian);
            assert_eq!(read(&bytes).unwrap(), expected, "{order} {declaration}");
            // A source that hands over a few bytes at a time splits code units and
            // surrogate pairs at every possible place.
            for capacity in [1, 2, 3, 5, 7] {
                let slow = BufReader::with_capacity(capacity, bytes.as_slice());
                let seen: Vec<Activity> = activities(slow).collect::<Result<_, _>>().unwrap();
                assert_eq!(
                    seen, expected,
                    "{order} {declaration} in reads of {capacity}"
                );
            }
        }
    }
}

#[test]
fn invalid_utf16_is_refused_and_never_repaired() {
    let good = utf16(&document("", TITLE), false);
    assert!(read(&good).is_ok());

    // An odd number of bytes.
    let mut odd = good.clone();
    odd.pop();
    assert_eq!(
        cause(&odd),
        "malformed XML: UTF-16 input ends inside a character"
    );

    // A high surrogate that no low surrogate follows, and a low one on its own.
    let position = |bytes: &[u8], unit: u16| {
        bytes
            .chunks(2)
            .position(|pair| pair == unit.to_le_bytes())
            .unwrap()
            * 2
    };
    let high = position(&good, 0xd83c);
    let mut lone_high = good.clone();
    lone_high[high + 2..high + 4].copy_from_slice(&u16::from(b'x').to_le_bytes());
    assert_eq!(
        cause(&lone_high),
        "malformed XML: unpaired UTF-16 surrogate"
    );
    let mut lone_low = good.clone();
    lone_low[high..high + 2].copy_from_slice(&u16::from(b'x').to_le_bytes());
    assert_eq!(cause(&lone_low), "malformed XML: unpaired UTF-16 surrogate");

    // The input stops between the two halves of a pair.
    assert_eq!(
        cause(&good[..high + 2]),
        "malformed XML: UTF-16 input ends inside a character"
    );
    // It stops at a character boundary, inside the document.
    assert_eq!(cause(&good[..high]), "malformed XML: premature EOF");
    // A mark and nothing else is not a document.
    assert_eq!(cause(&[0xff, 0xfe]), "missing record");
    assert_eq!(cause(&[0xfe, 0xff]), "missing record");
}

#[test]
fn other_marks_and_unmarked_utf16_are_named() {
    assert_eq!(cause(&[0xff]), "malformed XML: invalid byte order mark");
    assert_eq!(
        cause(&[0xfe, 0xfe, b'<', 0]),
        "malformed XML: invalid byte order mark"
    );
    assert_eq!(
        cause(&[0xff, 0xff, b'<', 0]),
        "malformed XML: invalid byte order mark"
    );

    let text = document("", "plain");
    let mut utf32_le = vec![0xff, 0xfe, 0, 0];
    utf32_le.extend(text.chars().flat_map(|c| (c as u32).to_le_bytes()));
    assert_eq!(cause(&utf32_le), "unsupported encoding UTF-32");
    let mut utf32_be = vec![0, 0, 0xfe, 0xff];
    utf32_be.extend(text.chars().flat_map(|c| (c as u32).to_be_bytes()));
    assert_eq!(cause(&utf32_be), "unsupported encoding UTF-32");

    for big_endian in [false, true] {
        let unmarked = utf16(&text, big_endian)[2..].to_vec();
        assert_eq!(
            cause(&unmarked),
            "unsupported encoding UTF-16 without a byte order mark"
        );
    }
}

#[test]
fn the_declaration_must_agree_with_the_bytes() {
    // UTF-16 is announced but the bytes are UTF-8.
    for name in ["UTF-16", "utf-16le", "UTF-16BE"] {
        let declared = document(&format!("<?xml version=\"1.0\" encoding=\"{name}\"?>"), "x");
        assert_eq!(
            cause(declared.as_bytes()),
            format!("unsupported encoding {name} without a byte order mark")
        );
    }
    // The bytes are UTF-16 but another encoding is announced.
    for (big_endian, name) in [
        (false, "UTF-8"),
        (true, "UTF-8"),
        (false, "UTF-16BE"),
        (true, "UTF-16LE"),
        (false, "ISO-8859-1"),
    ] {
        let declared = document(&format!("<?xml version=\"1.0\" encoding=\"{name}\"?>"), "x");
        assert_eq!(
            cause(&utf16(&declared, big_endian)),
            format!(
                "unsupported encoding {name} declared in input that carries a UTF-16 byte order mark"
            )
        );
    }
    // Any other encoding is refused by name and the supported ones are listed.
    let other = document("<?xml version=\"1.0\" encoding=\"windows-1252\"?>", "x");
    assert_eq!(
        cause(other.as_bytes()),
        "unsupported encoding windows-1252. This reader accepts UTF-8 and UTF-16 with a byte \
         order mark"
    );
}

#[test]
fn utf8_is_read_with_or_without_its_mark_and_under_either_spelling() {
    let expected = read(document("", TITLE).as_bytes()).unwrap();
    for declaration in [
        "",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>",
        "<?xml version='1.0' encoding='utf8'?>",
    ] {
        let text = document(declaration, TITLE);
        assert_eq!(read(text.as_bytes()).unwrap(), expected, "{declaration}");
        let mut marked = vec![0xef, 0xbb, 0xbf];
        marked.extend_from_slice(text.as_bytes());
        assert_eq!(read(&marked).unwrap(), expected, "marked {declaration}");
    }
}

#[test]
fn other_encodings_are_refused_and_never_guessed() {
    let title = "Caf\u{e9} \u{a3}5";
    let latin1 = |text: &str| -> Vec<u8> {
        text.chars()
            .map(|c| u8::try_from(u32::from(c)).expect("a Latin-1 character"))
            .collect()
    };
    // Declared ISO-8859-1 is named in the refusal, whatever the bytes are.
    for name in ["ISO-8859-1", "iso-8859-1"] {
        let declared = document(
            &format!("<?xml version=\"1.0\" encoding=\"{name}\"?>"),
            title,
        );
        for bytes in [latin1(&declared), declared.into_bytes()] {
            assert_eq!(
                cause(&bytes),
                format!(
                    "unsupported encoding {name}. This reader accepts UTF-8 and UTF-16 with a \
                     byte order mark"
                )
            );
        }
    }
    // The same bytes without a declaration are simply not UTF-8.
    let refusal = cause(&latin1(&document("", title)));
    assert!(refusal.starts_with("encoding: "), "{refusal}");
}

#[test]
fn offsets_count_bytes_of_the_utf8_form() {
    // The second record has an impossible date. Its position is reported the same
    // way whatever the encoding of the source.
    let broken = document("", TITLE).replace("2020-02-03", "2020-02-30");
    let offset = |bytes: &[u8]| match read(bytes).unwrap_err() {
        ParseError::At {
            offset,
            ordinal,
            id,
            ..
        } => (offset, ordinal, id),
        other => panic!("{other}"),
    };
    let plain = offset(broken.as_bytes());
    assert_eq!(plain.1, 2);
    assert_eq!(plain.2.as_deref(), Some("XM-DEMO-2"));
    assert!(plain.0 > 0 && plain.0 < broken.len() as u64);
    assert_eq!(offset(&utf16(&broken, false)), plain);
    assert_eq!(offset(&utf16(&broken, true)), plain);
}

#[test]
fn the_options_reader_decodes_too() {
    let bytes = utf16(&document("", TITLE), true);
    let options = Options {
        extended: true,
        legacy: true,
        ..Options::default()
    };
    let rows: Vec<Activity> = with_options(bytes.as_slice(), options)
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].details.narratives[0].text, TITLE);
}
