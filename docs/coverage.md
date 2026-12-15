# Input and field coverage

The unit of ingestion is one source file. Preserve the original bytes and their digest. A successful projection means the selected fields could be read. A separate schema or rules validation step may still be necessary.

## Complete activity and organisation model

The [field inventory](../crates/iati-schema/schema-paths.tsv) is the current reference. It lists every reachable parent-specific path, Rust view, lexical type, occurrence range and foreign child or attribute slot. Counts include the wrappers. Transaction, budget and plan structures are part of the activity totals.

| Version | Activity elements / attributes | Organisation elements / attributes | Extension slots | Total |
| --- | ---: | ---: | ---: | ---: |
| 2.01 | 141 / 156 | 39 / 45 | 285 | 666 |
| 2.02 | 154 / 190 | 56 / 70 | 333 | 803 |
| 2.03 | 201 / 242 | 58 / 71 | 418 | 990 |

The 2.03 transaction has 21 element and 31 attribute paths. Its sibling activity budget has four and six. The reader also covers planned disbursements, participating and related organisations, classifications, location hierarchies, documents, narratives, humanitarian fields, conditions, CRS and forward spending, result and indicator hierarchies, periods, dimensions, baselines, targets and actuals. Organisation accounts include totals, recipient organisation, region and country budgets, budget and expense lines and expenditure.

The [schema API](../crates/iati-schema/README.md) uses checked lexical strings for monetary values and calendar types. It retains repeated children, present empty strings, raw identifiers, explicit attributes, resolved namespace names and mixed extension content. Typed views distinguish same-named fields by context. Inheritance is read separately. Wildcards remain opaque. UTF-8, BOM-marked UTF-16 and declared ISO-8859-1 are supported. Keep the input bytes for comments, processing instructions, formatting, exact namespace declarations and source digests. The reader rejects DTDs. It does not implement 1.x, general-purpose XSD validation, external extension schemas, dynamic type dispatch or XML writing.

## Codes and validation

The [codelist matrix](../crates/iati-codelists/COVERAGE.md) lists all sources, row counts, languages, XPath contexts and vocabulary conditions. [Source verification](../standards/README.md) explains the shared non-core snapshot and external terms.

| Version | Index entries | Core / non-core / replicated tables | Rows | Attribute and text mappings | Standard rule cases |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2.01 | 70 | 8 / 39 / 22 | 5,640 | 81 | 89 |
| 2.02 | 71 | 9 / 39 / 22 | 5,643 | 98 | 89 |
| 2.03 | 71 | 9 / 39 / 22 | 5,645 | 124 | 107 |

The additional [Vocabulary page](https://reference.iatistandard.org/en/iati-standard/203/codelists/vocabulary/) documents a historical split. The 2.03 inventory includes 70 tables. Membership follows the selected core revision and the pinned shared lists. Sector vocabulary 1 selects DAC purpose codes, 2 selects DAC sectors, 7 selects SDG goals, 8 selects SDG targets and 98 or 99 selects publisher codes. The same tokens can have different meanings on tags or aid types. [Country budget items](https://reference.iatistandard.org/en/iati-standard/203/activity-standard/iati-activities/iati-activity/country-budget-items/budget-item/) inherit the parent vocabulary, where 4 means publisher-defined. The resolver additionally checks XML language codes, organisation line and expenditure currencies and A4 location identifiers.

The [standard rules inventory](../crates/iati-schema/RULES.md) lists source contexts, operators, IDs and severities. The structural reader is the first gate. Codelist, business and financial diagnostics then carry separate layers, paths and occurrence numbers. Strict processing rejects errors. Permissive processing exposes them with the record. Both stop on malformed or structurally rejected input. Check `fully_checked()` as well as acceptance to require all applicable checks to be resolved. Missing services, publisher codes or incomplete lists can leave membership unresolved. The validator cannot certify registry exceptions, universal publication compliance or availability of an exchange rate.

## Lightweight XML field matrix

`Base` means the default financial projection. `Extra` means `Options { extended: true, ..Default::default() }`. `Legacy` requires `legacy: true` and uses the common field spelling only. Missing or malformed required values fail the file. The legacy columns describe parser paths, with a smaller evidence set than 2.03.

| Input or field | 2.03 | 2.02 | 2.01 | 1.x |
| --- | --- | --- | --- | --- |
| Activity wrapper, identifier, default currency and transaction order | Base | Legacy | Legacy | Rejected |
| Reporting organisation reference and first name | Base | Legacy | Legacy | Rejected |
| Planned and actual activity dates, civil dates and offsets | Base | Legacy | Legacy | Rejected |
| Transaction reference, type token, transaction date, amount, currency and value date | Base | Legacy | Legacy | Rejected |
| Provider and receiver references, first names, transaction narratives | Base | Legacy | Legacy | Rejected |
| Activity title, description and reporting organisation narratives with language when present | Base | Legacy | Legacy | Rejected |
| Activity and transaction sector, recipient country and region codes, vocabulary and percentages | Extra | Legacy + extra | Legacy + extra | Rejected |
| Budget and planned disbursement kind, period and amount | Extra | Legacy + extra | Legacy + extra | Rejected |
| Result types, titles and indicator counts | Extra | Legacy + extra | Legacy + extra | Rejected |
| Organisation files via `records` with identifier, name narratives and reporting organisation | Base | Legacy | Legacy | Rejected |
| Organisation financial accounts, indicator measurements and extension payloads | Omitted | Omitted | Omitted | Rejected |

An unversioned standalone activity uses the 2.03 projection. A declared fragment version is checked. The legacy profiles share the financial field paths and do not translate 1.x codes. An organisation record needs the organisation reader. Unsupported versions, unexpected document roots, declared non-UTF-8 encodings, DTDs, truncated input, malformed money and duplicate mandatory financial values produce errors. Unknown extension elements are skipped. The parser does not preserve arbitrary XML, whitespace, ordering of unrelated fields or unmodelled attributes. There is no XML writer or round-trip guarantee.

The encounter order of transactions matters. For stable occurrence identity retain snapshot, dataset, one-based activity ordinal and one-based transaction ordinal. Maintain a separate file outcome for errors. Early reader termination cannot certify a file. `strict: true` also requires a reporting organisation with a nonblank reference, a recognised transaction type and a resolvable transaction currency. An organisation needs a name narrative. If every such narrative is empty the reader preserves the empty text and counts this in `Document::unnamed_organisations`. Strict extended mode also checks each plan's funding currency and requires a nonempty result title and an indicator. A blank allocation code fails the extended profile. Codelist membership for result types, sector vocabularies and recipient codes remains outside this projection. `as_of` optionally checks the transaction and value dates against a supplied cut-off. See [reader limits](../crates/iati-xml/README.md).

## Service and export boundaries

| Path | Accepted | Boundary |
| --- | --- | --- |
| Bulk Data Service | Index JSON, selective cache and verified classic ZIP | Index JSON describes registrations. Cached, stale and unavailable states remain distinct. The ZIP retains all source bytes. |
| Financial JSON v1 | One activity, array or identifier map with string amounts | Explicit shape. No flattened Datastore columns. No budget, results or organisation round-trip. Map keys have count and byte caps. |
| Full JSON | `iati-tree/1` single object, ordered array or map by occurrence key. Ordered children, qualified names, lexical money and wrapper language. | Reject duplicate keys, wrong versions, invalid structure and non-string money. JSON has no original XML byte positions. The array visitor retains the input string and one decoded item. |
| Datastore activity | Verified authenticated Solr envelope, offset pages and nested string-valued `iati_json` with child arrays and `text()` | Supply a version if missing. Grouped data cannot recover original interleaving. The projection and full decoder have distinct acceptance criteria. |
| Datastore transaction and budget | Verified separate filtered pages with source ID, IATI identifier, type, dates, amount and currency where present | Index values can lose precision. Use XML or the nested activity for pricing. Never zip unrelated arrays. Stable totals alone cannot exclude concurrent edits. |
| IMF ER | Explicit dated area mappings and monthly period averages. One fetch per group of up to 30 areas. | The caller supplies mapping history. Ambiguous keys, unknown scales, non-normal status, incomplete attributes or missing months fail. |
| Arrow and Parquet v1 | One row per original transaction, Decimal128(38,12), civil dates, optional disbursement valuation | A value outside the representable export range fails the export. Valuations carry their own identity, rate directions, series and original quote strings. |
| Arrow and Parquet v3 | Nodes, fields with raw codes and labels, and distinct monetary occurrences keyed by source record and amount field | Preserve record and transaction ordinals for v1 joins. Explicitly filter budget headers, lines, plans, expenditure or transactions before aggregation. |
| Polars and PostgreSQL | Eager and lazy reads and transaction-scoped staging with occurrence and valuation keys | Examples use separate optional Python dependencies and session-local database tables. |

Do not join multiple one-to-many dimensions directly onto a flow when summing. Allocate a documented set of percentage shares once per dimension. Plans, results and organisation metadata never enter actual transaction totals. See [verification](verification.md) for the evidence and remaining limits.

## Interpreting validation outcomes

The base reader checks the financial fields above. XML Schema permits some strings and dates that cannot be interpreted safely as typed financial fields. Other schema errors affect paths outside the projection. The [versioned comparison](verification.md#xml-and-schema-comparison) reports both kinds of disagreement. A successful strict parse certifies the selected financial projection only. Run schema and business-rule validation separately when publishing IATI.

## M12–M14 validation coverage

| Area | Implemented and checked | Limit of the evidence |
| --- | --- | --- |
| Published GET | ID, hash, name and URL selectors. Full and summary envelopes, categories, machine IDs, severity, metadata, contexts, schema flags, extra fields | Live Rust integration uses ID. Independent summary GETs confirmed name, hash and URL. All four have offline request and response checks. A name or URL must match the returned identity. |
| Submission | Explicit `submit` method, grouped 200, 400 and 422 decoding, original XML and response digests | Offline request construction and response tests only. No XML uploaded. |
| Report provenance | Receipt time, exact SHA-256, origin and pinned offline replay | A digest checks integrity. Independent trust and freshness remain caller decisions. |
| Datastore | Authenticated activity, transaction and budget pages, nested activity, source fields, parent relationship, retries and atomic callback | A partial page cannot prove XML occurrence identity. Concurrent indexing can change an offset query. |
| Bulk | Verified, cached, stale, failed, unavailable, unsupported and changed inputs. Independent raw and service hashes | Original bytes remain caller-owned. A stale or unmapped source receives no automatic report lookup. |
| Inspection | Well-formed structural failures localized to a direct record with diagnostic and ordinal | Wrapper, XML, I/O, namespace and resource failures abort the file. The strict API keeps its existing EOF contract. |
| Occurrence matching | Version, kind, registry ID, revision, source order and identifier. Duplicate-like suffixes, missing IDs and partial evidence | Never infer an occurrence from a title, identifier alone, Solr offset or suffix. |
| Policy | Four thresholds, three scopes, custom rules, keep, exclude and abort for unknowns | A record needs independently supported evidence. An affirmative record verdict covers only the selected official findings. |
| Scale | Lazy iterator, page scheduling, indexed full report, bounded inventory, negative cache, session invalidation, concurrent GET and retry budgets | A cached report and its index occupy memory. Heap use depends on shape. Private snapshots are explicit. |
| Analytics | Five normalized quality tables, typed amounts in separate facts, eager and lazy Polars, PostgreSQL staging, semi-joins, totals and snapshot comparison | Synthetic service findings exercise the relational design. The complete archive was never sent for validation. |

See the [API guide](validation.md) and [verification record](verification-validator.md). Previous schema, rule and codelist coverage matrices still apply.

## M15–M17 downstream checks

The [release matrix](release-readiness.md) tracks each package and dependency. The [verification record](verification-maintainer.md) covers executable README samples, the country selection control, direct consumers, API boundaries and CI checks. The reader coverage and eligibility choices above still apply.

## Final boundary checks

[Monetary paths](monetary-paths.tsv) are the 50 decimal elements across the three profiles. Decimal attributes include percentages and other non-monetary quantities. Run `python3 -B scripts/money.py --exercise` with Polars to compare six generated XML controls through the Arrow and Parquet exporters, using an exact in-range value at every path. The 2.01 profile has eight activity and six organisation paths. Later profiles each have eight and ten. Local policy, hosted evidence, technical eligibility and legal clearance are separate. Review [source notices](legal/THIRD-PARTY-NOTICES.md) before distribution.

## Organisation and tracker coverage

Of the 50 version-specific monetary paths, 26 belong to organisation publications. [The header and line reconciliation](organisation-budgets.md) gives the precise counts and grains. [Tracker evidence](verification-owner.md) covers the application, codelist and ruleset catalogues as metadata. An entry in those catalogues proves neither an executed check nor a deployment. The [daily watch](upstream-watch.md) is prepared for owner rollout.
