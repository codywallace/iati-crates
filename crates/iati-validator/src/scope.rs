// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{
    Assessment, Attribution, Decision, Detail, Error, Finding, Integrity, Kind, Policy, Published,
    Result, Severity, Source,
};
use std::{collections::HashMap, num::NonZeroUsize, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Activity,
    Organisation,
    Document,
}
impl From<Kind> for Scope {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Activity => Self::Activity,
            Kind::Organisation => Self::Organisation,
        }
    }
}

/// Bound an inventory while parsing. Push every record and only call
/// finish after clean EOF and verification of the source bytes.
#[derive(Default)]
pub struct InventoryScan {
    ordered: Vec<Option<Arc<str>>>,
    unique: HashMap<Arc<str>, Option<NonZeroUsize>>,
    bytes: usize,
    failed: bool,
}
impl InventoryScan {
    pub fn push(&mut self, id: Option<&str>) -> Result<()> {
        self.bytes = self.bytes.saturating_add(id.map_or(0, str::len));
        if self.failed || self.bytes > 32 << 20 || self.ordered.len() >= 1_000_000 {
            self.failed = true;
            return Err(Error::TooLarge);
        }
        let value = id.map(Arc::<str>::from);
        if let Some(v) = &value {
            self.unique
                .entry(v.clone())
                .and_modify(|old| *old = None)
                .or_insert(NonZeroUsize::new(self.ordered.len() + 1));
        }
        self.ordered.push(value);
        Ok(())
    }
    pub fn finish(self, source: Source<'_>) -> Result<Inventory> {
        if self.failed {
            return Err(Error::TooLarge);
        }
        let (id, hash) = source.key()?;
        let version = source
            .version
            .filter(|v| !v.trim().is_empty() && v.len() <= 64)
            .ok_or(Error::MissingSource)?
            .to_owned();
        Ok(Inventory {
            id,
            hash,
            version,
            kind: source.kind,
            ordered: self.ordered,
            unique: self.unique,
        })
    }
}

/// A complete, ordered source scan. Include rejected records, missing IDs and
/// duplicates. Do not build from filtered pages or the report itself.
pub struct Inventory {
    id: String,
    hash: String,
    version: String,
    kind: Kind,
    ordered: Vec<Option<Arc<str>>>,
    unique: HashMap<Arc<str>, Option<NonZeroUsize>>,
}
impl Inventory {
    /// The caller vouches for a complete scan of the named revision. Limits
    /// apply even to empty or duplicate identifiers.
    pub fn from_complete<I, S>(source: Source<'_>, identifiers: I) -> Result<Self>
    where
        I: IntoIterator<Item = Option<S>>,
        S: AsRef<str>,
    {
        let mut scan = InventoryScan::default();
        for item in identifiers {
            scan.push(item.as_ref().map(AsRef::as_ref))?
        }
        scan.finish(source)
    }
    pub fn len(&self) -> usize {
        self.ordered.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ordered.is_empty()
    }
    pub fn source(&self) -> Source<'_> {
        Source {
            kind: self.kind,
            version: Some(&self.version),
            ..Source::activity(&self.id, &self.hash, None)
        }
    }
    /// Reconcile once per publication. A mismatched or partial element table
    /// cannot certify the remaining rows. File findings stay at file scope.
    pub fn link<'a>(&'a self, a: &Assessment) -> Result<Linked<'a>> {
        let ev = &a.evidence;
        ev.attach(self.source())?;
        let report = &ev.published().report;
        let meta = report.element_meta()?;
        // Isolate uncertain occurrences only when the entire metadata table
        // aligns. A service-generated suffix never proves which duplicate
        // incurred an issue. Independent unique siblings can still be checked.
        let mut ambiguous = std::collections::HashSet::new();
        if let Some(items) = meta {
            if items.len() != self.len() {
                return Err(Error::SourceMismatch);
            }
            for (i, m) in items.iter().enumerate() {
                if m.index != i {
                    return Err(Error::SourceMismatch);
                }
                let actual = self.ordered[i].as_deref().unwrap_or("");
                let missing = actual.trim().is_empty();
                let name = if missing { "noIdentifier" } else { actual };
                let repeated = matches!(self.unique.get(actual), Some(None));
                if m.identifier != actual
                    && !(missing && m.identifier == name)
                    && !((repeated || missing)
                        && crate::query::duplicate_stem(&m.identifier) == Some(name)
                        && !self.unique.contains_key(m.identifier.as_str()))
                {
                    return Err(Error::SourceMismatch);
                }
                if missing || repeated {
                    ambiguous.insert(m.identifier.as_str());
                }
            }
        }
        let mut complete =
            ev.integrity() == Integrity::Consistent && report.detail() == Detail::Full;
        if let Ok(groups) = report.groups() {
            for group in groups {
                let id = group.identifier.as_str();
                let critical = group
                    .findings()
                    .any(|f| f.issue.level() == Severity::Critical);
                if id == "file" {
                    complete &= !critical;
                    continue;
                }
                if ambiguous.contains(id) {
                    continue;
                }
                let Some(Some(pos)) = self.unique.get(id) else {
                    complete = false;
                    continue;
                };
                if !matches!(ev.index.get(id), Some(Some(_))) || id == "noIdentifier" {
                    complete = false;
                }
                if let Some(items) = meta
                    && items[pos.get() - 1].valid == critical
                {
                    return Err(Error::SourceMismatch);
                }
            }
            if let Some(items) = meta {
                for m in items.iter().filter(|m| !m.valid) {
                    if ambiguous.contains(m.identifier.as_str()) {
                        if !ev.index.contains_key(&m.identifier) {
                            complete = false;
                        }
                        continue;
                    }
                    if !matches!(ev.index.get(&m.identifier), Some(Some(_))) {
                        return Err(Error::SourceMismatch);
                    }
                }
            }
        }
        Ok(Linked {
            inventory: self,
            ev: ev.clone(),
            complete,
        })
    }
}

/// Constant-time lookups after one linear cross-check. Ordinals are one-based.
pub struct Linked<'a> {
    inventory: &'a Inventory,
    ev: Arc<crate::Evidence>,
    complete: bool,
}
impl Linked<'_> {
    pub fn at(&self, ordinal: usize) -> Result<Assessment> {
        let index = ordinal.checked_sub(1).ok_or(Error::SourceMismatch)?;
        let identifier = self
            .inventory
            .ordered
            .get(index)
            .ok_or(Error::SourceMismatch)?
            .as_deref();
        let mut assessment = self.for_source(Source {
            identifier,
            ..self.inventory.source()
        })?;
        assessment.ordinal = NonZeroUsize::new(ordinal);
        Ok(assessment)
    }
    /// Match a Datastore hit without mistaking its Solr offset for an XML ordinal.
    pub fn for_source(&self, source: Source<'_>) -> Result<Assessment> {
        let mut a = self.ev.attach(source)?;
        if matches!(
            a.attribution,
            Attribution::SummaryOnly | Attribution::Ambiguous | Attribution::NoIdentifier
        ) {
            return Ok(a);
        }
        let id = source.identifier.ok_or(Error::NoIdentifier)?;
        match self.inventory.unique.get(id) {
            None => return Err(Error::SourceMismatch),
            Some(None) => {
                a.attribution = Attribution::Ambiguous;
                a.position = None;
            }
            Some(Some(pos)) => {
                if a.position.is_some() {
                    a.attribution = Attribution::Unique
                }
                a.ordinal = Some(*pos);
                a.schema = a.document_report().report.schema_at(*pos, id)?;
                a.complete = self.complete;
            }
        }
        Ok(a)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordSummary {
    pub critical: u64,
    pub error: u64,
    pub warning: u64,
    pub advisory: u64,
    pub unknown: u64,
    /// Counts alone, including all zeroes, never certify a record.
    pub established: bool,
}

impl Assessment {
    pub fn document_report(&self) -> &Published {
        self.published()
    }
    pub fn ordinal(&self) -> Option<NonZeroUsize> {
        self.ordinal
    }
    pub fn identifier(&self) -> Option<&str> {
        self.identifier.as_deref()
    }
    /// Only an explicit matching schema flag. A document flag is never copied here.
    pub fn schema_status(&self) -> Option<bool> {
        self.schema
    }
    /// Display-level matches. Check attribution before using as occurrence evidence.
    pub fn issues(&self) -> impl Iterator<Item = Finding<'_>> {
        self.identifier_group()
            .into_iter()
            .flat_map(crate::Group::findings)
    }
    pub fn summary(&self) -> RecordSummary {
        let mut s = RecordSummary {
            established: self.complete
                && (self.schema.is_some()
                    || self.published().valid
                    || self.issues().any(|f| f.issue.level() == Severity::Critical)),
            ..Default::default()
        };
        for f in self.issues() {
            match f.issue.level() {
                Severity::Critical => s.critical += 1,
                Severity::Error => s.error += 1,
                Severity::Warning => s.warning += 1,
                Severity::Advisory => s.advisory += 1,
                Severity::Unknown => s.unknown += 1,
            }
        }
        s
    }
    pub fn decide(&self, scope: Scope, policy: Policy) -> Decision {
        self.evaluate(scope, &policy)
    }
    /// Gate custom policies with the same identity, scope and integrity checks.
    pub fn evaluate(&self, scope: Scope, rule: &dyn Rule) -> Decision {
        if self.evidence.integrity() != Integrity::Consistent {
            return Decision::Unknown;
        }
        let report = &self.published().report;
        if scope != Scope::Document {
            let expected = if scope == Scope::Activity {
                Kind::Activity
            } else {
                Kind::Organisation
            };
            if expected.file_type() != report.file_type || !self.complete {
                return Decision::Unknown;
            }
        }
        let d = rule.evaluate(scope, self);
        if scope != Scope::Document && d == Decision::Pass && !self.summary().established {
            Decision::Unknown
        } else {
            d
        }
    }
}

/// Custom policy. Use Assessment::evaluate so identity checks also apply.
pub trait Rule {
    fn evaluate(&self, scope: Scope, assessment: &Assessment) -> Decision;
}
impl<F: Fn(Scope, &Assessment) -> Decision> Rule for F {
    fn evaluate(&self, scope: Scope, a: &Assessment) -> Decision {
        self(scope, a)
    }
}
impl Rule for Policy {
    fn evaluate(&self, scope: Scope, a: &Assessment) -> Decision {
        if scope == Scope::Document {
            return a.file_decision(*self);
        }
        if !a.complete
            || scope
                != match a.published().report.file_type.as_str() {
                    "iati-activities" => Scope::Activity,
                    "iati-organisations" => Scope::Organisation,
                    _ => return Decision::Unknown,
                }
        {
            return Decision::Unknown;
        }
        let s = a.summary();
        let advisory = a.published().report.summary.advisory.map(|_| s.advisory);
        let decision = crate::Status::from_counts(
            s.critical.max(u64::from(a.schema == Some(false))),
            s.error,
            s.warning,
            advisory,
        )
        .decide(*self);
        if decision == Decision::Pass && (!s.established || s.unknown > 0) {
            Decision::Unknown
        } else {
            decision
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unknown {
    /// Retain separately identifiable unresolved rows.
    #[default]
    Keep,
    Exclude,
    /// Fail the page before advancing its checkpoint.
    Abort,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub include: bool,
    pub decision: Option<Decision>,
}
impl Selection {
    /// Apply an explicit unknown disposition without changing the decision.
    pub fn from_decision(decision: Option<Decision>, unknown: Unknown) -> Result<Self> {
        let include = match decision {
            Some(Decision::Fail) => false,
            Some(Decision::Unknown) => match unknown {
                Unknown::Keep => true,
                Unknown::Exclude => false,
                Unknown::Abort => return Err(Error::Unresolved),
            },
            _ => true,
        };
        Ok(Self { include, decision })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub input: u64,
    pub included: u64,
    pub excluded: u64,
    pub unresolved: u64,
    pub unavailable: u64,
    pub pending: u64,
    pub missing: u64,
    pub mismatched: u64,
    pub stale: u64,
    pub unverified: u64,
}
impl Coverage {
    /// No rule means annotation only. Unavailable is a subset of unresolved.
    pub fn record(
        &mut self,
        evidence: &Result<Assessment>,
        scope: Scope,
        rule: Option<&dyn Rule>,
        unknown: Unknown,
    ) -> Result<Selection> {
        let decision = rule.map(|rule| {
            evidence
                .as_ref()
                .map_or(Decision::Unknown, |a| a.evaluate(scope, rule))
        });
        let unresolved = decision == Some(Decision::Unknown)
            || evidence.is_err()
            || (decision.is_none()
                && evidence.as_ref().is_ok_and(|a| {
                    a.evidence.integrity() != Integrity::Consistent
                        || (scope != Scope::Document && !a.summary().established)
                }));
        let selection = Selection::from_decision(decision, unknown)?;
        let include = selection.include;
        self.input += 1;
        self.included += u64::from(include);
        self.excluded += u64::from(!include);
        self.unresolved += u64::from(unresolved);
        match evidence {
            Err(e) => {
                self.unavailable += 1;
                match e {
                    Error::Pending => self.pending += 1,
                    Error::MissingSource | Error::NotFound | Error::OfflineMiss => {
                        self.missing += 1
                    }
                    Error::SourceMismatch => self.mismatched += 1,
                    Error::Stale => self.stale += 1,
                    _ => {}
                }
            }
            Ok(a) if scope != Scope::Document && !a.summary().established => self.unverified += 1,
            _ => {}
        }
        Ok(selection)
    }
}

impl std::ops::AddAssign for Coverage {
    fn add_assign(&mut self, rhs: Self) {
        self.input += rhs.input;
        self.included += rhs.included;
        self.excluded += rhs.excluded;
        self.unresolved += rhs.unresolved;
        self.unavailable += rhs.unavailable;
        self.pending += rhs.pending;
        self.missing += rhs.missing;
        self.mismatched += rhs.mismatched;
        self.stale += rhs.stale;
        self.unverified += rhs.unverified;
    }
}
