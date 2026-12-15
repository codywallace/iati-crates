# Rebuilding the standards data

The [upstream monitor](../docs/upstream-watch.md) tracks potential changes independently of these pins. Its inventory cannot change a model or validation decision. Project code uses [AGPL-3.0-only](../docs/legal/LICENSING.md). Preserve [attribution and separate data terms](../docs/legal/THIRD-PARTY-NOTICES.md).

The Cargo packages contain the generated models, six synthetic all-field XML fixtures, rule identifiers and offline codelist tables. Compilation and parsing need no source checkout, Python, Node or network. Use this directory to audit or intentionally update those generated assets.

## Verify without editing packages

Use Python 3.12 or newer with assertions enabled, lxml, curl and Rust. Node is needed only for the optional JavaScript differential. Run from the workspace root.

```sh
python3 -m venv target/iati-tools
target/iati-tools/bin/python -m pip install lxml
target/iati-tools/bin/python -B scripts/standards.py target/iati-sources --fetch
target/iati-tools/bin/python -B scripts/rules.py target/iati-sources --fetch
```

Once the inputs are cached, omit `--fetch` to verify offline. A separate cache directory gives a clean reconstruction. The second command that uses `--fetch` runs the [IATI JS validator](https://github.com/IATI/js-validator-api/tree/9eb481d4d56e3196f1845e562941b91ffe9b2f67) in a temporary directory. [The helper](../scripts/validator_sources.py) checks the upstream archive, the IATI XPath revision and the locked npm integrity hashes. It fetches only the modules needed by the local rules function. No lifecycle script, service, credentials or registry database are needed. Node 22.20.0 was tested. An alternate executable path can follow the cache argument.

[Source pins](sources.json) give exact revisions and SHA-256 values for all consumed XSDs, mappings, standard rules and codelist XML. They come from the [schemas](https://github.com/IATI/IATI-Schemas), [embedded codelists](https://github.com/IATI/IATI-Codelists), [non-embedded codelists](https://github.com/IATI/IATI-Codelists-NonEmbedded) and [rulesets](https://github.com/IATI/IATI-Rulesets). The local directory suffix `master` identifies the shared non-embedded repository. Downloads use its fixed commit.

- [The generator](../scripts/standards.py) rebuilds in a scratch directory and compares the bytes with this checkout. [An independent path traversal](../crates/iati-schema/tools/audit_paths.py) checks names, types, cardinality and extension slots. [Downstream tests](../scripts/accessors.py) call typed accessors in both the local and extracted packages.
- [The codelist audit](../scripts/audit_codelists.py) compares source XML with the [reference inventory](inventory.json), all rows, available language strings, categories, attributes, mapping paths and conditions. Core files use their version's codelist XSD. Shared files use the 2.03 codelist XSD. Sixteen shared lists have newer metadata unsupported by the 2.01 format.
- [The rules comparison](../scripts/rules.py) checks the set of failed standard rule IDs on every structurally eligible upstream test publication, the two example files and nine controls per release. The two 18,000-activity inputs are split into checked batches of 100 for record-local rules. Registry existence checks and message multiplicity are outside the comparison.

To check for changes to the public [2.01](https://reference.iatistandard.org/en/iati-standard/201/codelists/), [2.02](https://reference.iatistandard.org/en/iati-standard/202/codelists/) and [2.03](https://reference.iatistandard.org/en/iati-standard/203/codelists/) indexes, save their HTML as `index201.html`, `index202.html` and `index203.html` in the cache and rerun the audit. This optional live check is separate from pinned generation.

```sh
for version in 201 202 203; do
  curl -fsSL "https://reference.iatistandard.org/en/iati-standard/$version/codelists/" -o "target/iati-sources/index$version.html"
done
target/iati-tools/bin/python -B scripts/audit_codelists.py target/iati-sources
```

## Updating a snapshot

Review source changes, provenance and redistribution terms first. Update the revision and exact input hashes in `sources.json`. For schema revisions also update the schema package's lock and generation pins. Check newly added or removed names against the public indexes. Use a fresh cache and run `scripts/standards.py target/new-sources --fetch --write` with the Python environment above. This explicitly writes generated artifacts. Review removed tables separately, since the updater does not delete old files. Review diffs in the inventories, version membership, interpretation of new conditions, rule evaluator and all language metadata. Rerun both commands without the write switch and run the full Rust gate before accepting new data. Hash mismatches, unexpected names and unreviewed generated changes fail verification.

## Data boundaries

The historical [Vocabulary entry](https://reference.iatistandard.org/en/iati-standard/203/codelists/vocabulary/) records the split into sector and policy-marker vocabularies. It has no separate 2.x code table. Each version selects its own core lists and attribute mappings. Shared non-core and replicated data reflect one pinned cross-version snapshot. Activation and withdrawal dates, where supplied, are evidence of code history. A missing date leaves earlier membership uncertain. Reconstructing a publication-date catalogue requires a dated source from the maintaining authority.

[The codelist matrix](../crates/iati-codelists/COVERAGE.md) contains all official mapping conditions. Additional resolver rules and the use of external providers are described in [coverage](../docs/coverage.md). A vocabulary selector may identify another authority without distributing its classification. For example sector vocabulary 9 designates SDG indicators, while 7 and 8 have bundled goal and target tables. A caller can supply an edition-specific `ExternalVocabulary` and indicate which contexts are complete. Preserve the code, authority, edition, URI and unresolved state in downstream data.

IATI-derived data are attributed to Development Initiatives on behalf of the IATI Secretariat under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The [IATI licence guidance](https://github.com/IATI/IATI-Guidance/blob/main/en/license.rst) excludes externally sourced descriptions. The snapshot omits replicated descriptions. Consult the linked authorities for those texts, licences and updates. The upstream JS implementation is used only as a separate test oracle.

## Verify the official report contract

The [report input lock](validator-sources.json) pins 18 files from seven IATI repositories. They cover the published operation definition, handler and database projection, JavaScript validation logic, illustrative public responses, the three Solr schemas and the Bulk service's timestamp-excluding digest. Run the [source audit](../scripts/validator_audit.py) with an independent directory.

```sh
python3 -B scripts/validator_audit.py target/validator-sources --fetch
python3 -B scripts/validator_audit.py target/validator-sources
python3 -B scripts/validator_viewer.py
```

The first command downloads missing public files by commit. It verifies each digest before writing. The next commands work offline after caching dependencies. The gateway template contains a placeholder with contradictory validity flags. Treat it as a negative control. Live checks use only existing-report GETs and are documented in [the verification record](../docs/verification-validator.md). A schema or codelist release and the versions deployed by the hosted service may differ.

Generated code points to [third-party notices](../docs/legal/THIRD-PARTY-NOTICES.md), including the Rulesets MIT grant. Review the 22 replicated lists, currency tokens and classification sources individually before distribution. The input pins identify bytes and do not establish permission. Financial scenarios are generated offline by [the fixture generator](../scripts/financial_fixtures.py). Keep privately obtained source data outside the public tree.
