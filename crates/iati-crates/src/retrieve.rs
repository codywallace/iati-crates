// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Explicit Datastore queries. Fetch is bounded to 1,000 source hits and 64 MiB of responses.
//! Use pager for unbounded result sets.
use crate::gateway::{Collection, Error, Pager, Row};

pub struct Datastore<'a> {
    key: &'a str,
}
impl<'a> Datastore<'a> {
    pub fn new(key: &'a str) -> Self {
        Self { key }
    }
    fn select(&self, collection: Collection) -> Query<'a> {
        Query {
            key: self.key,
            collection,
            terms: Vec::new(),
            size: 100,
        }
    }
    pub fn activities(&self) -> Query<'a> {
        self.select(Collection::Activity)
    }
    /// May have multiple occurrences, even across different publications.
    pub fn activity(&self, id: &str) -> Query<'a> {
        self.activities().identifier(id)
    }
    pub fn transactions(&self) -> Query<'a> {
        self.select(Collection::Transaction)
    }
    pub fn budgets(&self) -> Query<'a> {
        self.select(Collection::Budget)
    }
}
pub struct Query<'a> {
    key: &'a str,
    collection: Collection,
    terms: Vec<(&'static str, String)>,
    size: u16,
}
impl<'a> Query<'a> {
    pub fn country(mut self, country: &str) -> Self {
        self.terms.push(("recipient_country_code", country.into()));
        self
    }
    pub fn identifier(mut self, id: &str) -> Self {
        self.terms.push(("iati_identifier", id.into()));
        self
    }
    pub fn document(mut self, id: &str) -> Self {
        self.terms.push(("iati_activities_document_id", id.into()));
        self
    }
    pub fn page_size(mut self, n: u16) -> Self {
        self.size = n;
        self
    }
    fn filter(&self) -> Result<Option<String>, Error> {
        let mut clauses = Vec::new();
        for &(field, ref s) in &self.terms {
            if s.trim().is_empty()
                || s.len() > 4096
                || s.chars().any(char::is_control)
                || (field == "recipient_country_code"
                    && (s.len() != 2 || !s.bytes().all(|b| b.is_ascii_uppercase())))
            {
                return Err(Error::InvalidQuery);
            }
            let text = s.replace('\\', "\\\\").replace('"', "\\\"");
            clauses.push(format!(r#"{field}:"{text}""#));
        }
        Ok((!clauses.is_empty()).then(|| clauses.join(" AND ")))
    }
    pub fn pager(self) -> Result<Pager, Error> {
        Pager::new(
            self.key,
            self.collection,
            "*:*",
            self.filter()?.as_deref(),
            self.size,
        )
    }
    pub async fn fetch(self) -> Result<Vec<Row>, Error> {
        let mut pager = self.pager()?;
        let mut out = Vec::new();
        let mut bytes = 0;
        while pager
            .next_page(|page| {
                bytes += page.wire_bytes;
                if page.total > 1000 || bytes > 64 << 20 {
                    return Err(Error::TooLarge);
                }
                out.extend(page.rows);
                Ok(())
            })
            .await?
            .is_some()
        {}
        Ok(out)
    }

    #[cfg(feature = "validator")]
    pub fn with_validation<'r, R: crate::validator::Reports>(
        self,
        reports: &'r mut R,
    ) -> reviewed::QueryWithReports<'a, 'r, R> {
        reviewed::QueryWithReports {
            query: self,
            reports,
            review: Default::default(),
            inventories: Vec::new(),
        }
    }
}

#[cfg(feature = "validator")]
pub mod reviewed {
    use super::*;
    use crate::{
        Review, Reviewed,
        gateway::{Page, Progress},
        validator::{self as v, Coverage, Inventory, Policy, Reports, Scope, Source, Unknown},
    };
    pub fn parent(row: &Row) -> Source<'_> {
        Source {
            version: row.dataset_version.as_deref(),
            ..Source::activity(
                row.document_id.as_deref().unwrap_or_default(),
                row.document_hash.as_deref().unwrap_or_default(),
                Some(&row.iati_identifier),
            )
        }
    }

    pub struct QueryWithReports<'a, 'r, R> {
        pub(super) query: Query<'a>,
        pub(super) reports: &'r mut R,
        pub(super) review: Review<'r>,
        pub(super) inventories: Vec<&'r Inventory>,
    }
    impl<'r, R: Reports> QueryWithReports<'_, 'r, R> {
        pub fn validation_policy(mut self, scope: Scope, p: Policy) -> Self {
            self.review = self.review.policy(scope, p);
            self
        }
        pub fn review(mut self, r: Review<'r>) -> Self {
            self.review = r;
            self
        }
        pub fn unknown(mut self, unknown: Unknown) -> Self {
            self.review = self.review.unknown(unknown);
            self
        }
        /// Attach a trusted complete source scan. A page alone cannot establish uniqueness.
        pub fn inventory(mut self, i: &'r Inventory) -> Self {
            self.inventories.push(i);
            self
        }
        pub fn pager(self) -> Result<ReviewedPager<'r, R>, Error> {
            let mut bindings = std::collections::HashMap::new();
            for inventory in self.inventories {
                let src = inventory.source();
                if bindings
                    .insert(
                        (src.registry_id.into(), src.registry_hash.into()),
                        (inventory, None),
                    )
                    .is_some()
                {
                    return Err(Error::InvalidQuery);
                }
            }
            Ok(ReviewedPager {
                pager: self.query.pager()?,
                evaluation: Evaluator {
                    reports: self.reports,
                    review: self.review,
                    bindings,
                },
            })
        }
        pub async fn fetch(self) -> Result<Batch, Error> {
            let mut stream = self.pager()?;
            let mut batch = Batch::default();
            while stream
                .next_page(|p| {
                    batch.wire_bytes += p.wire_bytes;
                    if p.total > 1000 || batch.wire_bytes > 64 << 20 {
                        return Err(Error::TooLarge);
                    }
                    batch.total = p.total;
                    batch.coverage += p.coverage;
                    batch.rows.extend(p.rows);
                    batch.excluded.extend(p.excluded);
                    Ok(())
                })
                .await?
                .is_some()
            {}
            Ok(batch)
        }
    }

    #[derive(Default)]
    pub struct Batch {
        pub wire_bytes: usize,
        pub start: u64,
        /// Original source cardinality, before toolkit filtering.
        pub total: u64,
        pub rows: Vec<Reviewed<Row>>,
        pub excluded: Vec<Reviewed<Row>>,
        pub coverage: Coverage,
    }
    type Bindings<'r> = std::collections::HashMap<
        (String, String),
        (&'r Inventory, Option<v::Result<v::Linked<'r>>>),
    >;
    struct Evaluator<'r, R> {
        reports: &'r mut R,
        review: Review<'r>,
        bindings: Bindings<'r>,
    }
    impl<R: Reports> Evaluator<'_, R> {
        async fn evaluate(&mut self, page: Page) -> Result<Batch, Error> {
            self.reports
                .prepare(&page.rows.iter().map(parent).collect::<Vec<_>>())
                .await;
            let mut out = Batch {
                wire_bytes: page.wire_bytes,
                start: page.start,
                total: page.total,
                ..Default::default()
            };
            for row in page.rows {
                let source = parent(&row);
                let evidence = self.reports.resolve(source).and_then(|a| {
                    if let Some((inventory, binding)) = self
                        .bindings
                        .get_mut(&(source.registry_id.into(), source.registry_hash.into()))
                    {
                        let linked = binding
                            .get_or_insert_with(|| inventory.link(&a))
                            .as_ref()
                            .map_err(|e| *e)?;
                        linked.for_source(source)
                    } else {
                        Ok(a)
                    }
                });
                let result = self
                    .review
                    .apply(row, evidence, Scope::Activity, &mut out.coverage)
                    .map_err(|_| Error::Unresolved)?;
                if result.selection.include {
                    out.rows.push(result)
                } else {
                    out.excluded.push(result)
                }
            }
            Ok(out)
        }
    }
    pub struct ReviewedPager<'r, R> {
        pager: Pager,
        evaluation: Evaluator<'r, R>,
    }
    impl<R: Reports> ReviewedPager<'_, R> {
        pub fn progress(&self) -> &Progress {
            self.pager.progress()
        }
        pub async fn next_page<T>(
            &mut self,
            receive: impl FnOnce(Batch) -> Result<T, Error>,
        ) -> Result<Option<T>, Error> {
            let evaluation = &mut self.evaluation;
            self.pager
                .next_page_async(|page| async move { receive(evaluation.evaluate(page).await?) })
                .await
        }
    }
    /// Adapt a page obtained from a caller-owned pager or an offline replay.
    pub async fn annotate(
        page: Page,
        reports: &mut impl Reports,
        review: Review<'_>,
    ) -> Result<Batch, Error> {
        Evaluator {
            reports,
            review,
            bindings: Default::default(),
        }
        .evaluate(page)
        .await
    }
}
