// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(all(feature = "full", feature = "parquet"))]
use arrow_array::RecordBatch;
use iati_arrow::relational::{Source, Tables, Writer};
use parquet::{
    arrow::arrow_reader::ParquetRecordBatchReaderBuilder,
    file::{reader::FileReader, serialized_reader::SerializedFileReader},
};

fn activity(id: &str, amount: &str) -> String {
    format!(
        "<iati-activity default-currency='USD'><iati-identifier>{id}</iati-identifier>\
         <reporting-org ref='XM-DEMO' type='21'><narrative>Demo</narrative></reporting-org>\
         <title><narrative>Demo</narrative></title><description><narrative>Demo</narrative></description>\
         <participating-org role='1' ref='XM-DEMO'><narrative>Demo</narrative></participating-org>\
         <activity-status code='2'/><activity-date type='1' iso-date='2020-01-01'/>\
         <transaction><transaction-type code='3'/><transaction-date iso-date='2020-01-03'/>\
         <value value-date='2020-01-03'>{amount}</value></transaction></iati-activity>"
    )
}

#[test]
fn many_records_share_three_bounded_files() {
    let xml = format!(
        "<iati-activities version='2.03'>{}{}{}</iati-activities>",
        activity("A", "100"),
        activity("A", "-20"),
        activity("B", "0.000000000001"),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let create = |name: &str| std::fs::File::create(path(name)).unwrap();
    let mut out = Writer::new([create("nodes"), create("fields"), create("money")]).unwrap();
    let mut ordinal = 0;
    let mut expected = [0usize; 3];
    let mut first = None;
    // The streaming reader delivers one record at a time and certifies a clean end.
    iati_schema::visit(xml.as_bytes(), Default::default(), |_, record| {
        ordinal += 1;
        let source = Source {
            snapshot: "s1",
            dataset: "demo",
            ordinal,
        };
        let tables = source.tables(&record, "en").unwrap();
        for (n, batch) in expected
            .iter_mut()
            .zip([&tables.nodes, &tables.fields, &tables.money])
        {
            *n += batch.num_rows();
        }
        out.write(&tables).unwrap();
        // The same occurrence cannot be appended twice.
        assert!(out.write(&tables).is_err());
        first.get_or_insert(tables);
        Ok(())
    })
    .unwrap();
    assert_eq!(out.records(), 3);
    // An earlier occurrence is refused after later ones were written.
    assert!(out.write(first.as_ref().unwrap()).is_err());
    for file in out.close().unwrap() {
        file.sync_all().unwrap();
    }
    let schemas = Tables::schemas().unwrap();
    let first = first.unwrap();
    for (i, name) in ["nodes", "fields", "money"].into_iter().enumerate() {
        let reader = SerializedFileReader::new(std::fs::File::open(path(name)).unwrap()).unwrap();
        assert_eq!(reader.metadata().num_row_groups(), 1);
        let stored = reader.metadata().file_metadata().key_value_metadata();
        assert!(stored.unwrap().iter().any(|kv| {
            kv.key == "iati.table" && kv.value.as_deref() == Some(&format!("v3/{name}"))
        }));
        let batches: Vec<RecordBatch> =
            ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path(name)).unwrap())
                .unwrap()
                .build()
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
        let rows: usize = batches.iter().map(RecordBatch::num_rows).sum();
        assert_eq!(rows, expected[i], "{name}");
        // The static schema is the schema of a real record.
        let real = [&first.nodes, &first.fields, &first.money][i].schema();
        assert_eq!(schemas[i], real, "{name}");
        assert_eq!(batches[0].schema().fields(), real.fields(), "{name}");
    }
    let money =
        ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path("money")).unwrap())
            .unwrap()
            .build()
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
    let amount = money.column_by_name("amount").unwrap();
    let amount = amount
        .as_any()
        .downcast_ref::<arrow_array::Decimal128Array>()
        .unwrap();
    assert_eq!(
        amount.values().to_vec(),
        [100_000_000_000_000, -20_000_000_000_000, 1]
    );
    let ordinals = money.column_by_name("record_ordinal").unwrap();
    let ordinals = ordinals
        .as_any()
        .downcast_ref::<arrow_array::UInt64Array>()
        .unwrap();
    assert_eq!(ordinals.values().to_vec(), [1, 2, 3]);
}

#[test]
fn an_empty_publication_still_has_three_valid_files() {
    let files = [(); 3].map(|_| tempfile::tempfile().unwrap());
    let out = Writer::new(files).unwrap();
    assert_eq!(out.records(), 0);
    for (file, schema) in out
        .close()
        .unwrap()
        .into_iter()
        .zip(Tables::schemas().unwrap())
    {
        let reader = ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
        assert_eq!(reader.schema().fields(), schema.fields());
        assert_eq!(reader.build().unwrap().count(), 0);
    }
}
