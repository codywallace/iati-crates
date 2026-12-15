// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Offline decoding of Solr pages. Enable `http` for the authenticated client.
use serde::Deserialize;
use serde_json::value::RawValue;
use std::fmt;
const MAX_BODY: usize = 16 << 20;

/// Errors never include a request, response body, identifier or credential.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidKey,
    InvalidQuery,
    Network,
    Http(u16),
    TooLarge,
    Envelope,
    Partial,
    PageChanged,
    DuplicateOrUnsorted,
    Identifier,
    Rejected,
    Unresolved,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Datastore {self:?}")
    }
}
impl std::error::Error for Error {}
use Error as E;
type Result<T> = std::result::Result<T, E>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    Activity,
    Transaction,
    Budget,
}

#[derive(Deserialize)]
struct Response {
    #[serde(rename = "responseHeader", deserialize_with = "super::de::object")]
    header: Header,
    #[serde(deserialize_with = "super::de::object")]
    response: Body,
}
#[derive(Deserialize)]
struct Header {
    status: u16,
    #[serde(default, rename = "partialResults", deserialize_with = "partial")]
    partial: bool,
}
fn partial<'de, D: serde::Deserializer<'de>>(de: D) -> std::result::Result<bool, D::Error> {
    let v = serde_json::Value::deserialize(de)?;
    Ok(v != false && v != "false")
}
#[derive(Deserialize)]
struct Body {
    #[serde(rename = "numFound")]
    total: u64,
    #[serde(rename = "numFoundExact")]
    exact: bool,
    start: u64,
    #[serde(deserialize_with = "bounded_docs")]
    docs: Vec<Box<RawValue>>,
}
// Do not allocate a vector for millions of tiny elements before applying the row limit.
fn bounded_docs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Box<RawValue>>, D::Error> {
    struct Docs;
    impl<'de> serde::de::Visitor<'de> for Docs {
        type Value = Vec<Box<RawValue>>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("at most 1000 documents")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                if rows.len() == 1000 {
                    return Err(serde::de::Error::custom("page row limit"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Docs)
}
#[derive(Deserialize)]
struct Wire {
    iati_activities_document_id: Option<String>,
    iati_activities_document_hash: Option<String>,
    dataset_version: Option<String>,
    id: String,
    iati_identifier: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nested {
    #[serde(rename = "iati_activities_document_id")]
    _document_id: Option<String>,
    #[serde(rename = "iati_activities_document_hash")]
    _document_hash: Option<String>,
    #[serde(rename = "dataset_version")]
    _version: Option<String>,
    #[serde(rename = "id")]
    _id: String,
    #[serde(rename = "iati_identifier")]
    _identifier: String,
    iati_json: String,
}
/// Flat Solr values are index projections, with possibly missing fields and reduced
/// precision. Keep the original JSON number. Never treat a projection as a source flow.
#[derive(PartialEq, Eq)]
pub struct IndexedValue {
    pub amount: Option<String>,
    pub currency: Option<String>,
    pub value_date: Option<String>,
}
#[derive(PartialEq, Eq)]
pub enum Record {
    Activity {
        iati_json: String,
    },
    Transaction {
        kind: Option<String>,
        date: Option<String>,
        value: IndexedValue,
    },
    Budget {
        kind: Option<String>,
        start: Option<String>,
        end: Option<String>,
        value: IndexedValue,
    },
}
#[derive(PartialEq, Eq)]
pub struct Row {
    /// These identify the publication of the parent activity, even on flat hits.
    pub document_id: Option<String>,
    pub document_hash: Option<String>,
    /// Source version assertion after checking the nested wrapper, if present.
    pub dataset_version: Option<String>,
    pub id: String,
    pub iati_identifier: String,
    pub record: Record,
}
fn number(v: Option<[Box<RawValue>; 1]>) -> Result<Option<String>> {
    v.map(|[n]| {
        let s = n.get();
        if !matches!(s.as_bytes().first(), Some(b'-' | b'0'..=b'9')) {
            return Err(E::Envelope);
        }
        Ok(s.to_owned())
    })
    .transpose()
}
fn single(s: Option<[String; 1]>) -> Option<String> {
    s.map(|[v]| v)
}
fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T> {
    if !s.trim_start().starts_with('{') {
        return Err(E::Envelope);
    }
    serde_json::from_str(s).map_err(|_| E::Envelope)
}
fn convert(c: Collection, s: &str) -> Result<Row> {
    let Wire {
        iati_activities_document_id: document_id,
        iati_activities_document_hash: document_hash,
        mut dataset_version,
        id,
        iati_identifier,
    } = decode(s)?;
    if dataset_version
        .as_ref()
        .is_some_and(|v| v.trim().is_empty())
    {
        return Err(E::Envelope);
    }
    if id.trim().is_empty() || iati_identifier.trim().is_empty() {
        return Err(E::Identifier);
    }
    let record = match c {
        Collection::Activity => {
            let Nested { iati_json, .. } = decode(s)?;
            let (identifier, nested_version) =
                super::datastore::identity(&iati_json).map_err(|_| E::Envelope)?;
            if identifier != iati_identifier {
                return Err(E::Identifier);
            }
            if let Some(version) = nested_version {
                if dataset_version.as_ref().is_some_and(|v| v != &version) {
                    return Err(E::Envelope);
                }
                dataset_version = Some(version);
            }
            Record::Activity { iati_json }
        }
        Collection::Transaction => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Tx {
                #[serde(rename = "iati_activities_document_id")]
                _document_id: Option<String>,
                #[serde(rename = "iati_activities_document_hash")]
                _document_hash: Option<String>,
                #[serde(rename = "dataset_version")]
                _version: Option<String>,
                #[serde(rename = "id")]
                _id: String,
                #[serde(rename = "iati_identifier")]
                _identifier: String,
                transaction_transaction_type_code: Option<[String; 1]>,
                transaction_transaction_date_iso_date: Option<[String; 1]>,
                transaction_value: Option<[Box<RawValue>; 1]>,
                transaction_value_currency: Option<[String; 1]>,
                transaction_value_value_date: Option<[String; 1]>,
            }
            let t: Tx = decode(s)?;
            Record::Transaction {
                kind: single(t.transaction_transaction_type_code),
                date: single(t.transaction_transaction_date_iso_date),
                value: IndexedValue {
                    amount: number(t.transaction_value)?,
                    currency: single(t.transaction_value_currency),
                    value_date: single(t.transaction_value_value_date),
                },
            }
        }
        Collection::Budget => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Budget {
                #[serde(rename = "iati_activities_document_id")]
                _document_id: Option<String>,
                #[serde(rename = "iati_activities_document_hash")]
                _document_hash: Option<String>,
                #[serde(rename = "dataset_version")]
                _version: Option<String>,
                #[serde(rename = "id")]
                _id: String,
                #[serde(rename = "iati_identifier")]
                _identifier: String,
                budget_type: Option<[String; 1]>,
                budget_period_start_iso_date: Option<[String; 1]>,
                budget_period_end_iso_date: Option<[String; 1]>,
                budget_value: Option<[Box<RawValue>; 1]>,
                budget_value_currency: Option<[String; 1]>,
                budget_value_value_date: Option<[String; 1]>,
            }
            let b: Budget = decode(s)?;
            Record::Budget {
                kind: single(b.budget_type),
                start: single(b.budget_period_start_iso_date),
                end: single(b.budget_period_end_iso_date),
                value: IndexedValue {
                    amount: number(b.budget_value)?,
                    currency: single(b.budget_value_currency),
                    value_date: single(b.budget_value_value_date),
                },
            }
        }
    };
    Ok(Row {
        document_id,
        document_hash,
        dataset_version,
        id,
        iati_identifier,
        record,
    })
}
pub struct Page {
    /// Uncompressed response size, including envelope and escaping.
    pub wire_bytes: usize,
    pub start: u64,
    pub total: u64,
    pub rows: Vec<Row>,
}
/// A single sorted query. Offset pagination cannot isolate simultaneous upstream edits.
#[derive(Clone)]
pub struct Progress {
    collection: Collection,
    size: u16,
    offset: u64,
    total: Option<u64>,
    last_id: Option<String>,
}
impl Progress {
    pub fn new(collection: Collection, size: u16) -> Result<Self> {
        if !(1..=1000).contains(&size) {
            return Err(E::InvalidQuery);
        }
        Ok(Self {
            collection,
            size,
            offset: 0,
            total: None,
            last_id: None,
        })
    }
    pub fn complete(&self) -> bool {
        self.total == Some(self.offset)
    }
    pub fn offset(&self) -> u64 {
        self.offset
    }
    /// The checkpoint advances only after the receiver returns success. Make the receiver atomic.
    pub fn accept<T>(
        &mut self,
        bytes: &[u8],
        receive: impl FnOnce(Page) -> Result<T>,
    ) -> Result<T> {
        if bytes.len() > MAX_BODY {
            return Err(E::TooLarge);
        }
        if self.complete() {
            return Err(E::PageChanged);
        }
        let r: Response = decode(std::str::from_utf8(bytes).map_err(|_| E::Envelope)?)?;
        let Body {
            total,
            start,
            docs,
            exact,
        } = r.response;
        if r.header.status != 0 || r.header.partial || !exact {
            return Err(E::Partial);
        }
        if self.total.is_some_and(|n| n != total)
            || start != self.offset
            || start > total
            || docs.len() as u64 != (total - start).min(self.size as u64)
        {
            return Err(E::PageChanged);
        }
        let mut rows = Vec::with_capacity(docs.len());
        let mut last = self.last_id.clone();
        for doc in docs {
            let row = convert(self.collection, doc.get())?;
            if last.as_ref().is_some_and(|l| l >= &row.id) {
                return Err(E::DuplicateOrUnsorted);
            }
            last = Some(row.id.clone());
            rows.push(row);
        }
        let next = start + rows.len() as u64;
        let out = receive(Page {
            wire_bytes: bytes.len(),
            start,
            total,
            rows,
        })?;
        self.last_id = last;
        self.offset = next;
        self.total = Some(total);
        Ok(out)
    }
}
#[cfg(feature = "http")]
mod http;
#[cfg(feature = "http")]
pub use http::Pager;
