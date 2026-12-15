# Changelog

## Unreleased · 0.2.0

### Final candidate corrections

- Preserve incomplete advisory evidence. Reject ambiguous hosted transaction shapes, version contradictions and malformed XML namespace and attribute syntax.
- Bind exported transactions to checked parent ordinals. Relational v3 covers all standard monetary elements. Validation v2 records scoped policy decisions. Demonstration SQL loaders reject duplicate and partial replays atomically.
- Replace publisher and IMF test inputs with reproducible synthetic scenarios. Preserve historical calculations separately. Include [third-party notices](docs/legal/THIRD-PARTY-NOTICES.md) with every package.
- Adopt [AGPL-3.0-only](LICENSE) for eligible project software across eleven crates. Preserve prior grants, data attribution and third-party terms. [Cody Wallace personally offers separate proprietary terms](docs/legal/LICENSING.md). Require privately countersigned [CLA 1.0](docs/legal/CLA.md) for new outside contributions. Contributors retain copyright. Hosted checks still require deployment.
- Add exact-period organisation budgets, native-currency reconciliation, an explicit report refresh, a private tracker comparison and a [daily upstream review workflow](docs/upstream-watch.md). Retain the original report and source identity across refreshes through pinned snapshots.

The 0.2 development series changes financial behaviour. **Recalculate affected 0.1 totals from source** if the old fixed strategy relabelled currencies at parity or unresolved currencies were skipped. See the [migration guide](docs/migration.md) for compatibility and recalculation steps.

| Area | What changes for callers |
| --- | --- |
| `iati-crates` | One entry point for the specialists. Default features cover offline financial XML and native totals. |
| `iati-types`, `iati-xml`, `iati-transform` | Checked monetary inputs, streaming limits and signed totals with explicit handling of unresolved amounts. |
| `iati-fx` | Value disbursements using dated observations and explicit policy. Keep conversion provenance. |
| `iati-schema`, `iati-codelists` | Read full activities and organisations, inspect transactions and budgets, and resolve versioned codes with documented limits. |
| `iati-json`, `iati-bulk` | Decode financial and full JSON, query indexed records or work from verified publication files. |
| `iati-validator` | Inspect official reports and choose whether to annotate or filter at record or document scope. |
| `iati-arrow` | Export financial, structural and quality tables for analytical workflows. |

The [developer workflow](.github/CONTRIBUTING.md) adds local repository, formatting, test and documentation checks. The [owner rules](docs/maintainers.md) are proposals awaiting activation.

## Published 0.1 packages

The latest verified 0.1 releases are [iati-types 0.1.1](https://crates.io/crates/iati-types/0.1.1), [iati-transform 0.1.1](https://crates.io/crates/iati-transform/0.1.1) and [iati-xml 0.1.0](https://crates.io/crates/iati-xml/0.1.0). Use the corresponding downloaded source when investigating an old result.

See [published tags](https://github.com/codywallace/iati-crates/tags) for package-specific release history. A workspace version can be newer than the latest registry release.
