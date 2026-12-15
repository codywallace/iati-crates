# Finding a recipient-country budget

The [facade example](../crates/iati-crates/examples/organisation_budgets.rs) answers one question. What amount did the organisation publish for Zambia for the calendar year 2027? From the workspace run

```sh
cargo run --locked -p iati-crates --no-default-features --features schema --example organisation_budgets
```

```text
demo@v1 record 1 budget 1 | XM-DEMO-1001 via XM-DEMO-1001 | ZM 2027-01-01..2027-12-31 | USD 250000.00 (inherited) | status 2 (committed) | value-date 2026-10-01
```

Use `-- file.xml dataset-id immutable-revision` after the command for local XML. The identity is caller-supplied. Use a verified revision or content digest and retain the original bytes. The example streams with `schema::visit`, staging matching answers until EOF. For a large number of matches stage to temporary storage and commit only upon completion. Keep the organisation identifier and `reporting-org/@ref` separately even when the strings match.

## Reading a verified Bulk publication

Select an organisation XML dataset in the full Bulk index. Keep its dataset ID and the verified outcome from a mirror, sync or `dataset.verify_local(reader, limit)?`. The reporting organisation directory describes publishers. An activity’s participating organisation is an activity relationship. Neither is a substitute for `iati-organisations/iati-organisation`.

With `bulk,schema`, open the corresponding original bytes in a seekable reader and call `Publication::new(&outcome, &mut reader).visit(...)`. For each `schema::Inspected::Record { ordinal, node }` use `schema::v203::Organisation::get(&node)` and `org.country_budgets_for("ZM", "2027-01-01", "2027-12-31")`. The first tuple member is the one-based header position among country budgets. Keep the snapshot, dataset, record ordinal and header position. Commit only after the successful integrity and EOF checks. The [verified Bulk test](../crates/iati-crates/tests/review.rs) also demonstrates optional enrichment and stale evidence. The [report example](../crates/iati-crates/examples/bulk_reports.rs) shows an offline session. These lookups are optional. For 2.01 and 2.02 enable `legacy` and use the version-specific views and fields available there.

## Eight reported amounts

| Measure | Reported | Interpretation |
| --- | ---: | --- |
| Total budget | USD 1,000,000 | 2027, indicative |
| Recipient organisation | USD 80,000 | XM-DEMO-2002 |
| Recipient region | EUR 40,000 | Region 298, explicit currency, status omitted, indicative by default |
| Zambia | USD 250,000 | 2027, committed, currency from organisation |
| ZM-01 and ZM-02 | USD 75,000 each | One inherited and one explicit. The USD 150,000 partial detail is contained within the header |
| Total expenditure | USD 760,000 | 2025 |
| Expense line EXP-01 | USD 95,000 | Part of that expenditure |

There are zero transactions. No 2028 header means unreported. An explicit zero is a reported amount. Select exact period boundaries, independently of the value date. Missing required periods fail strict reading. Inspect multiple matching records or overlaps individually. Never infer a share of a region, prorate, convert or silently merge. [IATI’s guidance](https://reference.iatistandard.org/en/guidance/standard-guidance/organisation-budgets-spend/) allows different breakdowns to overlap. It discourages duplication within each breakdown.

## Reconcile without multiplying money

```sh
cargo run --locked -p iati-crates --features analytics --example relational -- target/zambia crates/iati-crates/tests/data/zambia-2.03.xml demo v1
python3 -B scripts/money.py --exercise
```

Choose a fresh destination. The second command uses Polars to verify the [independent expected fields](../scripts/fixtures/zambia-2.03.tsv) and the [versioned decimal paths](monetary-paths.tsv). In relational v3 key a monetary field by snapshot, dataset, record ordinal and `field_id`. Its `node_id` identifies the owner. Join a line’s parent to its header inside that record for period, recipient and status. A line has its own value date and currency resolution. Join individual attributes by node and name before aggregation. For Zambia sum neither line amounts nor header copies produced by a join. Keep budgets separate from planned disbursements, actual transactions and expenditures.

## Pinned archive reconciliation

The [archive](verification-archive.json) was replayed with checksum verification, supported versions only and strict completion. File counts refer to accepted organisation documents. Distinct IDs count trimmed, nonempty, case-sensitive identifier strings. They do not resolve real-world identities. The cross-version total deduplicates those strings again. All 1,733 accepted records had nonblank IDs.

| Version | Files | Records | Distinct IDs | Budget headers | Budget lines | Expenditure headers | Expense lines | Organisation monetary paths |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.01 | 30 | 30 | 29 | 1,053 | 30 | 0 | 0 | 6 |
| 2.02 | 212 | 299 | 286 | 1,430 | 418 | 110 | 194 | 10 |
| 2.03 | 1,381 | 1,404 | 1,337 | 43,360 | 133,064 | 928 | 14,881 | 10 |
| All | 1,623 | 1,733 | 1,624 | 45,843 | 133,512 | 1,038 | 15,075 | 26 |

Budget headers count direct total, country, region and organisation budgets. Expenditure counts direct total-expenditure. The 26 versioned organisation paths plus 24 activity paths make 50. See [the replay harness](../crates/iati-schema/examples/schema_replay.rs). The separate rejected-file inspection is excluded. Structural acceptance provides no official validation verdict.
