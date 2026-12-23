// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod convert;
#[cfg(feature = "imf")]
pub mod imf;
pub mod provider;
mod snapshot;
pub mod table;
pub use convert::{convert_activity, convert_money, resolve_source_currency};
pub use provider::{FxError, FxProvider};
pub use snapshot::{Direction, Observation, Policy, Snapshot, Units, Valuation};
pub use table::{FxTable, YearMonth};
