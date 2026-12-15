# Contributing to IATI Crates

A good first contribution can be a smaller failing example, clearer instructions for loading an IATI file or a regression test for one surprising total. Open a [bug report](https://github.com/codywallace/iati-crates/issues/new?template=bug.yml) or [describe a workflow](https://github.com/codywallace/iati-crates/issues/new?template=feature.yml). Follow [the security policy](SECURITY.md) for anything sensitive.

## Run your first example

Fork the project on GitHub, clone your fork and create a topic branch from current `main`. Use [rustup](https://rustup.rs/), Git and Python 3.12 or newer. Work from the repository root. The examples below use Bash. On Windows, use WSL or an equivalent Bash environment.

```sh
rustup toolchain install stable --profile minimal --component clippy,rustfmt
rustup toolchain install 1.95.0 --profile minimal --component clippy,rustfmt
python3 --version
cargo fetch --locked
cargo run --locked -p iati-crates --example totals -- crates/iati-crates/tests/data/wwf.xml
```

The fixture contains three disbursements. Check that CNY 350,070 and GBP 800 stay separate. A fresh build may download compiler components and dependencies. Routine development needs no IATI key, registry token, database or archive mirror.

## Decide where the change belongs

Use the [crate guide](../README.md#choose-a-crate) to pick the smallest relevant package. Start with a failing test or a reproducible input and expected result. Explain the intended behaviour first for changes to public APIs, money, data selection, licensing or minimum Rust.

| If you change | Include evidence for |
| --- | --- |
| A parser or source adapter | A valid record, the failure boundary, completion at end of file and any changed resource limits. Keep per-record recovery separate from strict parsing. |
| Money or exchange rates | Expected signed totals by currency and transaction type, missing data, rate dates and rounding. Compute an independent expected result. |
| Validation or filtering | A mixed publication, missing evidence, repeated identifiers and counts before and after the policy. Keep the default path free of Validator calls. |
| Tables or exports | Row identity, amounts before and after joining repeated fields, and a repeat load. Use an isolated database. |
| Schemas, vocabularies or fixtures | Public source, version, redistribution terms and checksums. Use the [standards instructions](../standards/README.md). |
| A public interface | A working example, feature and dependency impact, and [migration notes](../docs/migration.md) where callers need to act. |

Prefer a small synthetic fixture over a service response. Preserve original signed amounts. Never attach a private publication or a raw API transcript.

## Check your work

| Command | When to use it |
| --- | --- |
| `cargo test --locked -p iati-transform` | Iterate on one crate. Substitute the package you changed. |
| `bash scripts/dev.sh fmt` | Apply rustfmt. Review all edits before staging. |
| `bash scripts/dev.sh repo` | Check repository metadata, generated README sections, source links, governance and environment-file hygiene. |
| `bash scripts/dev.sh quick` | Check formatting, deny Clippy warnings across all features and targets, then run default workspace tests. |
| `bash scripts/dev.sh nextest` | Optionally run all-feature tests with [cargo-nextest](https://nexte.st/docs/installation/pre-built-binaries/) and run Cargo doctests separately. |
| `bash scripts/dev.sh full` | Run repository checks, the [workspace suite](../scripts/check.sh), [independent README consumers](../scripts/readme_check.py), [offline examples](../scripts/examples.sh) and [independent USD calculations](../scripts/references.py). |

Before requesting review, run the full check. CI runs it on stable and the minimum Rust toolchain. Reproduce either job with `RUSTUP_TOOLCHAIN=stable bash scripts/dev.sh full` or `RUSTUP_TOOLCHAIN=1.95.0 bash scripts/dev.sh full`. Keep the locked dependency graph and feature combinations intact. Run `python3 -B scripts/workspace.py render` after changing version metadata or verified publication status. Check the resulting diff.

If a prerequisite is unavailable, open a draft and describe exactly what remains unverified. The [verification guide](../docs/verification-validator.md#reproduction) separates the large, live and integration checks. A normal PR has no reason to send XML or fetch credentials.

### Reproducing CI

Use a local C compiler and linker, a writable temporary directory and loopback sockets for the test servers. Cargo uses the workspace lockfile. The first full check may also fetch dependencies for disposable downstream applications, including `quick-xml` encoding support. After warming the cache, repeat with `CARGO_NET_OFFLINE=true`. Full checks build a fresh set of packages, so allow space for a second build. `bash scripts/dev.sh repo` is the fast metadata, documentation and policy check. Run `bash scripts/examples.sh` for the eight offline examples after fetching the workspace dependencies.

For workflow changes, run [actionlint](https://github.com/rhysd/actionlint) and [ShellCheck](https://www.shellcheck.net/). The separate evidence job uses Python 3.12 with the packages pinned in [CI](workflows/ci.yml) and Node 22.20.0. The following commands use public checksummed inputs on their first run. Omit `--fetch` to replay them offline.

```sh
actionlint
shellcheck scripts/*.sh
python3 -B scripts/check_config.py target/github-schemas --fetch
python3 -B scripts/standards.py target/iati-sources --fetch
python3 -B scripts/rules.py target/iati-sources --fetch
python3 -B scripts/validator_audit.py target/validator-sources --fetch
cargo test --locked --release -p iati-xml --test stream -- --ignored
python3 -B scripts/memory.py
python3 -B scripts/validation_memory.py
```

See [standards and fixtures](../standards/README.md) for the source audit. Use an isolated environment without secrets when reviewing contributions. Live or production systems are unnecessary for this workflow.

## AI-assisted contributions are welcome

Codex, Claude and other coding assistants are welcome. Keep sensitive inputs out of prompts. You own the change and should be able to explain each line you submit. Before asking for review, do the following.

1. Check generated claims against the actual public API, the relevant IATI source or an independent calculation. Reproduce the original problem or demonstrate the requested behaviour.
2. Inspect every changed file, including new files, lockfile edits, fixtures, generated tables and workflow permissions. Remove unrelated rewrites, fabricated references and unnecessary dependencies. Check new dependency licenses, provenance and feature cost. Update examples and documentation for affected users.
3. Exercise the affected code and run the checks above. Review failures yourself. Preserve existing assertions and report any checks you could not run.
4. Briefly describe material AI assistance and your verification in the PR. Omit chat transcripts, private prompts and sensitive data.

For example, “An assistant drafted the missing-rate test. I checked the dated observations by hand, reproduced the failure and ran both toolchains.” See [AGENTS.md](../AGENTS.md) for instructions for coding assistants.

## Submit a pull request

Keep each change focused. Fill in the [PR template](PULL_REQUEST_TEMPLATE.md), explain what a developer will notice and link the issue when relevant. Use normal branch updates and resolve discussions. Significant new commits need fresh review. [Cody Wallace](https://github.com/codywallace) is the chief maintainer and reviews contributions to `main`. Merge and release decisions follow the [maintainer guide](../docs/maintainers.md).

Keep third-party attribution with the data or code it covers. Read the [public and proprietary licensing guide](../docs/legal/LICENSING.md) before contributing.

## Contribution rights and assistance

Read [AGENTS.md](../AGENTS.md) when using an assistant. Claude Code also reads [CLAUDE.md](../CLAUDE.md). Review every submitted file, check an independent example and describe material assistance and verification in your PR. Omit prompts, secrets and private inputs. You remain responsible for what you submit.

For new outside code, examples, tests or documentation, contact [@codywallace](https://github.com/codywallace) privately before submitting. You retain your copyright. [CLA 1.0](../docs/legal/CLA.md) gives Cody Wallace personally nonexclusive rights to sublicense covered work under AGPL-3.0-only and under separate, potentially paid proprietary agreements. Both parties sign privately. Coverage begins at the second signature in UTC. Already submitted work needs an express countersigned schedule. All relevant authors and rights holders need authority, including for employer or client work. No signature is needed to use, fork, discuss or report bugs.

Review the [FAQ](../docs/legal/CLA-FAQ.md). A PR, checkbox or CI status cannot supply consent. Identify coauthors and third-party sources, retain notices, and withhold disputed work. Never post personal evidence in Git, CI or discussions. Cody verifies coverage privately against each proposed revision before acceptance.
