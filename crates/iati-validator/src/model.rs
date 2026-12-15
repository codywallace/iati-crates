// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{Detail, Error, MAX_BYTES, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

type Fields = BTreeMap<String, Value>;

/// Scoped decision. Unknown never passes a gate.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Pass,
    Fail,
    Unknown,
}

/// Choose the threshold separately from the scope.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Policy {
    /// Reject critical findings only.
    NoCritical,
    /// Reject critical and error findings.
    NoErrors,
    /// Reject warnings and worse. Advisories are allowed.
    NoWarnings,
    /// Require zero findings, including advisories.
    Clean,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Clear,
    /// No critical, error or warning findings. Advisory coverage was omitted.
    AdvisoriesUnreported,
    Advisory,
    Warning,
    Error,
    Critical,
    Indeterminate,
}

/// Retain the exact wire spelling in [`Issue::severity`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Critical,
    Error,
    Warning,
    Advisory,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Summary {
    pub critical: u64,
    pub error: u64,
    pub warning: u64,
    /// Older reports omit the advisory count.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub advisory: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, u64>,
}
impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "critical={}, errors={}, warnings={}",
            self.critical, self.error, self.warning
        )?;
        if let Some(n) = self.advisory {
            write!(f, ", advisories={n}")?;
        }
        if !self.extra.is_empty() {
            write!(f, ", additional severity fields")?;
        }
        Ok(())
    }
}

/// An error can have several contexts. Do not count each context as a separate error.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_number: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_number: Option<i64>,
    #[serde(flatten)]
    pub extra: Fields,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Issue {
    pub id: String,
    pub severity: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codelist: Option<String>,
    pub context: Vec<Context>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
    #[serde(flatten)]
    pub extra: Fields,
}
impl Context {
    pub fn location(&self) -> Option<&str> {
        ["xpath", "path", "location"]
            .into_iter()
            .find_map(|k| self.extra.get(k)?.as_str())
    }
}
impl Issue {
    pub fn description(&self) -> Option<&str> {
        self.extra
            .get("description")
            .and_then(Value::as_str)
            .or_else(|| self.details.as_ref()?.get("description")?.as_str())
    }
    /// Some older definitions call the error level "danger".
    pub fn level(&self) -> Severity {
        match self.severity.as_str() {
            "critical" => Severity::Critical,
            "error" | "danger" => Severity::Error,
            "warning" => Severity::Warning,
            "advisory" => Severity::Advisory,
            _ => Severity::Unknown,
        }
    }
}

/// One issue, with its source grouping preserved.
#[derive(Clone, Copy, Debug)]
pub struct Finding<'a> {
    pub identifier: &'a str,
    pub title: Option<&'a str>,
    pub category: &'a str,
    pub issue: &'a Issue,
}
impl Finding<'_> {
    pub fn is_file(&self) -> bool {
        self.identifier == "file"
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Category {
    pub category: String,
    pub errors: Vec<Issue>,
    #[serde(flatten)]
    pub extra: Fields,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Group {
    pub identifier: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub errors: Vec<Category>,
    #[serde(flatten)]
    pub extra: Fields,
}
impl Group {
    pub fn findings(&self) -> impl Iterator<Item = Finding<'_>> {
        self.errors.iter().flat_map(move |cat| {
            cat.errors.iter().map(move |issue| Finding {
                identifier: &self.identifier,
                title: self.title.as_deref(),
                category: &cat.category,
                issue,
            })
        })
    }
}

// Missing details are a legitimate summary. Explicit null is malformed.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Optional element metadata. The service uses zero-based indexes here.
/// The flag concerns this element's schema only, not its other findings.
#[derive(Debug, Deserialize, Serialize)]
pub struct ElementMeta {
    pub index: usize,
    pub identifier: String,
    pub valid: bool,
    #[serde(flatten)]
    pub extra: Fields,
}

/// Grouped service report. Unknown metadata survives inspection and JSON export.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub valid: bool,
    pub file_type: String,
    pub iati_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruleset_commit_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codelist_commit_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_id_prefix_file_name: Option<String>,
    pub summary: Summary,
    #[serde(
        rename = "iati-activities",
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub activities: Option<Vec<ElementMeta>>,
    #[serde(
        rename = "iati-organisations",
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub organisations: Option<Vec<ElementMeta>>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub errors: Option<Vec<Group>>,
    #[serde(flatten)]
    pub extra: Fields,
}

/// Published-file response from GET /validator/report.
#[derive(Debug, Deserialize, Serialize)]
pub struct Published {
    pub registry_id: String,
    pub registry_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry_name: Option<String>,
    pub document_url: String,
    pub valid: bool,
    pub report: Report,
    #[serde(flatten)]
    pub extra: Fields,
}

/// JSON scope and token guard, independent of the incoming content length.
/// Serde also applies its normal depth, type and trailing-content checks.
fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let (mut quoted, mut escaped, mut units) = (false, false, 0usize);
    // Flattened future fields would otherwise use last-write-wins. Decode
    // object keys (including escapes) without constructing a second JSON tree.
    let mut keys = Vec::<std::collections::HashSet<String>>::new();
    let mut begin = 0;
    for (i, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
        } else if quoted && b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            quoted = !quoted;
            if quoted {
                begin = i;
            } else if bytes[i + 1..].iter().find(|c| !c.is_ascii_whitespace()) == Some(&b':') {
                let key: String =
                    serde_json::from_slice(&bytes[begin..=i]).map_err(|_| Error::Malformed)?;
                if key.starts_with("$serde_json::private::")
                    || !keys.last_mut().ok_or(Error::Malformed)?.insert(key)
                {
                    return Err(Error::Malformed);
                }
            }
        } else if !quoted && b == b'}' {
            keys.pop().ok_or(Error::Malformed)?;
        } else if !quoted && matches!(b, b'{' | b'[' | b',') {
            if b == b'{' {
                if keys.len() >= 128 {
                    return Err(Error::TooLarge);
                }
                keys.push(Default::default())
            }
            units += 1;
            if units > 500_000 {
                return Err(Error::TooLarge);
            }
        }
    }
    serde_json::from_slice(bytes).map_err(|_| Error::Malformed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integrity {
    Consistent,
    UnknownSeverity,
    ConflictingFlags,
    CountMismatch,
    UnknownDocument,
    InvalidMetadata,
}

impl Report {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        parse(bytes)
    }
    pub fn detail(&self) -> Detail {
        if self.errors.is_some() {
            Detail::Full
        } else {
            Detail::Summary
        }
    }
    pub fn groups(&self) -> Result<&[Group]> {
        self.errors.as_deref().ok_or(Error::SummaryOnly)
    }
    pub fn findings(&self) -> Result<impl Iterator<Item = Finding<'_>>> {
        Ok(self.groups()?.iter().flat_map(Group::findings))
    }
    pub fn file_findings(&self) -> Result<impl Iterator<Item = Finding<'_>>> {
        Ok(self.findings()?.filter(Finding::is_file))
    }
    pub fn element_meta(&self) -> Result<Option<&[ElementMeta]>> {
        match (
            &self.activities,
            &self.organisations,
            self.file_type.as_str(),
        ) {
            (None, None, _) => Ok(None),
            (Some(a), None, "iati-activities") | (None, Some(a), "iati-organisations") => {
                Ok(Some(a))
            }
            _ => Err(Error::SourceMismatch),
        }
    }
    /// Read an explicit supplied flag for a verified one-based document ordinal.
    /// Missing metadata returns None. Neither a title nor a query row offset suffices.
    pub fn schema_at(
        &self,
        ordinal: std::num::NonZeroUsize,
        identifier: &str,
    ) -> Result<Option<bool>> {
        let Some(items) = self.element_meta()? else {
            return Ok(None);
        };
        let pos = ordinal.get() - 1;
        let item = items.get(pos).ok_or(Error::SourceMismatch)?;
        if identifier.trim().is_empty()
            || matches!(identifier, "file" | "noIdentifier")
            || item.index != pos
            || item.identifier != identifier
            || (!item.valid && self.valid)
        {
            return Err(Error::SourceMismatch);
        }
        Ok(Some(item.valid))
    }
    /// Inspect inconsistencies rather than repairing flags or losing unknown severities.
    pub fn integrity(&self) -> Integrity {
        let s = &self.summary;
        if self.valid != (s.critical == 0) {
            return Integrity::ConflictingFlags;
        }
        match self.element_meta() {
            Err(_) => return Integrity::InvalidMetadata,
            Ok(Some(items))
                if items
                    .iter()
                    .enumerate()
                    .any(|(i, m)| m.index != i || (!m.valid && self.valid)) =>
            {
                return Integrity::InvalidMetadata;
            }
            _ => {}
        }
        if !s.extra.is_empty() {
            return Integrity::UnknownSeverity;
        }
        if let Ok(entries) = self.findings() {
            let mut seen = [0u64; 4];
            for e in entries {
                match e.issue.level() {
                    Severity::Critical => seen[0] += 1,
                    Severity::Error => seen[1] += 1,
                    Severity::Warning => seen[2] += 1,
                    Severity::Advisory => seen[3] += 1,
                    Severity::Unknown => return Integrity::UnknownSeverity,
                }
            }
            if seen != [s.critical, s.error, s.warning, s.advisory.unwrap_or(0)] {
                return Integrity::CountMismatch;
            }
        }
        if self.valid
            && (!matches!(
                self.file_type.as_str(),
                "iati-activities" | "iati-organisations"
            ) || self.iati_version.trim().is_empty())
        {
            return Integrity::UnknownDocument;
        }
        Integrity::Consistent
    }
    pub(crate) fn assessed(&self, integrity: Integrity) -> Status {
        if integrity != Integrity::Consistent {
            return Status::Indeterminate;
        }
        let s = &self.summary;
        Status::from_counts(s.critical, s.error, s.warning, s.advisory)
    }
    pub fn status(&self) -> Status {
        self.assessed(self.integrity())
    }
    pub fn decide(&self, policy: Policy) -> Decision {
        self.status().decide(policy)
    }
}
impl Status {
    pub(crate) fn from_counts(
        critical: u64,
        error: u64,
        warning: u64,
        advisory: Option<u64>,
    ) -> Self {
        match (critical, error, warning, advisory) {
            (1.., ..) => Self::Critical,
            (_, 1.., ..) => Self::Error,
            (_, _, 1.., _) => Self::Warning,
            (_, _, _, Some(1..)) => Self::Advisory,
            (_, _, _, None) => Self::AdvisoriesUnreported,
            _ => Self::Clear,
        }
    }

    pub fn decide(self, policy: Policy) -> Decision {
        use Policy::*;
        match (self, policy) {
            (Self::Indeterminate, _) | (Self::AdvisoriesUnreported, Clean) => Decision::Unknown,
            (Self::Critical, _)
            | (Self::Error, NoErrors | NoWarnings | Clean)
            | (Self::Warning, NoWarnings | Clean)
            | (Self::Advisory, Clean) => Decision::Fail,
            _ => Decision::Pass,
        }
    }
}
impl Published {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let p: Self = parse(bytes)?;
        if p.registry_id.trim().is_empty() || p.registry_hash.trim().is_empty() {
            return Err(Error::NoIdentity);
        }
        Ok(p)
    }
    pub fn integrity(&self) -> Integrity {
        if self.valid != self.report.valid {
            Integrity::ConflictingFlags
        } else {
            self.report.integrity()
        }
    }
    pub fn status(&self) -> Status {
        self.report.assessed(self.integrity())
    }
    pub fn decide(&self, policy: Policy) -> Decision {
        self.status().decide(policy)
    }
}

/// A presentation filter. It never changes the service summary or a policy decision.
/// All supplied conditions must match. Scope uses exact source spelling.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter<'a> {
    pub identifier: Option<&'a str>,
    pub severity: Option<Severity>,
    pub category: Option<&'a str>,
    pub rule: Option<&'a str>,
    pub include_file: bool,
}
impl Filter<'_> {
    pub fn matches(self, f: &Finding<'_>) -> bool {
        self.identifier
            .is_none_or(|id| f.identifier == id || (self.include_file && f.is_file()))
            && self.severity.is_none_or(|s| f.issue.level() == s)
            && self.category.is_none_or(|c| f.category == c)
            && self.rule.is_none_or(|r| f.issue.id == r)
    }
}
impl Report {
    pub fn select<'a>(
        &'a self,
        filter: Filter<'a>,
    ) -> Result<impl Iterator<Item = Finding<'a>> + 'a> {
        Ok(self.findings()?.filter(move |f| filter.matches(f)))
    }
}
