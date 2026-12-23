// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Inspect IATI Validator evidence without silently filtering or transmitting data.
//!
//! [`Published`] reads the Existing Report envelope. [`Report`] is the internal,
//! grouped report, also used by the optional explicit XML submission API.
//! [`Session`] annotates rows using a provider. Nothing connects to a network
//! unless the caller provides a network-backed provider or invokes the HTTP client.
//!
//! ```
//! use iati_validator::{Report, Status, Policy, Decision};
//! let report = Report::parse(br#"{
//!  "valid":true, "fileType":"iati-activities", "iatiVersion":"2.03",
//!  "summary":{"critical":0,"error":2,"warning":1}
//! }"#)?;
//! assert!(report.valid);
//! assert_eq!(report.status(), Status::Error);
//! assert_eq!(report.decide(Policy::NoCritical), Decision::Pass);
//! assert_eq!(report.decide(Policy::NoErrors), Decision::Fail);
//! assert!(report.findings().is_err()); // this response omitted all details
//! # Ok::<(), iati_validator::Error>(())
//! ```
#![forbid(unsafe_code)]
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

mod model;
mod scope;
mod snapshot;
pub use scope::*;
pub use snapshot::*;
mod query;
#[cfg(feature = "http")]
mod transport;
pub use model::*;
pub use query::*;
#[cfg(feature = "http")]
pub use transport::*;

/// Limits apply to uncompressed response bytes and local report inputs.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Errors contain no raw request, server message, key or user-supplied field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Malformed,
    TooLarge,
    InvalidSelector,
    MissingSource,
    Stale,
    SourceMismatch,
    SummaryOnly,
    Ambiguous,
    Unlisted,
    NoIdentifier,
    NoIdentity,
    CallLimit,
    CacheLimit,
    NotFound,
    Pending,
    Unknown404,
    Unauthorized,
    Forbidden,
    Throttled { retry_after_seconds: Option<u64> },
    BadRequest(u16),
    Redirect,
    Server(u16),
    UnexpectedStatus(u16),
    Timeout,
    Transport,
    Client,
    InvalidKey,
    OfflineMiss,
    CorruptSnapshot,
    Unresolved,
    InvalidOptions,
    InvalidXmlInput,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IATI Validator {:?}", self)
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Response detail requested from the Existing Report service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Summary,
    Full,
}
