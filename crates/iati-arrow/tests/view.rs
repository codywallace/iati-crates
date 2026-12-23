// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use arrow_array::{
    Array, Date32Array, Decimal128Array, RecordBatch, StringArray, UInt64Array, cast::AsArray,
};
use iati_arrow::{
    Occurrence,
    view::{Basis, Batches, Builder, Codes, Kind, Table},
};
use iati_types::{Activity, Decimal};

const UNIT: i128 = 1_000_000_000_000;

fn activities(body: &str) -> Vec<Activity> {
    let xml = format!("<iati-activities version='2.03'>{body}</iati-activities>");
    let options = iati_xml::Options {
        extended: true,
        ..Default::default()
    };
    iati_xml::with_options(xml.as_bytes(), options)
        .collect::<Result<_, _>>()
        .unwrap()
}
fn transaction(code: &str, day: &str, value: &str, extra: &str) -> String {
    format!(
        "<transaction><transaction-type code='{code}'/><transaction-date iso-date='{day}'/>\
         <value value-date='{day}'>{value}</value>{extra}</transaction>"
    )
}
fn activity(id: &str, currency: &str, body: &str) -> String {
    let currency = if currency.is_empty() {
        String::new()
    } else {
        format!(" default-currency='{currency}'")
    };
    format!(
        "<iati-activity{currency}><iati-identifier>{id}</iati-identifier>{body}</iati-activity>"
    )
}
fn build<'p>(mut view: Builder<'p>, input: &[Activity]) -> (Batches, Builder<'p>) {
    for (n, activity) in input.iter().enumerate() {
        view.push(Occurrence {
            snapshot: "s1",
            dataset: "demo",
            activity_ordinal: n as u64 + 1,
            activity,
        })
        .unwrap();
    }
    (view.finish().unwrap(), view)
}
fn text(batch: &RecordBatch, name: &str) -> Vec<Option<String>> {
    let column = batch.column_by_name(name).unwrap();
    let column = column.as_any().downcast_ref::<StringArray>().unwrap();
    column.iter().map(|v| v.map(str::to_owned)).collect()
}
fn amounts(batch: &RecordBatch, name: &str) -> Vec<Option<i128>> {
    let column = batch.column_by_name(name).unwrap();
    let column = column.as_any().downcast_ref::<Decimal128Array>().unwrap();
    column.iter().collect()
}
fn ordinals(batch: &RecordBatch, name: &str) -> Vec<u64> {
    let column = batch.column_by_name(name).unwrap();
    let column = column.as_any().downcast_ref::<UInt64Array>().unwrap();
    column.values().to_vec()
}
fn some(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|v| Some((*v).to_owned())).collect()
}

#[test]
fn every_declared_column_is_written_with_its_type() {
    let input = activities(&activity("A", "", &transaction("3", "2020-01-03", "1", "")));
    let rates = rates();
    let usd = "USD".parse().unwrap();
    let (batches, _) = build(Builder::new().pricing((&usd, &rates)), &input);
    for table in Table::ALL {
        let batch = batches.get(table).unwrap();
        let schema = batch.schema();
        assert_eq!(schema.metadata()["iati.schema"], table.id());
        assert_eq!(schema.metadata()["iati.table"], table.name());
        assert_eq!(schema.metadata()["iati.key"], table.key().join(","));
        for column in table.key() {
            assert!(schema.field_with_name(column).is_ok(), "{column}");
        }
        assert_eq!(schema.fields().len(), table.columns().len());
        for (field, column) in schema.fields().iter().zip(table.columns()) {
            assert_eq!(field.name(), column.name);
            assert_eq!(field.data_type(), &column.kind.data_type());
            assert_eq!(field.is_nullable(), column.nullable);
            assert!(field.metadata().is_empty());
            assert!(!column.about.is_empty() && column.about.ends_with('.'));
        }
        for key in table.key() {
            let column = table.columns().iter().find(|c| c.name == *key).unwrap();
            assert!(matches!(column.kind, Kind::Text | Kind::Ordinal));
        }
        assert_eq!(table.schema(), schema);
    }
    assert_eq!(Table::Recipients.id(), Table::Sectors.id());
    assert_ne!(Table::Recipients.policy(), Table::Sectors.policy());
    // Without rates the valuations table is absent, never empty.
    let (plain, _) = build(Builder::new(), &input);
    assert!(plain.get(Table::Valuations).is_none());
    assert_eq!(plain.iter().count(), 5);
}

#[test]
fn repeated_identifiers_stay_distinct_occurrences() {
    let one = activity(
        "XM-DEMO-REPEAT",
        "GBP",
        &(transaction("3", "2020-01-03", "100", "") + &transaction("3", "2020-01-03", "100", "")),
    );
    let input = activities(&(one.clone() + &one));
    let (batches, view) = build(Builder::new(), &input);
    let t = &batches.transactions;
    assert_eq!(t.num_rows(), 4);
    assert_eq!(ordinals(t, "activity_ordinal"), [1, 1, 2, 2]);
    assert_eq!(ordinals(t, "transaction_ordinal"), [1, 2, 1, 2]);
    assert_eq!(text(t, "activity_id"), some(&["XM-DEMO-REPEAT"; 4]));
    assert_eq!(amounts(t, "amount"), [Some(100 * UNIT); 4]);
    assert_eq!(batches.activities.num_rows(), 2);
    assert_eq!(ordinals(&batches.activities, "transactions"), [2, 2]);
    let summary = view.summary();
    assert_eq!((summary.activities, summary.transactions), (2, 4));
    assert_eq!(summary.rows(Table::Transactions), 4);
    assert_eq!(summary.rows(Table::Recipients), 4);
    assert_eq!(summary.recipients[&Basis::Undeclared], 4);

    // The same or an earlier key is refused and leaves the builder unchanged.
    let mut view = Builder::new();
    let first = Occurrence {
        snapshot: "s1",
        dataset: "demo",
        activity_ordinal: 2,
        activity: &input[0],
    };
    view.push(first).unwrap();
    for ordinal in [0, 1, 2] {
        let again = Occurrence {
            activity_ordinal: ordinal,
            ..first
        };
        assert!(view.push(again).is_err());
    }
    for (snapshot, dataset) in [("", "demo"), ("s1", " "), ("s0", "demo"), ("s1", "a")] {
        let other = Occurrence {
            snapshot,
            dataset,
            activity_ordinal: 9,
            ..first
        };
        assert!(view.push(other).is_err());
    }
    assert_eq!(view.buffered(), 2);
    assert_eq!(view.finish().unwrap().transactions.num_rows(), 2);
    assert_eq!(view.buffered(), 0);
    // Draining keeps the key order, so a later batch cannot repeat an occurrence.
    assert!(view.push(first).is_err());
    let next = Occurrence {
        activity_ordinal: 3,
        ..first
    };
    view.push(next).unwrap();
    assert_eq!(view.summary().transactions, 4);
}

#[test]
fn a_missing_currency_is_a_visible_row() {
    let body = transaction("3", "2020-01-03", "5", "")
        + "<transaction><transaction-type code='3'/><transaction-date iso-date='2020-01-04'/>\
           <value value-date='2020-01-04' currency='EUR'>7</value></transaction>";
    let input = activities(&(activity("A", "", &body) + &activity("B", "USD", &body)));
    let (batches, view) = build(Builder::new(), &input);
    let t = &batches.transactions;
    assert_eq!(
        text(t, "currency"),
        [
            None,
            Some("EUR".into()),
            Some("USD".into()),
            Some("EUR".into())
        ]
    );
    assert_eq!(
        text(t, "currency_source"),
        some(&["missing", "explicit", "default-currency", "explicit"])
    );
    assert_eq!(view.summary().missing_currency, 1);
    assert_eq!(text(&batches.recipients, "currency"), text(t, "currency"));
    let dates = t.column_by_name("transaction_date").unwrap();
    let dates = dates.as_any().downcast_ref::<Date32Array>().unwrap();
    assert_eq!(dates.value(0), 18264);
    assert!(!t.column_by_name("value_date").unwrap().is_null(0));
}

#[test]
fn an_unrepresentable_amount_rejects_the_occurrence_whole() {
    // Twenty-seven integer digits do not fit beside twelve decimal places.
    let body = transaction("3", "2020-01-03", "5", "")
        + &transaction("3", "2020-01-03", "100000000000000000000000000", "");
    let bad = activities(&activity("A", "USD", &body));
    let good = activities(&activity(
        "B",
        "USD",
        &transaction("3", "2020-01-03", "5", ""),
    ));
    let mut view = Builder::new();
    let occurrence = |n, activity| Occurrence {
        snapshot: "s1",
        dataset: "demo",
        activity_ordinal: n,
        activity,
    };
    assert!(view.push(occurrence(1, &bad[0])).is_err());
    assert_eq!(view.summary().transactions, 0);
    // The rejected occurrence left no partial rows behind.
    view.push(occurrence(1, &good[0])).unwrap();
    let batches = view.finish().unwrap();
    assert_eq!(batches.transactions.num_rows(), 1);
    assert_eq!(batches.recipients.num_rows(), 1);
    assert_eq!(text(&batches.transactions, "activity_id"), some(&["B"]));
}

#[test]
fn floating_point_noise_is_rounded_and_the_published_text_kept() {
    // Real publications carry amounts such as 41.04525792497902.
    let split = "<recipient-country code='KE' percentage='60'/>\
                 <recipient-country code='TZ' percentage='40'/>";
    let body = [
        transaction("3", "2020-01-03", "41.04525792497902", ""),
        transaction("3", "2020-01-03", "-0.0000000000005", ""),
        transaction("3", "2020-01-03", "0.0000000000015", ""),
        transaction("3", "2020-01-03", "7.500000000000", ""),
    ]
    .concat();
    let input = activities(&activity("A", "USD", &format!("{split}{body}")));
    let (batches, view) = build(Builder::new(), &input);
    let stored = amounts(&batches.transactions, "amount");
    // Half to even: 41.045257924979|02 down, -0.5 units to zero, 1.5 units to two.
    assert_eq!(
        stored,
        [
            Some(41_045_257_924_979),
            Some(0),
            Some(2),
            Some(7_500_000_000_000)
        ]
    );
    assert_eq!(
        text(&batches.transactions, "exact_amount"),
        [
            Some("41.04525792497902".into()),
            Some("-0.0000000000005".into()),
            Some("0.0000000000015".into()),
            None
        ]
    );
    assert_eq!(view.summary().rounded, 3);
    assert_eq!(view.summary().transactions, 4);
    // Shares divide the stored amount, so they still add up to it exactly.
    let shares = amounts(&batches.recipients, "amount");
    let owners = ordinals(&batches.recipients, "transaction_ordinal");
    for (ordinal, whole) in stored.iter().enumerate() {
        let parts: i128 = owners
            .iter()
            .zip(&shares)
            .filter(|(owner, _)| **owner == ordinal as u64 + 1)
            .map(|(_, part)| part.unwrap())
            .sum();
        assert_eq!(Some(parts), *whole);
    }
}

#[test]
fn an_unusable_classification_keeps_the_payment_unresolved() {
    let geography = "<recipient-country code='KE'/><recipient-country/>";
    let sectors = "<sector code='11110' percentage='150'/>";
    let body = transaction("3", "2020-01-03", "9", "");
    let input = activities(&activity(
        "A",
        "USD",
        &format!("{geography}{sectors}{body}"),
    ));
    let (batches, view) = build(Builder::new(), &input);
    // The declarations are kept as written, with an empty code where none was given.
    assert_eq!(
        text(&batches.allocations, "code"),
        some(&["KE", "", "11110"])
    );
    for (table, reason) in [
        (&batches.recipients, "a classification has no code"),
        (&batches.sectors, "a percentage lies outside 0 to 100"),
    ] {
        assert_eq!(text(table, "basis"), some(&["unresolved"]));
        assert_eq!(text(table, "reason"), some(&[reason]));
        assert_eq!(text(table, "code"), [None]);
        assert_eq!(amounts(table, "amount"), [Some(9 * UNIT)]);
    }
    assert_eq!(view.summary().recipients[&Basis::Unresolved], 1);
}

#[test]
fn a_percentage_is_stored_as_published_even_out_of_range() {
    let sectors = "<sector code='11110' percentage='150'/><sector code='11120' percentage='-5.5'/>\
                   <sector code='11130' percentage='1000'/><sector code='11140'/>";
    let body = transaction("3", "2020-01-03", "9", "");
    let input = activities(&activity("A", "USD", &format!("{sectors}{body}")));
    let (batches, _) = build(Builder::new(), &input);
    // A reader can see what was published. Only a value the column cannot hold,
    // three integer digits at most, is left empty.
    let scale = 10i128.pow(28);
    assert_eq!(
        amounts(&batches.allocations, "percentage"),
        [Some(150 * scale), Some(-55 * scale / 10), None, None]
    );
    // The share table still leaves the payment whole and says why.
    assert_eq!(text(&batches.sectors, "basis"), some(&["unresolved"]));
    assert_eq!(
        text(&batches.sectors, "reason"),
        some(&["a percentage lies outside 0 to 100"])
    );
    assert_eq!(amounts(&batches.sectors, "amount"), [Some(9 * UNIT)]);
}

#[test]
fn a_record_that_asks_for_too_much_output_is_refused_before_any_row() {
    // A megabyte of identifier repeated on every row: a small file that would need
    // gigabytes of output, and more than one Arrow text column can address.
    let long = "X".repeat(1 << 20);
    let payments = transaction("3", "2020-01-03", "1", "").repeat(1_100);
    let sectors = "<sector code='11110' percentage='50'/><sector code='11120' percentage='50'/>";
    let input = activities(
        &[
            activity("A", "USD", &transaction("3", "2020-01-03", "9", "")),
            activity(&long, "USD", &payments),
            // Many declarations on many transactions multiply in the same way:
            // 1,200 declarations on 13,000 transactions allow 15.6 million rows.
            activity(
                "C",
                "USD",
                &format!(
                    "{}{}",
                    sectors.repeat(600),
                    transaction("3", "2020-01-03", "1", "").repeat(13_000)
                ),
            ),
            activity("D", "USD", &transaction("3", "2020-01-04", "2", "")),
        ]
        .concat(),
    );
    let mut view = Builder::new();
    let mut refused = vec![];
    for (n, activity) in input.iter().enumerate() {
        let pushed = view.push(Occurrence {
            snapshot: "s1",
            dataset: "demo",
            activity_ordinal: n as u64 + 1,
            activity,
        });
        if let Err(error) = pushed {
            refused.push((n + 1, error.to_string()));
        }
    }
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert_eq!((refused[0].0, refused[1].0), (2, 3));
    assert!(refused[0].1.contains("1024 MiB"), "{}", refused[0].1);
    assert!(refused[1].1.contains("rows"), "{}", refused[1].1);
    // Nothing of a refused activity was appended, and the builder goes on.
    let batches = view.finish().unwrap();
    assert_eq!(text(&batches.activities, "activity_id"), some(&["A", "D"]));
    assert_eq!(ordinals(&batches.transactions, "activity_ordinal"), [1, 4]);
    assert_eq!(batches.allocations.num_rows(), 0);
    assert_eq!(view.summary().transactions, 2);

    // Draining resets the budget: the same weight spread over batches is accepted.
    let ordinary = activities(&activity("E", "USD", &payments));
    let mut view = Builder::new();
    for round in 1..=3u64 {
        view.push(Occurrence {
            snapshot: "s1",
            dataset: "demo",
            activity_ordinal: round,
            activity: &ordinary[0],
        })
        .unwrap();
        assert_eq!(view.finish().unwrap().transactions.num_rows(), 1_100);
    }
}

/// Recipient rows as (code, basis, share of the amount).
fn recipients(geography: &str, own: &str, tolerance: &str) -> Vec<(Option<String>, String, i128)> {
    let body = geography.to_owned() + &transaction("3", "2020-01-03", "-1.000000000001", own);
    let input = activities(&activity("A", "USD", &body));
    let (batches, _) = build(Builder::new().tolerance(tolerance.parse().unwrap()), &input);
    let r = &batches.recipients;
    let parts = amounts(r, "amount");
    // Every policy outcome keeps the transaction whole.
    assert_eq!(parts.iter().flatten().sum::<i128>(), -UNIT - 1);
    assert_eq!(
        ordinals(r, "share_ordinal"),
        (1..=parts.len() as u64).collect::<Vec<_>>()
    );
    text(r, "code")
        .into_iter()
        .zip(text(r, "basis"))
        .zip(parts)
        .map(|((code, basis), part)| (code, basis.unwrap(), part.unwrap()))
        .collect()
}
fn row(code: &str, basis: &str, part: i128) -> (Option<String>, String, i128) {
    (
        Some(code.to_owned()).filter(|c| !c.is_empty()),
        basis.to_owned(),
        part,
    )
}

#[test]
fn recipients_divide_each_transaction_once() {
    let whole = -UNIT - 1;
    let ke = "<recipient-country code='KE'/>";
    assert_eq!(recipients("", "", "0"), [row("", "undeclared", whole)]);
    assert_eq!(recipients(ke, "", "0"), [row("KE", "activity", whole)]);
    assert_eq!(
        recipients("<recipient-country code='KE' percentage='100.0'/>", "", "0"),
        [row("KE", "activity", whole)]
    );
    // A transaction's own recipient replaces the activity split.
    let split = "<recipient-country code='KE' percentage='60'/>\
                 <recipient-country code='TZ' percentage='40'/>";
    assert_eq!(
        recipients(split, "<recipient-country code='UG'/>", "0"),
        [row("UG", "transaction", whole)]
    );
    assert_eq!(
        recipients(split, "<recipient-region code='298'/>", "0"),
        [row("298", "transaction", whole)]
    );
    // Truncate towards zero, then give the exact remainder to the last share.
    assert_eq!(
        recipients(split, "", "0"),
        [
            row("KE", "activity-percentage", -600_000_000_000),
            row("TZ", "activity-percentage", -400_000_000_001),
        ]
    );
    // A zero share is not a recipient. A region completes the country shares.
    let mixed = "<recipient-country code='KE' percentage='25'/>\
                 <recipient-country code='TZ' percentage='0'/>\
                 <recipient-region code='298' vocabulary='1' percentage='75'/>";
    assert_eq!(
        recipients(mixed, "", "0"),
        [
            row("KE", "activity-percentage", -250_000_000_000),
            row("298", "activity-percentage", -750_000_000_001),
        ]
    );
    // Each region vocabulary is a complete alternative. Prefer the default one.
    let alternatives = "<recipient-country code='KE' percentage='50'/>\
                        <recipient-region code='A1' vocabulary='99' percentage='50'/>\
                        <recipient-region code='298' percentage='50'/>";
    assert_eq!(
        recipients(alternatives, "", "0"),
        [
            row("KE", "activity-percentage", -500_000_000_000),
            row("298", "activity-percentage", -500_000_000_001),
        ]
    );
    // Never guess. Anything else leaves the amount whole and says why.
    for (geography, own) in [
        (
            ke,
            "<recipient-country code='UG'/><recipient-region code='298'/>",
        ),
        (
            "<recipient-country code='KE'/><recipient-country code='TZ'/>",
            "",
        ),
        ("<recipient-country code='KE' percentage='60'/>", ""),
        (
            "<recipient-country code='KE' percentage='60'/>\
             <recipient-country code='TZ' percentage='30'/>",
            "",
        ),
        (
            "<recipient-country code='KE' percentage='100'/>\
             <recipient-country code='TZ' percentage='100'/>",
            "",
        ),
    ] {
        assert_eq!(
            recipients(geography, own, "0"),
            [row("", "unresolved", whole)]
        );
    }
}

#[test]
fn a_tolerance_is_explicit_and_labelled() {
    let thirds = "<recipient-country code='KE' percentage='33.33'/>\
                  <recipient-country code='TZ' percentage='33.33'/>\
                  <recipient-country code='UG' percentage='33.33'/>";
    let whole = -UNIT - 1;
    assert_eq!(recipients(thirds, "", "0"), [row("", "unresolved", whole)]);
    assert_eq!(
        recipients(thirds, "", "0.001"),
        [row("", "unresolved", whole)]
    );
    assert_eq!(
        recipients(thirds, "", "0.01"),
        [
            row("KE", "activity-normalised", -333_333_333_333),
            row("TZ", "activity-normalised", -333_333_333_333),
            row("UG", "activity-normalised", -333_333_333_335),
        ]
    );
    // Sixteen decimal places come from binary floating point in real publications.
    let sevenths = "<recipient-country code='KE' percentage='14.2857142857142856'/>\
                    <recipient-country code='TZ' percentage='85.7142857142857144'/>";
    assert_eq!(
        recipients(sevenths, "", "0"),
        [
            row("KE", "activity-percentage", -142_857_142_857),
            row("TZ", "activity-percentage", -857_142_857_144),
        ]
    );
}

#[test]
fn sectors_use_one_vocabulary_and_reasons_are_reported() {
    let sectors = "<sector code='11110' percentage='60'/><sector code='11120' percentage='40'/>\
                   <sector vocabulary='99' code='X' percentage='100'/>";
    let body = sectors.to_owned()
        + &transaction("3", "2020-01-03", "100", "")
        + &transaction(
            "3",
            "2020-01-04",
            "-20",
            "<sector vocabulary='1' code='15110'/>",
        )
        + &transaction(
            "2",
            "2020-01-05",
            "9",
            "<sector code='15110'/><sector code='15111'/>",
        );
    let input = activities(&activity("A", "GBP", &body));
    let (batches, view) = build(Builder::new(), &input);
    let s = &batches.sectors;
    assert_eq!(
        text(s, "code"),
        [
            Some("11110".into()),
            Some("11120".into()),
            Some("15110".into()),
            None
        ]
    );
    assert_eq!(
        amounts(s, "amount"),
        [
            Some(60 * UNIT),
            Some(40 * UNIT),
            Some(-20 * UNIT),
            Some(9 * UNIT)
        ]
    );
    assert_eq!(ordinals(s, "transaction_ordinal"), [1, 1, 2, 3]);
    assert_eq!(
        text(s, "reason"),
        [
            None,
            None,
            None,
            Some("the transaction declares more than one".into())
        ]
    );
    assert_eq!(text(s, "type_code"), some(&["3", "3", "3", "2"]));
    let percentage = s.column_by_name("percentage").unwrap();
    let percentage = percentage.as_primitive::<arrow_array::types::Decimal128Type>();
    assert_eq!(percentage.value(0), 60 * 10i128.pow(28));
    assert!(percentage.is_null(3));
    let tally = &view.summary().sectors;
    assert_eq!(
        (
            tally[&Basis::ActivityPercentage],
            tally[&Basis::Transaction],
            tally[&Basis::Unresolved]
        ),
        (1, 1, 1)
    );
    assert!(Basis::Transaction.attributed() && !Basis::Unresolved.attributed());
    // The published declarations remain available for existence filters.
    let a = &batches.allocations;
    assert_eq!(a.num_rows(), 6);
    assert_eq!(
        text(a, "code"),
        some(&["11110", "11120", "X", "15110", "15110", "15111"])
    );
    let level = a.column_by_name("transaction_ordinal").unwrap();
    assert_eq!(level.null_count(), 3);
    assert_eq!(ordinals(a, "allocation_ordinal"), [1, 2, 3, 1, 1, 2]);
    assert_eq!(view.summary().rows(Table::Allocations), 6);
    assert_eq!(view.summary().rows(Table::Sectors), 4);
}

fn rates() -> iati_fx::Snapshot {
    let quote = |currency: &str, month: u32, rate: &str| {
        format!(
            r#"{{"currency":"{currency}","period":{{"year":2016,"month":{month}}},"series":"{currency}.DEMO","direction":"UnitsPerUsd","rate":"{rate}"}}"#
        )
    };
    let observations = [
        quote("CNY", 1, "7"),
        quote("CNY", 2, "5"),
        quote("GBP", 3, "0.8"),
    ]
    .join(",");
    let file = format!(
        r#"{{"format":"iati-fx/monthly-average/v1","provider":"Synthetic","revision":"test","mapping":"demo","observations":[{observations}]}}"#
    );
    iati_fx::Snapshot::read(file.as_bytes()).unwrap()
}

#[test]
fn value_dates_price_and_missing_rates_are_reported() {
    let priced = |day: &str, currency: &str, value: &str| {
        format!(
            "<transaction><transaction-type code='3'/><transaction-date iso-date='2017-01-01'/>\
             <value value-date='{day}'{currency}>{value}</value></transaction>"
        )
    };
    let body = "<recipient-country code='KE' percentage='50'/>\
                <recipient-country code='TZ' percentage='50'/>"
        .to_owned()
        + &priced("2016-01-15", " currency='CNY'", "350000")
        + &priced("2016-02-15", " currency='CNY'", "70")
        + &priced("2016-03-15", "", "800")
        + &priced("2016-04-15", "", "1")
        + &priced("2016-03-15", " currency='USD'", "-3");
    let input = activities(
        &(activity("A", "GBP", &body) + &activity("B", "", &priced("2016-03-15", "", "1"))),
    );
    let rates = rates();
    let usd = "USD".parse().unwrap();
    let (batches, view) = build(Builder::new().pricing((&usd, &rates)), &input);
    let t = &batches.transactions;
    let converted = amounts(t, "converted_amount");
    assert_eq!(
        converted,
        [
            Some(50_000 * UNIT),
            Some(14 * UNIT),
            Some(1_000 * UNIT),
            None,
            Some(-3 * UNIT),
            None
        ]
    );
    // CNY 350,070 and GBP 800 at their value dates are USD 51,014.00.
    assert_eq!(converted[..3].iter().flatten().sum::<i128>(), 51_014 * UNIT);
    assert_eq!(
        text(t, "converted_currency"),
        [
            Some("USD".into()),
            Some("USD".into()),
            Some("USD".into()),
            None,
            Some("USD".into()),
            None
        ]
    );
    // Native amounts and reporting dates are untouched by pricing.
    assert_eq!(amounts(t, "amount")[0], Some(350_000 * UNIT));
    let v = batches.valuations.as_ref().unwrap();
    assert_eq!(
        text(v, "status"),
        some(&[
            "converted",
            "converted",
            "converted",
            "missing-rate",
            "converted",
            "missing-currency"
        ])
    );
    assert_eq!(
        text(v, "converted_28")[1],
        Some(format!("14.{}", "0".repeat(28)))
    );
    assert_eq!(text(v, "quote_from")[0].as_deref(), Some("7"));
    assert_eq!(text(v, "series_from")[2].as_deref(), Some("GBP.DEMO"));
    assert_eq!(text(v, "quote_from")[4], None);
    assert_eq!(text(v, "rate_snapshot")[3].as_deref(), Some(rates.digest()));
    assert_eq!(
        text(v, "valuation_id")[0],
        Some(rates.valuation_id(&usd, iati_fx::Policy::ValueDate))
    );
    let tally = &view.summary().valuations;
    assert_eq!(
        (
            tally["converted"],
            tally["missing-rate"],
            tally["missing-currency"]
        ),
        (4, 1, 1)
    );
    // Converted shares use the same percentages and also reconcile.
    let r = &batches.recipients;
    let parts = amounts(r, "converted_amount");
    assert_eq!(parts[..2], [Some(25_000 * UNIT), Some(25_000 * UNIT)]);
    assert_eq!(parts[..6].iter().flatten().sum::<i128>(), 51_014 * UNIT);
    assert_eq!(parts[6..8], [None, None]);
    assert_eq!(view.summary().rows(Table::Valuations), 6);
    let third: Decimal = "0.8".parse().unwrap();
    assert_eq!(Decimal::from(800) / third, Decimal::from(1000));
}

#[test]
fn a_selection_builds_only_those_tables_and_changes_nothing_in_them() {
    let body = "<recipient-country code='KE' percentage='50'/>\
                <recipient-country code='TZ' percentage='50'/>\
                <sector code='11110'/>"
        .to_owned()
        + &transaction("3", "2016-01-15", "100", "")
        + &transaction("3", "2016-04-15", "7", "")
        + &transaction("4", "2016-03-15", "-3.5", "");
    let input = activities(&(activity("A", "GBP", &body) + &activity("B", "", "")));
    let rates = rates();
    let usd = "USD".parse().unwrap();
    let (all, whole) = build(Builder::new().pricing((&usd, &rates)), &input);
    assert!(Table::ALL.into_iter().all(|t| whole.summary().rows(t) > 0));

    for chosen in [
        vec![Table::Transactions],
        vec![Table::Transactions, Table::Recipients, Table::Valuations],
        vec![Table::Sectors],
        vec![],
    ] {
        let view = Builder::new().pricing((&usd, &rates)).only(&chosen);
        let (some, view) = build(view, &input);
        for table in Table::ALL {
            let batch = some.get(table).expect("priced, so every batch is present");
            if chosen.contains(&table) {
                assert_eq!(Some(batch), all.get(table), "{table:?} is unchanged");
                assert_eq!(view.summary().rows(table), whole.summary().rows(table));
            } else {
                assert_eq!(batch.num_rows(), 0, "{table:?} is left out");
                assert_eq!(batch.schema(), table.schema(), "{table:?} keeps its schema");
                assert_eq!(view.summary().rows(table), 0);
            }
        }
        // Counts that describe the input do not depend on the selection.
        let (some, whole) = (view.summary(), whole.summary());
        assert_eq!(some.activities, 2);
        assert_eq!(some.transactions, 3);
        assert_eq!(some.missing_currency, whole.missing_currency);
        assert_eq!(some.rounded, whole.rounded);
        assert_eq!(some.valuations, whole.valuations);
        assert_eq!(some.valuations.values().sum::<u64>(), 3);
        // A share tally exists only for a share table that was built.
        let kept = |table| chosen.contains(&table);
        assert_eq!(!some.recipients.is_empty(), kept(Table::Recipients));
        assert_eq!(!some.sectors.is_empty(), kept(Table::Sectors));
        if kept(Table::Recipients) {
            assert_eq!(some.recipients, whole.recipients);
        }
    }

    // Checks still run for a table that is not built. Twenty-seven integer digits
    // do not fit beside twelve decimal places.
    let value = "100000000000000000000000000";
    let bad = activities(&activity(
        "C",
        "GBP",
        &transaction("3", "2016-01-15", value, ""),
    ));
    let mut view = Builder::new().only(&[Table::Activities]);
    let refused = view.push(Occurrence {
        snapshot: "s1",
        dataset: "demo",
        activity_ordinal: 1,
        activity: &bad[0],
    });
    assert!(
        refused.is_err(),
        "an amount beyond 38 digits is still refused"
    );
    assert_eq!(view.finish().unwrap().activities.num_rows(), 0);
}

#[cfg(feature = "parquet")]
#[test]
fn bounded_batches_round_trip_through_parquet() {
    use iati_arrow::view::{ROW_GROUP, Writer};
    use parquet::{
        arrow::arrow_reader::ParquetRecordBatchReaderBuilder, basic::Compression,
        file::reader::FileReader, file::serialized_reader::SerializedFileReader,
    };
    let one = activity(
        "A",
        "USD",
        &("<recipient-country code='KE'/>".to_owned() + &transaction("3", "2020-01-03", "2.5", "")),
    );
    let input = activities(&one.repeat(50));
    let dir = tempfile::tempdir().unwrap();
    let mut out = Writer::new(false, |table| {
        std::fs::File::create(dir.path().join(table.name()))
    })
    .unwrap();
    let mut view = Builder::new();
    for (n, activity) in input.iter().enumerate() {
        view.push(Occurrence {
            snapshot: "s1",
            dataset: "demo",
            activity_ordinal: n as u64 + 1,
            activity,
        })
        .unwrap();
        // Drain small batches. Row groups are formed by the writer.
        if view.buffered() >= 7 {
            out.write(&view.finish().unwrap()).unwrap();
        }
    }
    out.write(&view.finish().unwrap()).unwrap();
    let closed = out.close().unwrap();
    assert_eq!(closed.len(), 5);
    const { assert!(ROW_GROUP >= 1024) };
    for (table, file) in closed {
        file.sync_all().unwrap();
        let path = dir.path().join(table.name());
        let reader = SerializedFileReader::new(std::fs::File::open(&path).unwrap()).unwrap();
        let meta = reader.metadata();
        let stored = meta.file_metadata().key_value_metadata().unwrap();
        assert!(
            stored
                .iter()
                .any(|kv| kv.key == "iati.schema" && kv.value.as_deref() == Some(table.id()))
        );
        if meta.num_row_groups() > 0 {
            assert_eq!(meta.num_row_groups(), 1);
            assert_eq!(
                meta.row_group(0).column(0).compression(),
                Compression::SNAPPY
            );
        }
        let batches: Vec<_> =
            ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(&path).unwrap())
                .unwrap()
                .build()
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
        let rows: usize = batches.iter().map(RecordBatch::num_rows).sum();
        assert_eq!(rows as u64, view.summary().rows(table), "{}", table.name());
        if table == Table::Recipients {
            assert_eq!(rows, 50);
            let all: i128 = batches
                .iter()
                .flat_map(|b| amounts(b, "amount"))
                .flatten()
                .sum();
            assert_eq!(all, 125 * UNIT);
        }
    }
}

/// One clean disbursement of 100, two published as `3 ` (40 and a refund of 15),
/// one as ` 4` and one under text that is no type. The activity's sectors are in
/// vocabulary `1` and in the padded vocabulary `1 `.
fn padded() -> Vec<Activity> {
    let body = [
        "<sector vocabulary='1' code='111' percentage='60'/>",
        "<sector vocabulary='1 ' code=' 112' percentage='40'/>",
        &transaction("3", "2020-03-04", "100", ""),
        &transaction("3 ", "2020-03-04", "40", ""),
        &transaction("3 ", "2020-03-05", "-15", ""),
        &transaction(" 4", "2020-03-06", "7", ""),
        &transaction("X ", "2020-03-07", "1", ""),
    ]
    .concat();
    activities(&activity("XM-DEMO-1", "USD", &body))
}

#[test]
fn codes_are_stored_as_published_by_default_and_counted() {
    let (batches, view) = build(Builder::new(), &padded());
    let t = &batches.transactions;
    assert_eq!(text(t, "type_code"), some(&["3", "3 ", "3 ", " 4", "X "]));
    // Nothing was changed, so there is no second text to keep.
    assert_eq!(text(t, "published_type_code"), vec![None; 5]);
    assert_eq!(view.summary().padded_type_codes, 4);
    // One declaration has a padded vocabulary and a padded code. It counts once.
    assert_eq!(view.summary().padded_classifications, 1);

    // As published the two sectors are in different lists. Neither list is 100 per
    // cent, so every transaction stays whole and unresolved.
    let s = &batches.sectors;
    assert_eq!(text(s, "basis"), some(&["unresolved"; 5]));
    assert_eq!(text(s, "code"), vec![None; 5]);
    assert_eq!(text(s, "type_code"), some(&["3", "3 ", "3 ", " 4", "X "]));
    assert_eq!(
        amounts(s, "amount"),
        [100, 40, -15, 7, 1].map(|n| Some(n * UNIT))
    );
    // The declarations themselves are stored exactly as published.
    let a = &batches.allocations;
    assert_eq!(text(a, "code"), some(&["111", " 112"]));
    assert_eq!(text(a, "vocabulary"), some(&["1", "1 "]));
}

#[test]
fn trimming_is_explicit_and_keeps_the_published_text() {
    let (batches, view) = build(Builder::new().codes(Codes::Trimmed), &padded());
    let t = &batches.transactions;
    assert_eq!(text(t, "type_code"), some(&["3", "3", "3", "4", "X"]));
    assert_eq!(
        text(t, "published_type_code"),
        [
            None,
            Some("3 ".to_owned()),
            Some("3 ".to_owned()),
            Some(" 4".to_owned()),
            Some("X ".to_owned())
        ]
    );
    // The same rows are counted whichever way they are read.
    assert_eq!(view.summary().padded_type_codes, 4);
    assert_eq!(view.summary().padded_classifications, 1);
    // Amounts, dates and order are untouched by the policy.
    assert_eq!(
        amounts(t, "amount"),
        [100, 40, -15, 7, 1].map(|n| Some(n * UNIT))
    );

    // Trimmed, the sectors are one list of 60 and 40 per cent. Each transaction
    // is divided once and its parts add up to its amount.
    let s = &batches.sectors;
    assert_eq!(text(s, "basis"), some(&["activity-percentage"; 10]));
    assert_eq!(text(s, "code"), some(&["111", "112"].repeat(5)));
    assert_eq!(text(s, "vocabulary"), some(&["1"; 10]));
    assert_eq!(
        text(s, "type_code"),
        some(&["3", "3", "3", "3", "3", "3", "4", "4", "X", "X"])
    );
    let parts: Vec<i128> = amounts(s, "amount").into_iter().flatten().collect();
    let expected: Vec<i128> = [(60, 40), (24, 16), (-9, -6)]
        .iter()
        .flat_map(|(a, b)| [a * UNIT, b * UNIT])
        .chain([42 * UNIT / 10, 28 * UNIT / 10, 6 * UNIT / 10, 4 * UNIT / 10])
        .collect();
    assert_eq!(parts, expected);
    assert_eq!(parts.iter().sum::<i128>(), 133 * UNIT);
    // The allocations table is as published under either policy.
    let a = &batches.allocations;
    assert_eq!(text(a, "code"), some(&["111", " 112"]));
    assert_eq!(text(a, "vocabulary"), some(&["1", "1 "]));
}

#[test]
fn the_policy_moves_exactly_the_padded_rows_between_groups() {
    // Sum disbursements, type `3`, under each policy from the stored columns.
    let total = |codes: Codes| -> i128 {
        let (batches, _) = build(Builder::new().codes(codes), &padded());
        let t = &batches.transactions;
        text(t, "type_code")
            .into_iter()
            .zip(amounts(t, "amount"))
            .filter(|(code, _)| code.as_deref() == Some("3"))
            .map(|(_, amount)| amount.unwrap())
            .sum()
    };
    assert_eq!(total(Codes::AsPublished), 100 * UNIT);
    // 100 + 40 - 15: the two rows published as `3 ` join the clean one.
    assert_eq!(total(Codes::Trimmed), 125 * UNIT);
}
