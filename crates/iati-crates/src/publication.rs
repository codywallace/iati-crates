// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Publication-scoped Bulk reader. The original seekable source stays with the
//! caller. A second streaming pass is made only when reports are requested.
use crate::{
    bulk,
    schema::{self, Inspected, Inspection, Limits},
};
use std::io::{BufReader, Read, Seek};
#[derive(Debug)]
pub enum Error {
    Integrity(bulk::Error),
    Structure(schema::Error),
    #[cfg(feature = "validator")]
    Validation(crate::validator::Error),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Integrity(e) => write!(f, "publication integrity failure, {e}"),
            Self::Structure(e) => e.fmt(f),
            #[cfg(feature = "validator")]
            Self::Validation(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
type Result<T> = std::result::Result<T, Error>;

pub struct Publication<'a, R> {
    pub source: &'a bulk::Outcome,
    reader: &'a mut R,
    limits: Limits,
    inspect: bool,
}
impl<'a, R: Read + Seek> Publication<'a, R> {
    pub fn new(source: &'a bulk::Outcome, reader: &'a mut R) -> Self {
        Self {
            source,
            reader,
            limits: Limits::default(),
            inspect: false,
        }
    }
    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }
    /// Explicit structural recovery. Every rejected ordinal is reported.
    pub fn inspection(mut self) -> Self {
        self.inspect = true;
        self
    }
    /// Foreign wrapper children are delivered separately. Stage effects until
    /// EOF and digest checks, and check rejected before accepting the scan.
    pub fn visit(
        &mut self,
        mut visitor: impl FnMut(Inspected) -> schema::Result<()>,
    ) -> Result<Inspection> {
        self.reader
            .rewind()
            .map_err(|e| Error::Integrity(e.into()))?;
        self.source
            .read_verified(&mut self.reader, |stream| {
                let input = BufReader::with_capacity(65536, stream);
                if self.inspect {
                    schema::inspect(input, self.limits, |_, item| visitor(item))
                } else {
                    let mut ordinal = 0;
                    let header = schema::visit(input, self.limits, |_, node| {
                        if node.rule().is_some() {
                            ordinal += 1;
                            visitor(Inspected::Record { ordinal, node })
                        } else {
                            visitor(Inspected::Extension(node))
                        }
                    })?;
                    Ok(Inspection {
                        header,
                        rejected: 0,
                    })
                }
            })
            .map_err(Error::Integrity)?
            .map_err(Error::Structure)
    }
}

#[cfg(feature = "validator")]
pub use enriched::*;
#[cfg(feature = "validator")]
mod enriched {
    use super::*;
    use crate::{
        Review, Reviewed,
        validator::{self as v, Coverage, Inventory, Kind, Reports, Scope, Source},
    };
    pub enum Item {
        Included(Reviewed<schema::Node>),
        Excluded(Reviewed<schema::Node>),
        /// Never a typed import, regardless of the validation policy.
        Rejected {
            ordinal: usize,
            identifier: Option<String>,
            diagnostic: Reviewed<schema::Error>,
        },
        Extension(schema::Node),
    }
    pub struct Reported<'a, R> {
        publication: Publication<'a, R>,
        inventory: v::Result<Inventory>,
        report: v::Result<v::Assessment>,
        kind: Kind,
    }
    impl<'a, R: Read + Seek> Publication<'a, R> {
        /// Build a reusable inventory without a report provider. No network.
        pub fn inventory(&mut self) -> Result<Inventory> {
            self.scan_inventory()?.1.map_err(Error::Validation)
        }
        fn scan_inventory(&mut self) -> Result<(Kind, v::Result<Inventory>)> {
            let mut ids = v::InventoryScan::default();
            let scan = self.visit(|item| {
                let id = match &item {
                    Inspected::Record { node, .. } => schema::identifier(node),
                    Inspected::Rejected { identifier, .. } => identifier.as_deref(),
                    Inspected::Extension(_) => return Ok(()),
                };
                // Finish reports overflow even when scanning continues to verify EOF.
                let _ = ids.push(id);
                Ok(())
            })?;
            let kind = if scan.header.wrapper == "iati-activities" {
                Kind::Activity
            } else {
                Kind::Organisation
            };
            let s = self.source;
            let source = Source {
                kind,
                version: Some(scan.header.version.as_str()),
                ..Source::activity(&s.id, s.registry_hash.as_deref().unwrap_or_default(), None)
            };
            let inventory = if s.stale {
                Err(v::Error::Stale)
            } else {
                ids.finish(source)
            };
            Ok((kind, inventory))
        }
        /// Only fetch after a complete inventory and integrity check. No
        /// Validator call for stale or unversioned cache entries.
        pub async fn with_validation(
            mut self,
            reports: &mut impl Reports,
        ) -> Result<Reported<'a, R>> {
            let (kind, inventory) = self.scan_inventory()?;
            let report = match &inventory {
                Ok(i) if !i.is_empty() => {
                    let source = i.source();
                    reports.prepare(&[source]).await;
                    reports.resolve(source)
                }
                Ok(_) => Err(v::Error::NoIdentifier),
                Err(e) => Err(*e),
            };
            Ok(Reported {
                publication: self,
                inventory,
                report,
                kind,
            })
        }
    }
    impl<R: Read + Seek> Reported<'_, R> {
        pub fn inventory(&self) -> v::Result<&Inventory> {
            self.inventory.as_ref().map_err(|e| *e)
        }
        pub fn report(&self) -> v::Result<&v::Assessment> {
            self.report.as_ref().map_err(|e| *e)
        }
        pub fn source(&self) -> &bulk::Outcome {
            self.publication.source
        }
        /// Coverage counts policy decisions, including structurally rejected
        /// ordinals. Only Included has both a typed node and selection.
        pub fn visit(
            &mut self,
            review: &Review<'_>,
            mut visitor: impl FnMut(Item) -> schema::Result<()>,
        ) -> Result<(Inspection, Coverage)> {
            let scope = Scope::from(self.kind);
            let mut coverage = Coverage::default();
            let link = self
                .inventory
                .as_ref()
                .map_err(|e| *e)
                .and_then(|i| i.link(self.report.as_ref().map_err(|e| *e)?));
            let mut failure = None;
            let scan = self.publication.visit(|item| {
                let ordinal = match &item {
                    Inspected::Record { ordinal, .. } | Inspected::Rejected { ordinal, .. } => {
                        *ordinal
                    }
                    Inspected::Extension(_) => 0,
                };
                let evidence = link.as_ref().map_err(|e| *e).and_then(|l| l.at(ordinal));
                let mut reject = |e: v::Error| {
                    failure = Some(e);
                    schema::Error::new("validation admission aborted")
                };
                match item {
                    Inspected::Extension(node) => visitor(Item::Extension(node)),
                    Inspected::Rejected {
                        error,
                        identifier,
                        ordinal,
                    } => visitor(Item::Rejected {
                        ordinal,
                        identifier,
                        diagnostic: review
                            .apply(error, evidence, scope, &mut coverage)
                            .map_err(&mut reject)?,
                    }),
                    Inspected::Record { node, .. } => {
                        let mut row = review
                            .apply(node, evidence, scope, &mut coverage)
                            .map_err(reject)?;
                        row.ordinal = Some(ordinal);
                        visitor(if row.selection.include {
                            Item::Included(row)
                        } else {
                            Item::Excluded(row)
                        })
                    }
                }
            });
            match (scan, failure) {
                (Err(Error::Structure(_)), Some(e)) => Err(Error::Validation(e)),
                (result, _) => Ok((result?, coverage)),
            }
        }
    }
}
