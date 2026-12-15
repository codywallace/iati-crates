# Published evidence and local validation

Choose the source first. Enable `datastore` for the hosted search index. Enable `bulk,schema` for publication bytes. Add `validation` for local rules and codelists, `validator` for offline published reports, `validator-http` for a Tokio client and `quality` for analytical tables. The separate `validator-submit` feature exposes explicit XML submission. No enabled feature, parse, local check, report lookup or missing report can initiate an upload.

## Which population do I receive?

The [Datastore FAQ](https://docs.datastore.iatistandard.org/en/latest/faqs/) describes v2 and later, schema eligibility and a possible delay of up to 24 hours. The [activity-level rollout](https://reference.iatistandard.org/en/news/iati-technical-update-september-2022/) and [IATI annual report](https://iatistandard.org/documents/10739/IATI_Annual_Report_2022_EN.pdf#page=16) specify that a critical record can be left out while its eligible siblings enter the index. Our [authenticated comparisons](verification-validator.md) found both cases in practice. Availability, parsing and indexing delays still matter. The [original rollout notice](https://connect.iatistandard.org/post/activity-level-validation-via-the-iati-validator-13837233) also describes operational exceptions for backlogs. The Connect page may require access. Those historical thresholds are unsuitable as client-side filters.

The [Bulk Data Service](https://bulk-data.iatistandard.org/) exposes cached publications, including records outside Datastore eligibility. Keep each index, original member, digest and audit outcome. A registration can lack a cached body. A failed refresh can leave an older usable copy. The mirror audit retains these states independently of XML interpretation. The toolkit never crawls the archive for validation reports.

## Search and page

These examples run inside a fallible async function with a credential supplied by the application. Do not put keys on a command line, in a URL or in logs.

```rust
use iati_crates::{Datastore, validator::{Client, Detail, LookupBudget}};

let iati = Datastore::new(key);
let mut matches = iati.activities().country("ZM").page_size(25).pager()?;
while let Some(page) = matches.next_page(Ok).await? {
    // Each row retains the opaque paging ID and the source publication fields.
    process(page.rows)?;
}

let mut reports = Client::new(key)?.session(Detail::Full, LookupBudget::default());
let hits = iati.activity(identifier).with_validation(&mut reports).fetch().await?;
for row in hits.rows {
    match row.validation() {
        Ok(view) => {
            println!("{:?} {:?}", view.attribution(), view.summary());
            for hit in view.issues() {
                println!("{} {} {}", hit.issue.severity, hit.category, hit.issue.id);
            }
            let file = view.document_report();
            let file_messages = view.file_findings()?;
            let explicit_schema_flag = view.schema_status();
        }
        Err(reason) => eprintln!("Report unavailable {reason}"),
    }
}
```

`fetch` is for bounded queries, up to 1,000 hits and 64 MiB of uncompressed pages. It returns an error if the source selection exceeds either limit. Use `pager` for large results. The plural result for `activity(identifier)` preserves multiple occurrences. `transactions` and `budgets` point to the parent activity. A parent finding supplies no transaction or budget ordinal. The standard `gateway::Pager` remains available for caller-defined Solr predicates. The projection requests only indexed fields supported by the [Datastore API](https://docs.datastore.iatistandard.org/en/latest/api/). Enrichment takes place after paging. No validation parameter is sent to Solr.

A page of matching hits cannot prove that an identifier occurs only once. The bare Datastore response permits display under `IdentifierOnly`. To decide at activity scope, supply a complete source scan from the same revision. Identity includes registry ID, service revision, document kind and the version when available. Neither a globally repeated activity identifier nor a Solr offset identifies an XML occurrence.

## Use the original publication

```rust
use iati_crates::{Publication, Review, publication::Item};
use iati_crates::validator::{Policy, Scope, Unknown};

let mut publication = Publication::new(&outcome, &mut file).inspection();
let inventory = publication.inventory()?;
let mut page_stream = iati.activities().country("ZM")
    .with_validation(&mut reports)
    .inventory(&inventory)
    .validation_policy(Scope::Activity, Policy::NoCritical)
    .unknown(Unknown::Exclude)
    .pager()?;
while let Some(batch) = page_stream.next_page(Ok).await? {
    // Inspect batch.coverage and retain batch.excluded for audit.
    process(batch.rows)?;
}
```

`inventory` performs a complete offline scan. Supply one inventory per relevant revision. A query covering additional files can still have unresolved hits. For transactional loading, do fallible acceptance work **inside** `next_page` and return an error on rollback. `Unknown::Abort` blocks the checkpoint before the receiver runs. The callback must be atomic if its effects are externally visible. Retrying a page reuses the same cached evidence. Refresh a session if its terminal failure or budget should change.

Process a local file directly with `Publication`. The first pass checks the body and builds the inventory. The second checks the same digest while delivering each occurrence. Bulk selection can use regular typed predicates such as recipient-country codes within the record callback.

```rust
let mut verified = Publication::new(&outcome, &mut file)
    .inspection().with_validation(&mut reports).await?;
let review = Review::default().policy(Scope::Activity, Policy::NoCritical);
let (scan, coverage) = verified.visit(&review, |event| {
    match event {
        Item::Included(hit) => {
            let in_zambia = hit.row.named("recipient-country")
                .any(|country| country.attribute("code") == Some("ZM"));
            if in_zambia { stage(hit)?; }
        }
        Item::Excluded(hit) => audit_exclusion(hit)?,
        Item::Rejected { ordinal, identifier, diagnostic } => {
            audit_invalid(ordinal, identifier, diagnostic)?;
        }
        Item::Extension(extension) => preserve(extension)?,
    }
    Ok(())
})?;
```

The example predicates above select activity-level country declarations. Use separate predicates for transaction-level geography. `Review::default()` annotates every record. For an analysis of complete publications select `Scope::Document`. For organisation records choose `Scope::Organisation`. The runnable [Bulk example](../crates/iati-crates/examples/bulk_reports.rs) uses a synthetic provider receipt for both document kinds. The [Datastore example](../crates/iati-crates/examples/datastore_reports.rs) retrieves a single bounded page.

### Strict completion and inspection

Without `inspection()`, any structural rejection aborts the file. With it, one well-formed direct record can fail content checks without suppressing its siblings. The rejected event carries its original one-based position and first structural error. No invalid typed node is created for downstream consumers. The same depth, token, text, node, record-size, attribute and decoding limits apply. Incorrect nesting, malformed references, invalid wrappers, declarations, trailing garbage or exceeding limits abort the scan. No tag searching or byte splicing occurs. Stage earlier callbacks until successful EOF and integrity checks. `scan.header.records` includes rejected positions. A nonzero `scan.rejected` requires an explicit partial-import decision. `coverage.included` counts policy selections independently of structural rejection. Only `Item::Included` can enter typed processing.

### Evidence and policy decisions

A verified one-based position and identifier must agree with any supplied zero-based element entry. Repeated identifiers, placeholder names and missing values are unresolved. A generated suffix can flag ambiguity but never assigns a finding to an occurrence. A correctly aligned unique sibling can still have evidence. A truncated or inconsistent element table blocks occurrence certification. If a mixed publication lacks element flags, a direct critical issue can establish failure. The absence of a matching issue alone cannot establish success.

| Threshold | Critical | Error | Warning | Advisory |
| --- | --- | --- | --- | --- |
| `NoCritical` | Fail | Allow | Allow | Allow |
| `NoErrors` | Fail | Fail | Allow | Allow |
| `NoWarnings` | Fail | Fail | Fail | Allow |
| `Clean` | Fail | Fail | Fail | Fail |

An allowance presumes adequate evidence. Unknown severity, contradictory validity, missing detail for a record, stale cache state and unresolved identities never become a pass. `Unknown::Keep` is the default retention choice. `Exclude` separates unknown rows and `Abort` stops a page. Counts for unresolved and unavailable overlap with retention or exclusion. Use `decision` for a verdict and `include` for the requested retention action. Omitted advisory counts cannot certify `Clean`. A document flag can coexist with errors and warnings under the [official status definitions](https://docs.validator.iatistandard.org/en/latest/statuses/).

```rust
use iati_crates::validator::{Assessment, Decision};
let codelist_rule = |_: Scope, a: &Assessment| {
    if a.issues().any(|f| f.issue.codelist.as_deref() == Some("Sector")) {
        Decision::Fail
    } else {
        Decision::Pass
    }
};
let review = Review::default().rule(Scope::Activity, &codelist_rule)
    .unknown(Unknown::Abort);
```

Call custom rules through `Assessment::evaluate` or `Review` to enforce identity checks. A policy can incorporate caller logic. Local `validation::Validator` diagnostics, rule coverage, pricing prerequisites and financial selection remain independent. The official service may use other codelist snapshots and registration evidence.

### Bounds and replay

Use `Detail::Summary` for document totals or `Full` for record diagnostics. Each session has fixed detail, bounded lookups, negative caching and a retained-body limit. Default GET scheduling is serial. `Options` controls timeout, concurrent GETs and transient retries, which consume the same request budget. Already dispatched calls can finish after a throttle. Begin a new session after respecting the retry interval. `Evidence::snapshot` and `Evidence::replay` preserve exact bytes, digest, origin and acquisition time. Trust the detached digest separately. Store reports privately. See the [specialist guide](../crates/iati-validator/README.md) for limits and the [quality tables](../analytics/README.md) for relational use.

## Incomplete counts and analytical decisions

The performance of a publisher cannot be inferred from missing evidence. A consistent zero summary with no advisory field permits `NoCritical`, `NoErrors` and `NoWarnings`. `status()` reports `AdvisoriesUnreported` and `Clean` returns `Unknown` even through the status shortcut. Contradictory summaries stay indeterminate. A trusted association and adequate evidence are still required at the record scope.

The [upstream flattener](https://github.com/IATI/iati-flattener/blob/2195c046556cb4fb0296a9bda83d0ca8448bb46b/pvt-flatten-iati-document/index.js#L55-L68) reads the document version and [assigns dataset_version](https://github.com/IATI/iati-flattener/blob/2195c046556cb4fb0296a9bda83d0ca8448bb46b/services/activity/flattener.js#L242-L244). The Datastore reader rejects a disagreement with nested `@version` before callbacks. One version can supply the assertion. An absent pair supplies no version evidence. Never substitute a page position or transaction identifier for a verified XML occurrence. Same-total changes across pages still require a stable server snapshot for completeness.

The analytics demo asks Rust to assess each record under `NoErrors` with unknown excluded. Filtering a count of non-critical errors alone would miss critical findings. Inspect `gate_decision` and `gate_included` separately. An explicit keep includes unresolved rows without promoting them to passes. Abort produces an error before publishing tables.

## Changing catalogues and evidence

Use `assessment.evidence().snapshot()?` and pin its receipt digest privately. Save the response hash, registry ID and hash, publication version, retrieval time, `validation_created()` when present, service API and ruleset and codelist revisions. The optional server timestamp is preserved as provided. File-only evidence does not prove occurrence eligibility. Use a complete inventory for organisation and activity filters. Keep annotation, local checks, policies and financial eligibility distinct.

`session.refresh(source).await?` requests evidence again within the existing budget. Hold the earlier assessment or store both receipts under separate hashes. The cache drops the old entry, including a previous failure. A failed refresh supplies no substitute verdict. Replay the original snapshot to see the original severity, rule and context. An unfamiliar rule ID retains its reported severity. [Tracker comparison](upstream-watch.md) only highlights changes for maintainers. It cannot establish production deployment or alter old reports.
