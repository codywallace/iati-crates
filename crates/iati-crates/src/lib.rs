// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]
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
