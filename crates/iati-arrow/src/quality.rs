// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Normalized validation tables. Keep receipts, messages, contexts, source
//! records and local checks at separate grains. No money column is repeated.
use super::{Error, Result};
use arrow_array::{ArrayRef, BooleanArray, Int64Array, RecordBatch, UInt64Array};
use arrow_schema::{Field, Schema};
use iati_schema::validation;
use iati_validator::{self as v, Assessment, Evidence, Scope, Selection, Source};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// One source occurrence. Supply the complete source key independently of
/// any lookup result. Never use a Solr offset as the document ordinal.
pub struct Record<'a> {
    pub snapshot: &'a str,
    pub dataset: &'a str,
    pub publisher: Option<&'a str>,
    pub source_sha256: Option<&'a str>,
    pub ordinal: u64,
    pub source: Source<'a>,
    pub official: v::Result<&'a Assessment>,
    pub structural: Option<&'a iati_schema::Error>,
    pub local: Option<&'a validation::Report>,
    pub scope: Scope,
    pub policy: Option<&'a str>,
    pub selection: Selection,
}
pub struct Tables {
    pub documents: RecordBatch,
    pub issues: RecordBatch,
    pub contexts: RecordBatch,
    pub records: RecordBatch,
    pub local: RecordBatch,
}

fn text<T: AsRef<str>>(values: impl Iterator<Item = Option<T>>) -> Result<ArrayRef> {
    let mut out = arrow_array::builder::LargeStringBuilder::new();
    let mut bytes = 0usize;
    for item in values {
        if let Some(value) = item {
            bytes = bytes.saturating_add(value.as_ref().len());
            if bytes > 32 << 20 {
                return Err(Error::QualityLimit);
            }
            out.append_value(value)
        } else {
            out.append_null()
        }
    }
    Ok(Arc::new(out.finish()))
}
fn number(values: impl Iterator<Item = Option<u64>>) -> Result<ArrayRef> {
    Ok(Arc::new(UInt64Array::from_iter(values)))
}
fn signed(values: impl Iterator<Item = Option<i64>>) -> Result<ArrayRef> {
    Ok(Arc::new(Int64Array::from_iter(values)))
}
fn flag(values: impl Iterator<Item = Option<bool>>) -> Result<ArrayRef> {
    Ok(Arc::new(BooleanArray::from_iter(values)))
}
fn batch(name: &str, columns: Vec<(&str, ArrayRef)>) -> Result<RecordBatch> {
    let schema = Schema::new_with_metadata(
        columns
            .iter()
            .map(|(key, col)| Field::new(*key, col.data_type().clone(), true))
            .collect::<Vec<_>>(),
        HashMap::from([("iati.table".into(), format!("validation/v2/{name}"))]),
    );
    Ok(RecordBatch::try_new(
        Arc::new(schema),
        columns.into_iter().map(|(_, c)| c).collect(),
    )?)
}
// Each listed column is evaluated once per row. Limits bound expansions
// where a long group identifier or category is shared by many issues.
macro_rules! table {
    ($name:literal,$rows:expr,$r:ident, $($key:literal:$ty:ident($value:expr)),+ $(,)?)=>{
        batch($name,vec![$(($key,$ty($rows.iter().map(|$r|$value))?)),+])
    };
}
fn digest(ev: &Evidence) -> String {
    use std::fmt::Write;
    ev.response_sha256()
        .iter()
        .fold(String::with_capacity(64), |mut s, byte| {
            write!(s, "{byte:02x}").unwrap();
            s
        })
}
struct Document<'a> {
    sha: String,
    p: &'a v::Published,
    ev: &'a Evidence,
}
struct Message<'a> {
    sha: &'a str,
    ordinal: u64,
    group: u64,
    f: v::Finding<'a>,
}
struct Location<'a> {
    sha: &'a str,
    issue: u64,
    ordinal: u64,
    c: &'a v::Context,
}
/// One row per distinct response body. Receipt time and replay state belong
/// to the observation of each record. A summary contributes zero issue rows.
pub fn reports<'a>(evidence: impl IntoIterator<Item = &'a Evidence>) -> Result<[RecordBatch; 3]> {
    let mut docs = Vec::new();
    let mut seen = HashSet::new();
    let mut bytes = 0usize;
    for ev in evidence {
        if seen.insert(ev.response_sha256()) {
            bytes = bytes.saturating_add(ev.response_bytes());
            if bytes > 32 << 20 || docs.len() >= 16384 {
                return Err(Error::QualityLimit);
            }
            docs.push(Document {
                sha: digest(ev),
                p: ev.published(),
                ev,
            })
        }
    }
    let mut messages = Vec::new();
    let mut locations = Vec::new();
    for doc in &docs {
        let mut ordinal = 0;
        for (i, g) in doc.p.report.groups().unwrap_or_default().iter().enumerate() {
            for f in g.findings() {
                ordinal += 1;
                messages.push(Message {
                    sha: &doc.sha,
                    ordinal,
                    group: i as u64 + 1,
                    f,
                });
                for (j, c) in f.issue.context.iter().enumerate() {
                    locations.push(Location {
                        sha: &doc.sha,
                        issue: ordinal,
                        ordinal: j as u64 + 1,
                        c,
                    });
                }
            }
        }
    }
    let documents = table!("documents",docs,r,
        "report_sha256":text(Some(&r.sha)),
        "registry_id":text(Some(&r.p.registry_id)),
        "registry_hash":text(Some(&r.p.registry_hash)),
        "registry_name":text(r.p.registry_name.as_deref()),
        "document_url":text(Some(&r.p.document_url)),
        "file_type":text(Some(&r.p.report.file_type)),
        "version":text(Some(&r.p.report.iati_version)),
        "api_version":text(r.p.report.api_version.as_deref()),
        "ruleset_sha":text(r.p.report.ruleset_commit_sha.as_deref()),
        "codelist_sha":text(r.p.report.codelist_commit_sha.as_deref()),
        "prefix_source":text(r.p.report.org_id_prefix_file_name.as_deref()),
        "valid":flag(Some(r.p.valid)),
        "report_valid":flag(Some(r.p.report.valid)),
        "integrity":text(Some(format!("{:?}",r.ev.integrity()))),
        "status":text(Some(format!("{:?}",r.ev.status()))),
        "detail":text(Some(format!("{:?}",r.p.report.detail()))),
        "critical":number(Some(r.p.report.summary.critical)),
        "errors":number(Some(r.p.report.summary.error)),
        "warnings":number(Some(r.p.report.summary.warning)),
        "advisories":number(r.p.report.summary.advisory)
    )?;
    let issues = table!("issues",messages,r,
        "report_sha256":text(Some(r.sha)),
        "issue_ordinal":number(Some(r.ordinal)),
        "group_ordinal":number(Some(r.group)),
        "file_scope":flag(Some(r.f.is_file())),
        "identifier":text(Some(r.f.identifier)),
        "category":text(Some(r.f.category)),
        "rule_id":text(Some(&r.f.issue.id)),
        "severity":text(Some(&r.f.issue.severity)),
        "message":text(Some(&r.f.issue.message)),
        "description":text(r.f.issue.description()),
        "codelist":text(r.f.issue.codelist.as_deref())
    )?;
    let contexts = table!("contexts",locations,r,
        "report_sha256":text(Some(r.sha)),
        "issue_ordinal":number(Some(r.issue)),
        "context_ordinal":number(Some(r.ordinal)),
        "description":text(r.c.text.as_deref()),
        "location":text(r.c.location()),
        "line_number":signed(r.c.line_number),
        "column_number":signed(r.c.column_number)
    )?;
    Ok([documents, issues, contexts])
}
struct Diagnostic<'a> {
    row: &'a Record<'a>,
    ordinal: u64,
    d: &'a validation::Diagnostic,
}
struct Observed<'a> {
    r: &'a Record<'a>,
    a: Option<&'a Assessment>,
    s: Option<v::RecordSummary>,
    gate: Option<(v::Policy, v::Unknown, Selection)>,
}

impl Tables {
    /// Construct a bounded batch. De-duplicate documents across batches by
    /// response digest. The occurrence key must be unique across the snapshot.
    pub fn new(rows: &[Record<'_>]) -> Result<Self> {
        Self::build(rows, None)
    }
    /// Retain annotation and every occurrence. Compute a separate gate using
    /// each row's declared scope and the linked, checked assessment.
    pub fn with_policy(
        rows: &[Record<'_>],
        policy: v::Policy,
        unknown: v::Unknown,
    ) -> Result<Self> {
        Self::build(rows, Some((policy, unknown)))
    }
    fn build(rows: &[Record<'_>], gate: Option<(v::Policy, v::Unknown)>) -> Result<Self> {
        if rows.len() > 65536 {
            return Err(Error::QualityLimit);
        }
        let mut keys = HashSet::new();
        let mut observed = Vec::new();
        let mut diagnostics = Vec::new();
        for r in rows {
            let a = r.official.ok();
            if r.snapshot.is_empty()
                || r.dataset.is_empty()
                || r.ordinal == 0
                || !keys.insert((r.snapshot, r.dataset, r.ordinal))
                || r.policy.is_some() != r.selection.decision.is_some()
                || a.is_some_and(|a| {
                    let p = a.published();
                    p.registry_id != r.source.registry_id
                        || p.registry_hash != r.source.registry_hash
                        || p.report.file_type != r.source.kind.file_type()
                        || r.source.version.is_some_and(|v| v != p.report.iati_version)
                        || a.identifier() != r.source.identifier
                        || a.ordinal().is_some_and(|v| v.get() as u64 != r.ordinal)
                })
            {
                return Err(Error::Key);
            }
            let selection = gate
                .map(|(policy, unknown)| {
                    let decision = a.map_or(v::Decision::Unknown, |a| a.decide(r.scope, policy));
                    Selection::from_decision(Some(decision), unknown)
                        .map(|s| (policy, unknown, s))
                        .map_err(|_| Error::Unresolved)
                })
                .transpose()?;
            observed.push(Observed {
                gate: selection,
                r,
                a,
                s: a.filter(|a| a.identifier_group().is_ok() || a.summary().established)
                    .map(Assessment::summary),
            });
            if let Some(local) = r.local {
                if diagnostics.len() + local.issues.len() > 500_000 {
                    return Err(Error::QualityLimit);
                }
                for (n, d) in local.issues.iter().enumerate() {
                    diagnostics.push(Diagnostic {
                        row: r,
                        ordinal: n as u64 + 1,
                        d,
                    })
                }
            }
        }
        let [documents, issues, contexts] = reports(
            observed
                .iter()
                .filter_map(|x| x.a.map(Assessment::evidence)),
        )?;
        let records = table!("records",observed,x,
            "snapshot":text(Some(x.r.snapshot)),
            "dataset":text(Some(x.r.dataset)),
            "record_ordinal":number(Some(x.r.ordinal)),
            "publisher":text(x.r.publisher),
            "source_sha256":text(x.r.source_sha256),
            "registry_id":text(Some(x.r.source.registry_id)),
            "registry_hash":text(Some(x.r.source.registry_hash)),
            "kind":text(Some(format!("{:?}",x.r.source.kind))),
            "identifier":text(x.r.source.identifier),
            "version":text(x.r.source.version),
            "report_sha256":text(x.a.map(|a|digest(a.evidence()))),
            "group_ordinal":number(x.a.and_then(Assessment::group_ordinal).map(|i|i as u64)),
            "origin":text(x.a.map(|a|format!("{:?}",a.evidence().origin()))),
            "received_unix":number(x.a.and_then(|a|a.evidence().received_at().duration_since(std::time::UNIX_EPOCH).ok().map(|d|d.as_secs()))),
            "replayed":flag(x.a.map(|a|a.evidence().replayed())),
            "attribution":text(x.a.map(|a|format!("{:?}",a.attribution()))),
            "schema_valid":flag(x.a.and_then(Assessment::schema_status)),
            "established":flag(x.s.map(|s|s.established)),
            "critical":number(x.s.map(|s|s.critical)),
            "errors":number(x.s.map(|s|s.error)),
            "warnings":number(x.s.map(|s|s.warning)),
            "advisories":number(x.s.map(|s|s.advisory)),
            "unknown_severity":number(x.s.map(|s|s.unknown)),
            "unavailable":text(x.r.official.err().map(|e|format!("{e:?}"))),
            "scope":text(Some(format!("{:?}",x.r.scope))),
            "policy":text(x.r.policy),
            "decision":text(x.r.selection.decision.map(|d|format!("{d:?}"))),
            "included":flag(Some(x.r.selection.include)),
            "gate_policy":text(x.gate.map(|(p,_,_)|format!("{p:?}"))),
            "unknown_disposition":text(x.gate.map(|(_,u,_)|format!("{u:?}"))),
            "gate_decision":text(x.gate.and_then(|(_,_,s)|s.decision).map(|d|format!("{d:?}"))),
            "gate_included":flag(x.gate.map(|(_,_,s)|s.include)),
            "structural_error":text(x.r.structural.map(|e|&e.message)),
            "structural_path":text(x.r.structural.map(|e|&e.path)),
            "structural_offset":number(x.r.structural.map(|e|e.offset)),
            "local_errors":number(x.r.local.map(|l|l.errors as u64)),
            "local_unchecked":number(x.r.local.map(|l|l.unchecked as u64)),
            "local_omitted":number(x.r.local.map(|l|l.omitted as u64))
        )?;
        let local = table!("local",diagnostics,x,
            "snapshot":text(Some(x.row.snapshot)),
            "dataset":text(Some(x.row.dataset)),
            "record_ordinal":number(Some(x.row.ordinal)),
            "diagnostic_ordinal":number(Some(x.ordinal)),
            "layer":text(Some(format!("{:?}",x.d.layer))),
            "severity":text(Some(format!("{:?}",x.d.severity))),
            "code":text(Some(x.d.code)),
            "message":text(Some(x.d.message)),
            "path":text(Some(&x.d.path)),
            "offset_bytes":number(x.d.offset),
            "occurrence":number(Some(x.d.occurrence as u64))
        )?;
        Ok(Self {
            documents,
            issues,
            contexts,
            records,
            local,
        })
    }
    #[cfg(feature = "parquet")]
    pub fn write_parquet<W: std::io::Write + Send>(&self, outputs: [W; 5]) -> Result<()> {
        for (output, batch) in outputs.into_iter().zip([
            &self.documents,
            &self.issues,
            &self.contexts,
            &self.records,
            &self.local,
        ]) {
            let mut writer = parquet::arrow::ArrowWriter::try_new(output, batch.schema(), None)?;
            writer.write(batch)?;
            writer.close()?;
        }
        Ok(())
    }
}
