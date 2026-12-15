// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "parquet")]
use arrow_array::Decimal128Array;
use iati_arrow::{Occurrence, write_parquet};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
#[test]
fn signed_12_place_roundtrip_and_reject() {
    let xml = "<iati-activity default-currency='USD'><iati-identifier>A</iati-identifier><transaction><transaction-type code='3'/><transaction-date iso-date='2024-02-29'/><value value-date='2024-02-28'>-1.000000000001</value></transaction></iati-activity>";
    for ok in [true, false] {
        let x = if ok {
            xml.to_string()
        } else {
            xml.replace("000000000001", "0000000000001")
        };
        let a = iati_xml::parse_activity(&x).unwrap();
        let rows = Occurrence {
            snapshot: "test",
            dataset: "D",
            activity_ordinal: 1,
            activity: &a,
        }
        .rows();
        let f = tempfile::NamedTempFile::new().unwrap();
        let wrote = write_parquet(f.as_file(), rows, 1, None);
        assert_eq!(wrote.is_ok(), ok);
        if ok {
            let mut r = ParquetRecordBatchReaderBuilder::try_new(f.reopen().unwrap())
                .unwrap()
                .build()
                .unwrap();
            let batch = r.next().unwrap().unwrap();
            let nums = batch
                .column_by_name("amount")
                .unwrap()
                .as_any()
                .downcast_ref::<Decimal128Array>()
                .unwrap();
            assert_eq!(nums.value(0), -1_000_000_000_001);
        }
    }
}

#[test]
fn repeated_dimensions_never_multiply_a_flow() {
    use iati_arrow::{allocate, coefficient};
    use iati_types::Decimal;
    let xml = "<iati-activity default-currency='USD'><iati-identifier>A</iati-identifier><recipient-country code='GB' percentage='60'/><recipient-country code='US' percentage='40'/><sector code='A' percentage='10'/><sector code='B' percentage='80'/><sector code='C' percentage='10'/><transaction><transaction-type code='3'/><transaction-date iso-date='2024-02-29'/><value value-date='2024-02-28'>-1.000000000001</value></transaction></iati-activity>";
    let a = iati_xml::with_options(
        xml.as_bytes(),
        iati_xml::Options {
            extended: true,
            ..Default::default()
        },
    )
    .next()
    .unwrap()
    .unwrap();
    let weights = |name: &str| {
        a.details
            .allocations
            .iter()
            .filter(|x| x.dimension == name)
            .map(|x| x.percentage.unwrap())
            .collect::<Vec<_>>()
    };
    let amount = a.transactions[0].value.amount;
    let countries = allocate(amount, &weights("recipient-country")).unwrap();
    let mut cells = vec![];
    for subtotal in countries {
        let sectors = allocate(
            Decimal::from_i128_with_scale(subtotal, 12),
            &weights("sector"),
        )
        .unwrap();
        assert_eq!(sectors.iter().sum::<i128>(), subtotal);
        cells.extend(sectors);
    }
    assert_eq!(cells.len(), 6);
    assert_eq!(cells.iter().sum::<i128>(), coefficient(amount).unwrap());
    assert!(allocate(amount, &[Decimal::from(-1), Decimal::from(101)]).is_err());
}

#[test]
fn bounded_keys_and_parent_currency() {
    let one = |currency: &str| {
        iati_xml::parse_activity(&format!("<iati-activity default-currency='{currency}'><iati-identifier>repeat</iati-identifier><transaction><transaction-type code='3'/><transaction-date iso-date='2020-01-01'/><value value-date='2020-01-01'>5</value></transaction></iati-activity>")).unwrap()
    };
    let (a, b) = (one("GBP"), one("EUR"));
    let first = Occurrence {
        snapshot: "s",
        dataset: "d",
        activity_ordinal: 1,
        activity: &a,
    };
    let second = Occurrence {
        activity_ordinal: 2,
        activity: &b,
        ..first
    };
    for bad in [0, 2, u64::MAX] {
        assert!(first.row(bad).is_err());
    }
    assert_eq!(first.row(1).unwrap().transaction_ordinal(), 1);
    let r = || first.rows().next().unwrap();
    assert!(iati_arrow::batch(&[r(), r()], None).is_err());
    assert!(write_parquet(Vec::new(), [r(), r()], 1, None).is_err());
    let batch = iati_arrow::batch(&[r(), second.rows().next().unwrap()], None).unwrap();
    let currencies = batch
        .column_by_name("currency")
        .unwrap()
        .as_any()
        .downcast_ref::<arrow_array::StringArray>()
        .unwrap();
    assert_eq!((currencies.value(0), currencies.value(1)), ("GBP", "EUR"));
}
