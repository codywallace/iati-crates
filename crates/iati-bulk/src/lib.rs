// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

mod archive;
mod transport;
pub use archive::{Limits, Snapshot};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use thiserror::Error;
pub use transport::Client;

#[derive(Debug, Error)]
pub enum Error {
    #[error("archive or manifest: {0}")]
    Invalid(String),
    #[error("resource limit exceeded: {0}")]
    Limit(&'static str),
    #[error("incomplete mirror")]
    Incomplete,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Worker(#[from] tokio::task::JoinError),
}
pub type Result<T> = std::result::Result<T, Error>;
fn invalid(s: impl Into<String>) -> Error {
    Error::Invalid(s.into())
}
#[derive(Debug, Deserialize, Clone)]
pub struct Cache {
    pub cached_dataset_xml_url: Option<String>,
    pub cached_dataset_url_xml: Option<String>,
    pub cached_dataset_zip_url: Option<String>,
    pub cached_dataset_url_zip: Option<String>,
    pub hash: Option<String>,
    /// Service revision, distinct from the exact-byte digest.
    pub hash_excluding_generated_timestamp: Option<String>,
    pub cached_dataset_xml_etag: Option<String>,
    pub content_length: Option<u64>,
    pub downloaded: Option<String>,
}
impl Cache {
    pub fn xml(&self) -> Option<&str> {
        self.cached_dataset_xml_url
            .as_deref()
            .or(self.cached_dataset_url_xml.as_deref())
    }
    pub fn zip(&self) -> Option<&str> {
        self.cached_dataset_zip_url
            .as_deref()
            .or(self.cached_dataset_url_zip.as_deref())
    }
    pub fn alias_conflict(&self) -> bool {
        [
            (&self.cached_dataset_xml_url, &self.cached_dataset_url_xml),
            (&self.cached_dataset_zip_url, &self.cached_dataset_url_zip),
        ]
        .iter()
        .any(|(a, b)| a.is_some() && b.is_some() && a != b)
    }
}
#[derive(Debug, Deserialize, Clone)]
pub struct Attempt {
    pub error_occurred: Option<bool>,
}
#[derive(Debug, Deserialize, Clone)]
pub struct Dataset {
    pub id: String,
    pub reporting_org_id: String,
    pub reporting_org_short_name: String,
    pub short_name: String,
    pub licence_id: Option<String>,
    pub source_url: Option<String>,
    pub most_recent_get_attempt: Option<Attempt>,
    pub last_known_good_dataset: Cache,
}
impl Dataset {
    pub fn member(&self) -> String {
        format!(
            "iati-data/datasets/{}/{}.xml",
            self.reporting_org_short_name, self.short_name
        )
    }
    pub fn stale(&self) -> bool {
        self.most_recent_get_attempt
            .as_ref()
            .and_then(|a| a.error_occurred)
            == Some(true)
            && self.last_known_good_dataset.xml().is_some()
    }
}
#[derive(Deserialize)]
struct IndexWire {
    datasets: Vec<Dataset>,
    index_created: String,
    index_created_unix_timestamp: i64,
}
#[derive(Clone, Debug)]
pub struct Index {
    datasets: Vec<Dataset>,
    pub index_created: String,
    pub index_created_unix_timestamp: i64,
    digest: String,
}
pub(crate) fn hex(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
impl Index {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let wire: IndexWire = serde_json::from_slice(data)?;
        let index = Self {
            datasets: wire.datasets,
            index_created: wire.index_created,
            index_created_unix_timestamp: wire.index_created_unix_timestamp,
            digest: hex(data),
        };
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for d in &index.datasets {
            let c = &d.last_known_good_dataset;
            if d.id.trim().is_empty() || !ids.insert(&d.id) {
                return Err(invalid("duplicate or blank dataset ID"));
            }
            if [d.reporting_org_short_name.as_str(), d.short_name.as_str()]
                .iter()
                .any(|s| matches!(s.trim(), "" | "." | "..") || s.contains(['/', '\\', '\0']))
            {
                return Err(invalid("invalid manifest path component"));
            }
            if c.xml().is_some()
                && (!paths.insert(d.member())
                    || !c
                        .hash
                        .as_ref()
                        .is_some_and(|v| v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit())))
            {
                return Err(invalid(format!(
                    "missing digest or ambiguous path for {}",
                    d.id
                )));
            }
        }
        Ok(index)
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn datasets(&self) -> &[Dataset] {
        &self.datasets
    }
    pub fn cached(&self) -> usize {
        self.datasets
            .iter()
            .filter(|d| d.last_known_good_dataset.xml().is_some())
            .count()
    }
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Scope {
    Cached,
    Registered,
    Selected,
}
#[derive(Serialize, Debug, Clone, Eq, PartialEq)]
pub enum Status {
    Verified,
    Downloaded,
    Reused,
    Unavailable,
    Excluded,
    Mismatch,
    Failed(String),
}
#[derive(Serialize, Debug, Clone)]
pub struct Outcome {
    pub id: String,
    pub member: String,
    pub stale: bool,
    pub publisher: String,
    pub licence: Option<String>,
    pub source_url: Option<String>,
    pub cached_url: Option<String>,
    pub published_sha1: Option<String>,
    /// Registry revision used to match Validator and Datastore responses.
    /// It does not establish byte integrity.
    pub registry_hash: Option<String>,
    pub downloaded: Option<String>,
    pub alias_conflict: bool,
    pub status: Status,
    pub sha256: Option<String>,
    pub root: Option<String>,
    pub version: Option<String>,
    pub bytes: u64,
}
impl Outcome {
    fn new(d: &Dataset, status: Status) -> Self {
        Self {
            id: d.id.clone(),
            member: d.member(),
            stale: d.stale(),
            publisher: d.reporting_org_id.clone(),
            licence: d.licence_id.clone(),
            source_url: d.source_url.clone(),
            cached_url: d.last_known_good_dataset.xml().map(str::to_owned),
            published_sha1: d.last_known_good_dataset.hash.clone(),
            registry_hash: d
                .last_known_good_dataset
                .hash_excluding_generated_timestamp
                .clone()
                .filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())),
            downloaded: d.last_known_good_dataset.downloaded.clone(),
            alias_conflict: d.last_known_good_dataset.alias_conflict(),
            status,
            sha256: None,
            root: None,
            version: None,
            bytes: 0,
        }
    }
}
#[derive(Serialize, Debug, Default)]
pub struct Audit {
    pub index_sha256: String,
    pub archive_sha256: Option<String>,
    pub index_created: String,
    pub members: usize,
    pub outcomes: Vec<Outcome>,
    pub unexpected: Vec<String>,
}
impl Audit {
    pub fn unavailable(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|i| i.status == Status::Unavailable)
            .count()
    }
    pub fn require_complete(&self, scope: Scope) -> Result<()> {
        if self.unexpected.is_empty()
            && self.outcomes.iter().all(|o| {
                matches!(
                    o.status,
                    Status::Verified | Status::Downloaded | Status::Reused
                ) || o.status == Status::Unavailable && scope == Scope::Cached
                    || o.status == Status::Excluded && scope == Scope::Selected
            })
        {
            Ok(())
        } else {
            Err(Error::Incomplete)
        }
    }
    pub fn digest(&self) -> Result<String> {
        let mut hash = Sha256::new();
        serde_json::to_writer(&mut hash, self)?;
        Ok(format!("{:x}", hash.finalize()))
    }
}
