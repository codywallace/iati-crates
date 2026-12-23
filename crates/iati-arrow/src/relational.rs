// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Version 3 record-grain tables. Only the money table carries typed amounts.
//! Require the source occurrence key on every join, including self joins.
use super::{Error, Result};
use arrow_array::{Array, ArrayRef, Decimal128Array, LargeStringArray, RecordBatch, UInt64Array};
use arrow_schema::{Field, Schema};
use iati_codelists::{Context, List, Version};
use iati_schema::{Content, Inherited, Node};
use std::sync::Arc;

pub struct Tables {
    pub nodes: RecordBatch,
    pub fields: RecordBatch,
    pub money: RecordBatch,
}
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub snapshot: &'a str,
    pub dataset: &'a str,
    pub ordinal: u64,
}
struct Element<'a> {
    id: u64,
    parent: Option<u64>,
    position: u64,
    node: &'a Node,
    context: Inherited<'a>,
}
struct Scalar<'a> {
    id: u64,
    position: u64,
    attribute: Option<&'a str>,
    namespace: Option<&'a str>,
    raw: &'a str,
    list: Option<List>,
    label: Option<&'static str>,
}
// Parse directly at the Arrow scale. Passing through a narrower Decimal first
// loses valid 38-digit coefficients. Input is an XSD-validated decimal.
fn exact(raw: &str) -> Result<i128> {
    let raw = raw.trim();
    let unsigned = raw.strip_prefix(['+', '-']).unwrap_or(raw);
    let (whole, part) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let part = part.trim_end_matches('0');
    if part.len() > 12 {
        return Err(Error::Range);
    }
    let mut n = 0i128;
    for b in whole
        .bytes()
        .chain(part.bytes())
        .chain(std::iter::repeat_n(b'0', 12 - part.len()))
    {
        if !b.is_ascii_digit() {
            return Err(Error::Range);
        }
        n = n * 10 + i128::from(b - b'0');
        if n >= 10i128.pow(38) {
            return Err(Error::Range);
        }
    }
    Ok(if raw.starts_with('-') { -n } else { n })
}
struct Money<'a> {
    field_id: u64,
    path: &'static str,
    currency_source: &'static str,
    year: Option<&'a str>,
    id: u64,
    kind: &'static str,
    transaction: Option<u64>,
    currency: Option<&'a str>,
    amount: i128,
    date: Option<&'a str>,
    value_date: Option<&'a str>,
    start: Option<&'a str>,
    end: Option<&'a str>,
    code: Option<&'a str>,
}
#[derive(Default)]
struct Rows<'a> {
    nodes: Vec<Element<'a>>,
    fields: Vec<Scalar<'a>>,
    money: Vec<Money<'a>>,
    transactions: u64,
}
impl<'a> Rows<'a> {
    fn walk(
        &mut self,
        node: &'a Node,
        parent: Option<u64>,
        position: u64,
        context: Inherited<'a>,
        v: Version,
        language: &str,
    ) -> Result<()> {
        let id = self.nodes.len() as u64 + 1;
        let ctx = context.at(node);
        let parent_node = parent.map(|p| self.nodes[p as usize - 1].node);
        self.nodes.push(Element {
            id,
            parent,
            position,
            node,
            context: ctx,
        });
        for (index, a) in node.attributes().iter().enumerate() {
            let key = a.name.qualified.as_str();
            let list = node.rule().and_then(|r| {
                if a.name.namespace.is_some() && key != "xml:lang" {
                    return None;
                }
                let path = format!("{}/@{}", r.path, key);
                let mut c = Context::new(v, &path);
                c.vocabulary = node.attribute("vocabulary");
                c.parent_vocabulary = parent_node.and_then(|n| n.attribute("vocabulary"));
                c.list()
            });
            self.fields.push(Scalar {
                id,
                position: index as u64 + 1,
                attribute: Some(key),
                namespace: a.name.namespace.as_deref(),
                raw: &a.value,
                list,
                label: list.and_then(|l| l.label(v, &a.value, language)),
            });
        }
        // Across the pinned 2.01–2.03 schemas the decimal *elements*
        // are exactly the monetary paths. Decimal attributes include rates,
        // shares and years. A new element kind requires an explicit decision.
        if let Some(r) = node
            .rule()
            .filter(|r| r.kind == Some(iati_schema::Kind::Decimal))
        {
            let owner = parent_node.ok_or(Error::Key)?;
            let parent_name = owner.rule().ok_or(Error::Key)?.name;
            let (kind, attributes, owner_id) = match (parent_name, r.name) {
                (_, "value") => (parent_name, node, parent.ok_or(Error::Key)?),
                (
                    "loan-status",
                    "interest-received"
                    | "principal-outstanding"
                    | "principal-arrears"
                    | "interest-arrears",
                ) => (r.name, owner, parent.ok_or(Error::Key)?),
                ("fss", "forecast") => (r.name, node, id),
                _ => return Err(Error::Key),
            };
            let transaction = if kind == "transaction" {
                self.transactions += 1;
                Some(self.transactions)
            } else {
                None
            };
            let day = |name: &str| owner.child(name)?.attribute("iso-date");
            let currency_source = if attributes.attribute("currency").is_some() {
                if parent_name == "loan-status" {
                    "loan-status"
                } else {
                    "explicit"
                }
            } else if ctx.default_currency.is_some() {
                "default-currency"
            } else {
                "missing"
            };
            self.money.push(Money {
                id: owner_id,
                field_id: id,
                path: r.path,
                kind,
                transaction,
                currency_source,
                currency: ctx.currency(attributes),
                year: attributes.attribute("year"),
                amount: exact(node.text().ok_or(Error::Range)?)?,
                date: day("transaction-date"),
                value_date: attributes.attribute("value-date"),
                start: day("period-start"),
                end: day("period-end"),
                code: owner
                    .child("transaction-type")
                    .and_then(|n| n.attribute("code")),
            });
        }
        for (i, part) in node.content().iter().enumerate() {
            let position = i as u64 + 1;
            match part {
                Content::Child(c) => self.walk(c, Some(id), position, ctx, v, language)?,
                Content::Text(raw) => {
                    let list = node
                        .rule()
                        .filter(|r| r.name == "channel-code")
                        .and_then(|r| Context::new(v, &format!("{}/text()", r.path)).list());
                    self.fields.push(Scalar {
                        id,
                        position,
                        attribute: None,
                        namespace: None,
                        raw,
                        list,
                        label: list.and_then(|l| l.label(v, raw, language)),
                    });
                }
            }
        }
        Ok(())
    }
}
fn strings<'a>(it: impl Iterator<Item = Option<&'a str>>) -> ArrayRef {
    Arc::new(LargeStringArray::from_iter(it))
}
fn numbers(it: impl Iterator<Item = Option<u64>>) -> ArrayRef {
    Arc::new(UInt64Array::from_iter(it))
}
impl Source<'_> {
    fn batch(&self, table: &str, n: usize, cols: Vec<(&str, ArrayRef)>) -> Result<RecordBatch> {
        let mut columns = vec![
            (
                "snapshot",
                strings(std::iter::repeat_n(Some(self.snapshot), n)),
            ),
            (
                "dataset",
                strings(std::iter::repeat_n(Some(self.dataset), n)),
            ),
            (
                "record_ordinal",
                numbers(std::iter::repeat_n(Some(self.ordinal), n)),
            ),
        ];
        columns.extend(cols);
        let fields = columns
            .iter()
            .map(|(name, data)| {
                Field::new(
                    *name,
                    data.data_type().clone(),
                    !matches!(
                        *name,
                        "snapshot"
                            | "dataset"
                            | "record_ordinal"
                            | "node_id"
                            | "field_id"
                            | "amount_path"
                            | "currency_source"
                            | "amount"
                            | "kind"
                            | "position"
                            | "raw"
                    ),
                )
            })
            .collect::<Vec<_>>();
        let meta = [("iati.table".to_owned(), format!("v3/{table}"))]
            .into_iter()
            .collect();
        Ok(RecordBatch::try_new(
            Arc::new(Schema::new_with_metadata(fields, meta)),
            columns.into_iter().map(|(_, a)| a).collect(),
        )?)
    }
    /// Convert one complete activity or organisation. Fail rather than round values
    /// that cannot be represented exactly as Decimal128(38,12).
    pub fn tables(&self, record: &Node, language: &str) -> Result<Tables> {
        if self.snapshot.trim().is_empty() || self.dataset.trim().is_empty() || self.ordinal == 0 {
            return Err(Error::Key);
        }
        let r = record
            .rule()
            .filter(|r| matches!(r.name, "iati-activity" | "iati-organisation"))
            .ok_or(Error::Key)?;
        let v = Version::parse(r.version.as_str()).ok_or(Error::Key)?;
        let mut rows = Rows::default();
        rows.walk(record, None, 1, Inherited::default(), v, language)?;
        self.build(&rows, r.version.as_str(), v, language)
    }
    fn build(&self, rows: &Rows<'_>, version: &str, v: Version, language: &str) -> Result<Tables> {
        let el = &rows.nodes;
        let nodes = self.batch(
            "nodes",
            el.len(),
            vec![
                ("node_id", numbers(el.iter().map(|e| Some(e.id)))),
                ("parent_id", numbers(el.iter().map(|e| e.parent))),
                ("position", numbers(el.iter().map(|e| Some(e.position)))),
                ("version", strings(el.iter().map(|_| Some(version)))),
                (
                    "kind",
                    strings(el.iter().map(|e| Some(e.node.name().qualified.as_str()))),
                ),
                (
                    "namespace",
                    strings(el.iter().map(|e| e.node.name().namespace.as_deref())),
                ),
                (
                    "schema_path",
                    strings(el.iter().map(|e| e.node.rule().map(|r| r.path))),
                ),
                ("language", strings(el.iter().map(|e| e.context.language))),
            ],
        )?;
        let values = &rows.fields;
        let fields = self.batch(
            "fields",
            values.len(),
            vec![
                ("node_id", numbers(values.iter().map(|f| Some(f.id)))),
                ("position", numbers(values.iter().map(|f| Some(f.position)))),
                ("attribute", strings(values.iter().map(|f| f.attribute))),
                ("namespace", strings(values.iter().map(|f| f.namespace))),
                ("raw", strings(values.iter().map(|f| Some(f.raw)))),
                (
                    "codelist",
                    strings(values.iter().map(|f| f.list.map(List::name))),
                ),
                ("label", strings(values.iter().map(|f| f.label))),
            ],
        )?;
        let flows = &rows.money;
        let money = self.batch(
            "money",
            flows.len(),
            vec![
                ("node_id", numbers(flows.iter().map(|f| Some(f.id)))),
                ("field_id", numbers(flows.iter().map(|f| Some(f.field_id)))),
                ("amount_path", strings(flows.iter().map(|f| Some(f.path)))),
                (
                    "currency_source",
                    strings(flows.iter().map(|f| Some(f.currency_source))),
                ),
                ("year", strings(flows.iter().map(|f| f.year))),
                ("kind", strings(flows.iter().map(|f| Some(f.kind)))),
                (
                    "transaction_ordinal",
                    numbers(flows.iter().map(|f| f.transaction)),
                ),
                ("type_code", strings(flows.iter().map(|f| f.code))),
                (
                    "type_label",
                    strings(flows.iter().map(|f| {
                        f.code
                            .and_then(|c| List::TransactionType.label(v, c, language))
                    })),
                ),
                ("transaction_date", strings(flows.iter().map(|f| f.date))),
                ("period_start", strings(flows.iter().map(|f| f.start))),
                ("period_end", strings(flows.iter().map(|f| f.end))),
                ("value_date", strings(flows.iter().map(|f| f.value_date))),
                ("currency", strings(flows.iter().map(|f| f.currency))),
                (
                    "amount",
                    Arc::new(
                        Decimal128Array::from_iter_values(flows.iter().map(|f| f.amount))
                            .with_precision_and_scale(38, 12)?,
                    ),
                ),
            ],
        )?;
        Ok(Tables {
            nodes,
            fields,
            money,
        })
    }
}
impl Tables {
    /// The nodes, fields and money schemas, available before any record is read.
    pub fn schemas() -> Result<[arrow_schema::SchemaRef; 3]> {
        let source = Source {
            snapshot: "-",
            dataset: "-",
            ordinal: 1,
        };
        let version = Version::parse("2.03").ok_or(Error::Key)?;
        let empty = source.build(&Rows::default(), "2.03", version, "en")?;
        Ok([
            empty.nodes.schema(),
            empty.fields.schema(),
            empty.money.schema(),
        ])
    }
}
#[cfg(feature = "parquet")]
impl Tables {
    /// Write one occurrence to three new Parquet streams. Use temporary files and
    /// publish the set atomically only after all writes and input verification succeed.
    /// Use [`Writer`] to keep many records in one bounded set of files.
    pub fn write_parquet<W: std::io::Write + Send>(&self, outputs: [W; 3]) -> Result<()> {
        for (out, b) in outputs
            .into_iter()
            .zip([&self.nodes, &self.fields, &self.money])
        {
            let mut writer = parquet::arrow::ArrowWriter::try_new(out, b.schema(), None)?;
            writer.write(b)?;
            writer.close()?;
        }
        Ok(())
    }
}

/// Appends many records to one nodes, fields and money stream.
///
/// Memory is bounded by one record plus one row group for each table, and the
/// number of open files stays at three for a publication of any size. Stage the
/// outputs and publish them only after the reader certifies a clean end of input.
#[cfg(feature = "parquet")]
pub struct Writer<W: std::io::Write + Send> {
    outputs: [parquet::arrow::ArrowWriter<W>; 3],
    previous: Option<(String, String, u64)>,
    records: u64,
}
#[cfg(feature = "parquet")]
impl<W: std::io::Write + Send> Writer<W> {
    /// Outputs are the nodes, fields and money streams in that order.
    pub fn new(outputs: [W; 3]) -> Result<Self> {
        use parquet::file::{metadata::KeyValue, properties::WriterProperties};
        let mut schemas = Tables::schemas()?.into_iter();
        let mut open = |out: W| -> Result<_> {
            let schema = schemas.next().ok_or(Error::Key)?;
            let meta = schema
                .metadata()
                .iter()
                .map(|(k, v)| KeyValue::new(k.clone(), v.clone()))
                .collect();
            let properties = WriterProperties::builder()
                .set_compression(parquet::basic::Compression::SNAPPY)
                .set_max_row_group_size(crate::view::ROW_GROUP)
                .set_created_by(concat!("iati-arrow ", env!("CARGO_PKG_VERSION")).to_owned())
                .set_key_value_metadata(Some(meta))
                .build();
            Ok(parquet::arrow::ArrowWriter::try_new(
                out,
                schema,
                Some(properties),
            )?)
        };
        let [nodes, fields, money] = outputs;
        Ok(Self {
            outputs: [open(nodes)?, open(fields)?, open(money)?],
            previous: None,
            records: 0,
        })
    }
    /// Append one record. Occurrence keys must strictly increase, so a repeated
    /// or reordered record is refused before any of its rows are written.
    pub fn write(&mut self, tables: &Tables) -> Result<()> {
        let text = |name: &str| {
            let column = tables.nodes.column_by_name(name)?;
            let column = column.as_any().downcast_ref::<LargeStringArray>()?;
            (!column.is_empty()).then(|| column.value(0))
        };
        let ordinal = tables
            .nodes
            .column_by_name("record_ordinal")
            .and_then(|c| c.as_any().downcast_ref::<UInt64Array>())
            .filter(|c| !c.is_empty())
            .map(|c| c.value(0));
        let (Some(snapshot), Some(dataset), Some(ordinal)) =
            (text("snapshot"), text("dataset"), ordinal)
        else {
            return Err(Error::Key);
        };
        if let Some((s, d, n)) = &self.previous
            && (s.as_str(), d.as_str(), *n) >= (snapshot, dataset, ordinal)
        {
            return Err(Error::Key);
        }
        for (out, batch) in
            self.outputs
                .iter_mut()
                .zip([&tables.nodes, &tables.fields, &tables.money])
        {
            if batch.num_rows() > 0 {
                out.write(batch)?;
            }
        }
        self.previous = Some((snapshot.into(), dataset.into(), ordinal));
        self.records += 1;
        Ok(())
    }
    /// Records appended so far.
    pub fn records(&self) -> u64 {
        self.records
    }
    /// Write every footer and return the outputs for syncing and checksums.
    pub fn close(self) -> Result<[W; 3]> {
        let [nodes, fields, money] = self.outputs;
        Ok([
            nodes.into_inner()?,
            fields.into_inner()?,
            money.into_inner()?,
        ])
    }
}
