// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{
    Decision, Detail, Error, Finding, Group, Integrity, Policy, Published, Result, Status,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

/// Exactly one published-document selector. A Solr row ID is not a registry ID.
#[derive(Clone, Copy)]
pub enum Selector<'a> {
    Id(&'a str),
    Hash(&'a str),
    Name(&'a str),
    Url(&'a str),
}
impl<'a> Selector<'a> {
    pub fn parameter(self) -> Result<(&'static str, &'a str)> {
        let (key, value) = match self {
            Self::Id(s) => ("id", s),
            Self::Hash(s) => ("hash", s),
            Self::Name(s) => ("name", s),
            Self::Url(s) => ("url", s),
        };
        if value.trim().is_empty() || value.len() > 4096 || value.chars().any(char::is_control) {
            return Err(Error::InvalidSelector);
        }
        Ok((key, value))
    }
    fn matches(self, p: &Published) -> bool {
        match self {
            Self::Id(s) => p.registry_id == s,
            Self::Hash(s) => p.registry_hash == s,
            Self::Name(s) => p.registry_name.as_deref() == Some(s),
            Self::Url(s) => p.document_url == s,
        }
    }
}
/// Supply a local replay, a user-managed transport, or the opt-in HTTP client.
pub trait Provider {
    fn fetch(&mut self, selector: Selector<'_>, detail: Detail) -> Result<Vec<u8>>;
}
impl<F> Provider for F
where
    F: FnMut(Selector<'_>, Detail) -> Result<Vec<u8>>,
{
    fn fetch(&mut self, selector: Selector<'_>, detail: Detail) -> Result<Vec<u8>> {
        self(selector, detail)
    }
}

/// Read one published report and verify the selected identity. A provider may
/// return a full response for a summary request, never the reverse.
pub fn lookup(
    provider: &mut impl Provider,
    selector: Selector<'_>,
    detail: Detail,
) -> Result<Evidence> {
    selector.parameter()?;
    let bytes = provider.fetch(selector, detail)?;
    check(Evidence::parse(&bytes)?, selector, detail)
}
pub(crate) fn check(
    evidence: Evidence,
    selector: Selector<'_>,
    detail: Detail,
) -> Result<Evidence> {
    if !selector.matches(evidence.published()) {
        return Err(Error::SourceMismatch);
    }
    if detail == Detail::Full && evidence.published.report.detail() != Detail::Full {
        return Err(Error::SummaryOnly);
    }
    Ok(evidence)
}

/// Names on the three Datastore collections. Request these fields alongside
/// your normal projection. 'id' remains the opaque source-row paging key.
pub const DATASTORE_FIELDS: &str =
    "id,iati_activities_document_id,iati_activities_document_hash,iati_identifier,dataset_version";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Activity,
    Organisation,
}
impl Kind {
    pub fn file_type(self) -> &'static str {
        match self {
            Self::Activity => "iati-activities",
            Self::Organisation => "iati-organisations",
        }
    }
}

/// An assertion about identifier frequency in the whole source document.
/// A single query page does not establish uniqueness.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Multiplicity {
    #[default]
    Unknown,
    Duplicate,
}

/// A borrowed view over the identity of an input record.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub registry_id: &'a str,
    pub registry_hash: &'a str,
    pub kind: Kind,
    pub version: Option<&'a str>,
    pub identifier: Option<&'a str>,
    pub multiplicity: Multiplicity,
}
impl<'a> Source<'a> {
    pub fn activity(id: &'a str, hash: &'a str, identifier: Option<&'a str>) -> Self {
        Self {
            registry_id: id,
            registry_hash: hash,
            kind: Kind::Activity,
            version: None,
            identifier,
            multiplicity: Multiplicity::Unknown,
        }
    }
    pub fn organisation(id: &'a str, hash: &'a str, identifier: Option<&'a str>) -> Self {
        Self {
            kind: Kind::Organisation,
            ..Self::activity(id, hash, identifier)
        }
    }
}
/// Use this trait on local row types or a wrapper in the facade.
pub trait Sourced: Sized {
    fn source(&self) -> Source<'_>;
    /// Always returns the original row. A missing or unusable report is visible.
    fn with_validation<P: Provider>(self, session: &mut Session<P>) -> Enriched<Self> {
        let assessment = session.assess(self.source());
        Enriched {
            row: self,
            assessment,
        }
    }
}
impl Sourced for Source<'_> {
    fn source(&self) -> Source<'_> {
        *self
    }
}

/// Add evidence lazily to a fallible query. Preserve input errors and row order.
/// Lookups occur only for consumed successful rows. No implicit filtering.
pub trait ValidateQuery<T: Sourced, E>: Iterator<Item = std::result::Result<T, E>> + Sized {
    fn with_validation<'a, P: Provider + 'a>(
        self,
        session: &'a mut Session<P>,
    ) -> impl Iterator<Item = std::result::Result<Enriched<T>, E>> + 'a
    where
        Self: 'a,
        T: 'a,
        E: 'a,
    {
        self.map(move |result| result.map(|row| row.with_validation(session)))
    }
}
impl<T: Sourced, E, I: Iterator<Item = std::result::Result<T, E>>> ValidateQuery<T, E> for I {}

/// A minimal projection of a Datastore activity, transaction or budget hit.
/// For transactions and budgets the identifier points to the parent activity.
#[derive(Deserialize, Debug)]
pub struct DatastoreRow {
    pub id: String,
    #[serde(rename = "iati_activities_document_id")]
    pub document_id: Option<String>,
    #[serde(rename = "iati_activities_document_hash")]
    pub document_hash: Option<String>,
    pub dataset_version: Option<String>,
    pub iati_identifier: Option<String>,
}
impl Sourced for DatastoreRow {
    fn source(&self) -> Source<'_> {
        Source {
            version: self.dataset_version.as_deref(),
            ..Source::activity(
                self.document_id.as_deref().unwrap_or_default(),
                self.document_hash.as_deref().unwrap_or_default(),
                self.iati_identifier.as_deref(),
            )
        }
    }
}
/// A report only lists findings. Absence from the list is never a record certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribution {
    /// The source was checked for unique identifiers and the report has a single group.
    Unique,
    /// The identifier matches, but the complete source population was not inspected.
    IdentifierOnly,
    Ambiguous,
    NotListed,
    NoIdentifier,
    SummaryOnly,
}

// A suffix flags possible ambiguity. It is never an occurrence selector.
pub(crate) fn duplicate_stem(id: &str) -> Option<&str> {
    let (stem, tail) = id.strip_suffix(')')?.rsplit_once('(')?;
    (!tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit())).then_some(stem)
}

/// A response with immutable identity, receipt time and one index per document.
pub struct Evidence {
    published: Published,
    pub(crate) index: HashMap<String, Option<usize>>,
    file_groups: Vec<usize>,
    integrity: Integrity,
    sha256: [u8; 32],
    pub(crate) received: SystemTime,
    pub(crate) raw: Arc<[u8]>,
    pub(crate) origin: crate::Origin,
    pub(crate) replayed: bool,
}
impl Evidence {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let published = Published::parse(bytes)?;
        let integrity = published.integrity();
        let mut index = HashMap::new();
        let mut file_groups = Vec::new();
        if let Ok(subjects) = published.report.groups() {
            for (position, g) in subjects.iter().enumerate() {
                if g.identifier == "file" {
                    file_groups.push(position);
                    continue;
                }
                // The service may append "(2)" to a duplicate ID. Never infer an ordinal.
                if let Some(stem) = duplicate_stem(&g.identifier) {
                    index.insert(stem.to_owned(), None);
                    index.insert(g.identifier.clone(), None);
                }
                index
                    .entry(g.identifier.clone())
                    .and_modify(|v| *v = None)
                    .or_insert(Some(position));
            }
        }
        Ok(Self {
            published,
            index,
            file_groups,
            integrity,
            sha256: Sha256::digest(bytes).into(),
            received: SystemTime::now(),
            raw: bytes.into(),
            origin: crate::Origin::Provided,
            replayed: false,
        })
    }
    pub fn published(&self) -> &Published {
        &self.published
    }
    /// Service creation time as supplied by the published report endpoint.
    /// Absent or non-string metadata gives no timestamp. Never use receipt time
    /// or an upstream catalogue commit to infer this value.
    pub fn validation_created(&self) -> Option<&str> {
        self.published
            .extra
            .get("validation_created")?
            .as_str()
            .filter(|v| !v.trim().is_empty())
    }
    pub fn response_bytes(&self) -> usize {
        self.raw.len()
    }
    pub fn response_sha256(&self) -> [u8; 32] {
        self.sha256
    }
    /// Local acquisition or replay time. Never interpreted as the upstream validation time.
    pub fn received_at(&self) -> SystemTime {
        self.received
    }
    pub fn integrity(&self) -> Integrity {
        self.integrity
    }
    pub fn status(&self) -> Status {
        self.published.report.assessed(self.integrity)
    }
    pub fn attach(self: &Arc<Self>, source: Source<'_>) -> Result<Assessment> {
        let p = &self.published;
        if source.registry_id != p.registry_id
            || source.registry_hash != p.registry_hash
            || source.kind.file_type() != p.report.file_type
            || source.version.is_some_and(|v| v != p.report.iati_version)
        {
            return Err(Error::SourceMismatch);
        }
        let (attribution, position) = match source.identifier {
            _ if p.report.detail() == Detail::Summary => (Attribution::SummaryOnly, None),
            None | Some("file" | "noIdentifier") => (Attribution::NoIdentifier, None),
            Some(s) if s.trim().is_empty() => (Attribution::NoIdentifier, None),
            _ if source.multiplicity == Multiplicity::Duplicate => (Attribution::Ambiguous, None),
            Some(s) => match self.index.get(s) {
                Some(None) => (Attribution::Ambiguous, None),
                None => (Attribution::NotListed, None),
                Some(Some(i)) => (Attribution::IdentifierOnly, Some(*i)),
            },
        };
        Ok(Assessment {
            evidence: self.clone(),
            attribution,
            position,
            identifier: source.identifier.map(Arc::from),
            ordinal: None,
            schema: None,
            complete: false,
        })
    }
}

#[derive(Clone)]
pub struct Assessment {
    pub(crate) evidence: Arc<Evidence>,
    pub(crate) attribution: Attribution,
    pub(crate) position: Option<usize>,
    pub(crate) identifier: Option<Arc<str>>,
    pub(crate) ordinal: Option<std::num::NonZeroUsize>,
    pub(crate) schema: Option<bool>,
    pub(crate) complete: bool,
}
impl Assessment {
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
    pub fn published(&self) -> &Published {
        self.evidence.published()
    }
    /// One-based report group for an exact occurrence match only.
    pub fn group_ordinal(&self) -> Option<usize> {
        self.position
            .filter(|_| self.attribution == Attribution::Unique)
            .map(|i| i + 1)
    }
    pub fn attribution(&self) -> Attribution {
        self.attribution
    }
    /// File-level policy only, never an individual activity verdict.
    pub fn file_decision(&self, policy: Policy) -> Decision {
        self.evidence.status().decide(policy)
    }
    pub fn file_findings(&self) -> Result<impl Iterator<Item = Finding<'_>>> {
        let groups = self.published().report.groups()?;
        Ok(self
            .evidence
            .file_groups
            .iter()
            .flat_map(move |i| groups[*i].findings()))
    }
    /// Context for this identifier, with uniqueness explicitly visible via attribution().
    pub fn identifier_group(&self) -> Result<&Group> {
        match self.position {
            Some(i) => Ok(&self.published().report.groups()?[i]),
            None => Err(match self.attribution {
                Attribution::SummaryOnly => Error::SummaryOnly,
                Attribution::NotListed => Error::Unlisted,
                Attribution::NoIdentifier => Error::NoIdentifier,
                _ => Error::Ambiguous,
            }),
        }
    }
    /// Exact record findings are only available when the caller has proved uniqueness.
    pub fn record_findings(&self) -> Result<impl Iterator<Item = Finding<'_>>> {
        let g = self.identifier_group()?;
        if self.attribution != Attribution::Unique {
            return Err(Error::Ambiguous);
        }
        Ok(g.findings())
    }
}

pub struct Enriched<T> {
    pub row: T,
    pub assessment: Result<Assessment>,
}
impl<T> Enriched<T> {
    pub fn file_decision(&self, policy: Policy) -> Decision {
        self.assessment
            .as_ref()
            .map_or(Decision::Unknown, |a| a.file_decision(policy))
    }
}

/// A bounded query, with positive and negative receipts memoised across pages.
/// Start a new session to refresh. The byte limit counts wire input, not resident memory.
#[derive(Debug, Clone, Copy)]
pub struct LookupBudget {
    pub max_lookups: usize,
    pub max_response_bytes: usize,
}
impl Default for LookupBudget {
    fn default() -> Self {
        Self {
            max_lookups: 4,
            max_response_bytes: 32 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub lookups: usize,
    pub cache_hits: usize,
    pub retained_bytes: usize,
}
pub struct Session<P> {
    pub(crate) provider: P,
    pub(crate) detail: Detail,
    pub(crate) budget: LookupBudget,
    pub(crate) stats: Stats,
    cache: HashMap<(String, String), Result<Arc<Evidence>>>,
    pub(crate) stop: Option<Error>,
}
impl<P> Session<P> {
    pub fn new(provider: P, detail: Detail, budget: LookupBudget) -> Self {
        Self {
            provider,
            detail,
            budget,
            stats: Stats::default(),
            cache: HashMap::new(),
            stop: None,
        }
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn into_provider(self) -> P {
        self.provider
    }
    /// Drop one revision (including a cached failure). A new session resets
    /// request limits and terminal authentication or throttling errors.
    pub fn invalidate(&mut self, id: &str, hash: &str) {
        if let Some(Ok(e)) = self.cache.remove(&(id.into(), hash.into())) {
            self.stats.retained_bytes -= e.raw.len();
        }
    }
    /// Request fresh evidence for the same publication, charging the existing
    /// session budget. Works with local providers and the optional HTTP client.
    /// Keep the old assessment or its pinned snapshot separately. This evicts
    /// the cache entry only. Failure never substitutes the previous verdict.
    pub async fn refresh(&mut self, source: Source<'_>) -> Result<Assessment>
    where
        Self: Reports,
    {
        source.key()?;
        self.invalidate(source.registry_id, source.registry_hash);
        self.prepare(&[source]).await;
        self.resolve(source)
    }
    /// Insert a previously verified snapshot without charging a network request.
    pub fn seed(&mut self, ev: Evidence) -> Result<()> {
        let p = ev.published();
        let key = (p.registry_id.clone(), p.registry_hash.clone());
        if self.cache.contains_key(&key) {
            return Err(Error::Ambiguous);
        }
        if self.cache.len() >= self.budget.max_lookups {
            return Err(Error::CacheLimit);
        }
        self.store(key, Ok(ev)).map(|_| ())
    }
    pub(crate) fn allowed(&self) -> Result<()> {
        if let Some(e) = self.stop {
            return Err(e);
        }
        if self.stats.lookups >= self.budget.max_lookups {
            return Err(Error::CallLimit);
        }
        if self.cache.len() >= self.budget.max_lookups
            || self.stats.retained_bytes >= self.budget.max_response_bytes
        {
            return Err(Error::CacheLimit);
        }
        Ok(())
    }
    pub(crate) fn store(
        &mut self,
        key: (String, String),
        result: Result<Evidence>,
    ) -> Result<Arc<Evidence>> {
        let value = result.and_then(|ev| {
            if ev.published.registry_hash != key.1 || ev.published.registry_id != key.0 {
                return Err(Error::SourceMismatch);
            }
            if self.detail == Detail::Full && ev.published.report.detail() != Detail::Full {
                return Err(Error::SummaryOnly);
            }
            if ev.raw.len() > self.budget.max_response_bytes - self.stats.retained_bytes {
                return Err(Error::CacheLimit);
            }
            self.stats.retained_bytes += ev.raw.len();
            Ok(Arc::new(ev))
        });
        if let Err(
            e @ (Error::Throttled { .. }
            | Error::Unauthorized
            | Error::Forbidden
            | Error::InvalidKey
            | Error::Redirect
            | Error::CacheLimit),
        ) = value
        {
            self.stop = Some(e);
        }
        self.cache.insert(key, value.clone());
        value
    }
    pub(crate) fn cached(&self, key: &(String, String)) -> Option<Result<Arc<Evidence>>> {
        self.cache.get(key).cloned()
    }
    /// Read only from this session. Never initiate a provider call.
    pub fn cached_assessment(&self, src: Source<'_>) -> Result<Assessment> {
        self.cached(&src.key()?)
            .unwrap_or_else(|| Err(self.allowed().err().unwrap_or(Error::OfflineMiss)))?
            .attach(src)
    }
}
impl Source<'_> {
    pub(crate) fn key(self) -> Result<(String, String)> {
        if Selector::Id(self.registry_id).parameter().is_err()
            || Selector::Hash(self.registry_hash).parameter().is_err()
        {
            return Err(Error::MissingSource);
        }
        Ok((self.registry_id.to_owned(), self.registry_hash.to_owned()))
    }
}
impl<P: Provider> Session<P> {
    pub fn assess(&mut self, source: Source<'_>) -> Result<Assessment> {
        let key = source.key()?;
        if let Some(cached) = self.cached(&key) {
            self.stats.cache_hits += 1;
            return cached?.attach(source);
        }
        self.allowed()?;
        self.stats.lookups += 1;
        let result = lookup(
            &mut self.provider,
            Selector::Id(source.registry_id),
            self.detail,
        );
        self.store(key, result)?.attach(source)
    }
}

/// Page-oriented enrichment. Preparing a page never changes row selection.
/// Resolve after preparation to obtain per-row errors, including quota failures.
#[allow(async_fn_in_trait)]
pub trait Reports {
    async fn prepare(&mut self, sources: &[Source<'_>]);
    fn resolve(&self, source: Source<'_>) -> Result<Assessment>;
}
impl<P: Provider> Reports for Session<P> {
    async fn prepare(&mut self, sources: &[Source<'_>]) {
        for &s in sources {
            let _ = self.assess(s);
        }
    }
    fn resolve(&self, s: Source<'_>) -> Result<Assessment> {
        self.cached_assessment(s)
    }
}
/// A provider for use with seeded sessions. Missing responses stay offline.
pub struct Offline;
impl Provider for Offline {
    fn fetch(&mut self, _: Selector<'_>, _: Detail) -> Result<Vec<u8>> {
        Err(Error::OfflineMiss)
    }
}
