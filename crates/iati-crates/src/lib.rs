// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The libraries this build links and the version of each, in name order. The
/// list follows the enabled features. Store it beside derived data, so a reader
/// can tell which code produced it.
///
/// ```
/// let versions = iati_crates::versions();
/// assert!(versions.contains(&("iati-crates", iati_crates::VERSION)));
/// assert!(versions.iter().any(|(name, _)| *name == "iati-types"));
/// assert!(versions.is_sorted());
/// ```
pub fn versions() -> Vec<(&'static str, &'static str)> {
    let mut versions = vec![
        ("iati-crates", VERSION),
        ("iati-types", iati_types::VERSION),
    ];
    #[cfg(feature = "arrow")]
    versions.push(("iati-arrow", iati_arrow::VERSION));
    #[cfg(feature = "bulk")]
    versions.push(("iati-bulk", iati_bulk::VERSION));
    #[cfg(feature = "codelists")]
    versions.push(("iati-codelists", iati_codelists::VERSION));
    #[cfg(feature = "fx")]
    versions.push(("iati-fx", iati_fx::VERSION));
    #[cfg(feature = "json")]
    versions.push(("iati-json", iati_json::VERSION));
    #[cfg(feature = "schema")]
    versions.push(("iati-schema", iati_schema::VERSION));
    #[cfg(feature = "transform")]
    versions.push(("iati-transform", iati_transform::VERSION));
    #[cfg(feature = "validator")]
    versions.push(("iati-validator", iati_validator::VERSION));
    #[cfg(feature = "xml")]
    versions.push(("iati-xml", iati_xml::VERSION));
    versions.sort_unstable();
    versions
}

#[cfg(feature = "arrow")]
pub use iati_arrow as arrow;
#[cfg(feature = "bulk")]
pub use iati_bulk as bulk;
#[cfg(feature = "codelists")]
pub use iati_codelists as codelists;
#[cfg(feature = "fx")]
pub use iati_fx as fx;
#[cfg(feature = "json")]
pub use iati_json as json;
#[cfg(feature = "schema")]
pub use iati_schema as schema;
#[cfg(feature = "transform")]
pub use iati_transform as transform;
pub use iati_types::*;
#[cfg(feature = "validator")]
pub use iati_validator as validator;
#[cfg(feature = "xml")]
pub use iati_xml as xml;

#[cfg(feature = "datastore")]
pub use iati_json::gateway;
#[cfg(feature = "validation")]
pub use iati_schema::validation;

#[cfg(feature = "validator")]
mod review;
#[cfg(feature = "validator")]
pub use review::{Review, Reviewed};
#[cfg(feature = "datastore")]
pub mod retrieve;
#[cfg(feature = "datastore")]
pub use retrieve::Datastore;

#[cfg(all(feature = "bulk", feature = "schema"))]
pub mod publication;
#[cfg(all(feature = "bulk", feature = "schema"))]
pub use publication::Publication;
