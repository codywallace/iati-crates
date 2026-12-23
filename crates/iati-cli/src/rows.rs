// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Write the rows of one table as CSV, for engines that load text.
//!
//! The text is what PostgreSQL `COPY ... WITH (FORMAT csv, HEADER true)` reads:
//! an absent value is an empty field, an empty text is `""`, and every amount is
//! written out exactly. The rows come from the files one manifest lists, in its
//! order, and their number is checked against it before the command succeeds.
use crate::{Error, Result, dataset::Active, sql};
use iati::arrow::{
    arrow_array::{
        Array, BooleanArray, Date32Array, Decimal128Array, LargeStringArray, RecordBatch,
        StringArray, UInt64Array,
    },
    arrow_schema::{DataType, SchemaRef},
    parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder,
};
use std::{fs::File, io::Write, path::Path};

/// One CSV field. A field is quoted when leaving it bare could change what a
/// reader takes it for: an empty text, a delimiter, a quote, a line break, white
/// space at either end, or a backslash, which `psql` reads as the start of its
/// end-of-data mark.
pub fn field(value: &str, text: &mut Vec<u8>) {
    let bare = !value.is_empty()
        && !value.starts_with(char::is_whitespace)
        && !value.ends_with(char::is_whitespace)
        && !value.contains([',', '"', '\n', '\r', '\\']);
    if bare {
        text.extend_from_slice(value.as_bytes());
        return;
    }
    text.push(b'"');
    for byte in value.bytes() {
        if byte == b'"' {
            text.push(b'"');
        }
        text.push(byte);
    }
    text.push(b'"');
}

/// A signed integer of `scale` decimal places as plain text without trailing zeros.
pub fn decimal(units: i128, scale: u32, text: &mut Vec<u8>) {
    let divisor = 10u128.pow(scale);
    let (whole, part) = (
        units.unsigned_abs() / divisor,
        units.unsigned_abs() % divisor,
    );
    if units < 0 {
        text.push(b'-');
    }
    text.extend_from_slice(whole.to_string().as_bytes());
    if part != 0 {
        let digits = format!("{part:0width$}", width = scale as usize);
        text.push(b'.');
        text.extend_from_slice(digits.trim_end_matches('0').as_bytes());
    }
}

/// The calendar day of a stored date as `YYYY-MM-DD`.
fn date(days: i32, text: &mut Vec<u8>) -> std::result::Result<(), String> {
    use chrono::Datelike;
    // Date32 counts days from 1970-01-01, which is day 719,163 of the common era.
    let day = days
        .checked_add(719_163)
        .and_then(chrono::NaiveDate::from_num_days_from_ce_opt)
        .filter(|day| (1..=9999).contains(&day.year()))
        .ok_or_else(|| format!("day {days} is outside the years 1 to 9999"))?;
    text.extend_from_slice(
        format!("{:04}-{:02}-{:02}", day.year(), day.month(), day.day()).as_bytes(),
    );
    Ok(())
}

/// One column of a batch, ready to be written cell by cell.
enum Cells<'a> {
    Text(&'a StringArray),
    LargeText(&'a LargeStringArray),
    Count(&'a UInt64Array),
    Date(&'a Date32Array),
    Decimal(&'a Decimal128Array, u32),
    Flag(&'a BooleanArray),
}
impl<'a> Cells<'a> {
    fn of(column: &'a dyn Array) -> Option<Self> {
        let any = column.as_any();
        Some(match column.data_type() {
            DataType::Utf8 => Cells::Text(any.downcast_ref()?),
            DataType::LargeUtf8 => Cells::LargeText(any.downcast_ref()?),
            DataType::UInt64 => Cells::Count(any.downcast_ref()?),
            DataType::Date32 => Cells::Date(any.downcast_ref()?),
            DataType::Decimal128(_, scale) => {
                Cells::Decimal(any.downcast_ref()?, u32::try_from(*scale).ok()?)
            }
            DataType::Boolean => Cells::Flag(any.downcast_ref()?),
            _ => return None,
        })
    }
    fn write(&self, row: usize, text: &mut Vec<u8>) -> std::result::Result<(), String> {
        match self {
            Cells::Text(cells) if cells.is_valid(row) => field(cells.value(row), text),
            Cells::LargeText(cells) if cells.is_valid(row) => field(cells.value(row), text),
            Cells::Count(cells) if cells.is_valid(row) => {
                text.extend_from_slice(cells.value(row).to_string().as_bytes());
            }
            Cells::Date(cells) if cells.is_valid(row) => date(cells.value(row), text)?,
            Cells::Decimal(cells, scale) if cells.is_valid(row) => {
                decimal(cells.value(row), *scale, text);
            }
            Cells::Flag(cells) if cells.is_valid(row) => {
                text.extend_from_slice(if cells.value(row) { b"true" } else { b"false" });
            }
            // An absent value is an empty field.
            _ => {}
        }
        Ok(())
    }
}

fn batch(rows: &RecordBatch, text: &mut Vec<u8>) -> std::result::Result<(), String> {
    let columns: Vec<Cells<'_>> = rows
        .columns()
        .iter()
        .zip(rows.schema().fields())
        .map(|(column, field)| {
            Cells::of(column.as_ref()).ok_or_else(|| {
                format!(
                    "column {} has type {}, which has no CSV form here",
                    field.name(),
                    field.data_type()
                )
            })
        })
        .collect::<std::result::Result<_, _>>()?;
    for row in 0..rows.num_rows() {
        for (i, cells) in columns.iter().enumerate() {
            if i > 0 {
                text.push(b',');
            }
            cells.write(row, text)?;
        }
        text.push(b'\n');
    }
    Ok(())
}

/// The header line of a table.
fn header(schema: &SchemaRef, text: &mut Vec<u8>) {
    for (i, column) in schema.fields().iter().enumerate() {
        if i > 0 {
            text.push(b',');
        }
        field(column.name(), text);
    }
    text.push(b'\n');
}

fn one(
    path: &Path,
    expected: &SchemaRef,
    out: &mut impl Write,
    text: &mut Vec<u8>,
) -> std::result::Result<u64, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let reader = ParquetRecordBatchReaderBuilder::try_new(file).map_err(|e| e.to_string())?;
    // Every file of a table has the documented columns in the documented order.
    let same = reader.schema().fields().len() == expected.fields().len()
        && reader
            .schema()
            .fields()
            .iter()
            .zip(expected.fields())
            .all(|(held, wanted)| {
                held.name() == wanted.name() && held.data_type() == wanted.data_type()
            });
    if !same {
        return Err("its columns are not those of this table".into());
    }
    let mut rows = 0;
    for rows_read in reader
        .with_batch_size(8192)
        .build()
        .map_err(|e| e.to_string())?
    {
        let rows_read = rows_read.map_err(|e| e.to_string())?;
        text.clear();
        batch(&rows_read, text)?;
        out.write_all(text)
            .map_err(|e| format!("cannot write: {e}"))?;
        rows += rows_read.num_rows() as u64;
    }
    Ok(rows)
}

/// Write one table of a dataset as CSV with a header line. Returns the number
/// of rows, which is the number the manifest records, or an error.
pub fn rows(active: &Active, table: &str, out: &mut impl Write) -> Result<u64> {
    let files = active.files(table)?;
    let schema = sql::schema(table)?;
    let mut text = Vec::with_capacity(1 << 20);
    header(&schema, &mut text);
    out.write_all(&text).map_err(Error::io("standard output"))?;
    let mut written = 0;
    for path in &files {
        written += one(path, &schema, out, &mut text).map_err(|error| {
            // A reader further down the pipe has seen part of the table. Say
            // plainly that the output is not the table.
            Error::Destination(format!(
                "{}: {error}. The rows written so far are not the whole table",
                path.display()
            ))
        })?;
    }
    let recorded = active.manifest.tables[table].rows;
    if written != recorded {
        return Err(Error::Destination(format!(
            "{} holds {written} rows of {table} and its manifest records {recorded}. Run iati \
             verify on it",
            active.root.display()
        )));
    }
    out.flush().map_err(Error::io("standard output"))?;
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(value: &str) -> String {
        let mut text = vec![];
        field(value, &mut text);
        String::from_utf8(text).unwrap()
    }

    #[test]
    fn a_field_is_quoted_only_when_it_must_be() {
        for (value, written) in [
            ("3", "3"),
            ("XM-DAC-1", "XM-DAC-1"),
            ("a b", "a b"),
            ("Côte d’Ivoire", "Côte d’Ivoire"),
            // An empty text is not an absent value.
            ("", "\"\""),
            ("a,b", "\"a,b\""),
            ("say \"so\"", "\"say \"\"so\"\"\""),
            ("two\nlines", "\"two\nlines\""),
            ("carriage\rreturn", "\"carriage\rreturn\""),
            // White space at either end is data, and is made visible.
            ("3 ", "\"3 \""),
            (" 3", "\" 3\""),
            ("\t3", "\"\t3\""),
            // The end-of-data mark of psql, and any other backslash.
            ("\\.", "\"\\.\""),
            ("a\\b", "\"a\\b\""),
        ] {
            assert_eq!(csv(value), written, "{value:?}");
        }
    }

    #[test]
    fn a_decimal_is_exact_at_every_scale() {
        let text = |units: i128, scale: u32| {
            let mut text = vec![];
            decimal(units, scale, &mut text);
            String::from_utf8(text).unwrap()
        };
        for (units, scale, written) in [
            (0, 12, "0"),
            (1, 12, "0.000000000001"),
            (-1, 12, "-0.000000000001"),
            (100_000_000_000_000, 12, "100"),
            (-20_500_000_000_000, 12, "-20.5"),
            (
                i128::from(u64::MAX) * 1_000_000,
                12,
                "18446744073709.551615",
            ),
            // The largest amounts the tables hold.
            (
                10i128.pow(38) - 1,
                12,
                "99999999999999999999999999.999999999999",
            ),
            (
                -(10i128.pow(38) - 1),
                12,
                "-99999999999999999999999999.999999999999",
            ),
            // A share of 33.3333... per cent at twenty-eight places.
            (
                333_333_333_333_333_333_333_333_333_333,
                28,
                "33.3333333333333333333333333333",
            ),
            (1_000_000_000_000_000_000_000_000_000_000, 28, "100"),
            (5, 0, "5"),
        ] {
            assert_eq!(text(units, scale), written, "{units} at {scale}");
        }
    }

    #[test]
    fn a_date_is_written_as_a_calendar_day() {
        let text = |days: i32| {
            let mut text = vec![];
            date(days, &mut text).map(|()| String::from_utf8(text).unwrap())
        };
        assert_eq!(text(0).unwrap(), "1970-01-01");
        assert_eq!(text(18_263).unwrap(), "2020-01-02");
        assert_eq!(text(-1).unwrap(), "1969-12-31");
        assert_eq!(text(-719_162).unwrap(), "0001-01-01");
        assert_eq!(text(2_932_896).unwrap(), "9999-12-31");
        assert!(text(-719_163).is_err());
        assert!(text(2_932_897).is_err());
        assert!(text(i32::MAX).is_err());
    }
}
