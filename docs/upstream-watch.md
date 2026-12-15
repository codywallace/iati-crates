# Reviewing upstream IATI changes

After rollout, the [IATI upstream review workflow](../.github/workflows/iati-upstream.yml) checks the public IATI repositories daily at 11:17 UTC and on demand. **Inspection is read-only by default.** The write job is skipped unless Cody explicitly enables proposals. The bot then requests review from [@codywallace](https://github.com/codywallace). It never approves or merges changes. Hosted operation and the first inventory are pending.

The only file the bot proposes is `standards/upstream-watch.json`. This inventory records what a maintainer has seen. Its contents are independent of the schemas, codelists and validator rules used to build each crate. Accepting an inventory PR leaves existing releases, pins, reports and financial calculations unchanged.

## Coverage

| Upstream repository | Branches | What triggers a review |
| --- | --- | --- |
| [IATI-Schemas](https://github.com/IATI/IATI-Schemas) | Versioned | XSDs, including activities, organisations, common types and included schemas |
| [IATI-Codelists](https://github.com/IATI/IATI-Codelists) | Versioned | XML lists, mappings and XSDs |
| [IATI-Codelists-NonEmbedded](https://github.com/IATI/IATI-Codelists-NonEmbedded) | `master` | External XML lists and XSDs |
| [IATI-Rulesets](https://github.com/IATI/IATI-Rulesets) | Versioned | JSON under `rulesets/` and the two root JSON schemas |
| [IATI-Validator-Codelists](https://github.com/IATI/IATI-Validator-Codelists) | Versioned | XML mappings, JSON rules, codelist submodule pointer and selected generation scripts |
| [validator-rule-tracker](https://github.com/IATI/validator-rule-tracker) | `main` | Tracker CSVs, message generators, JSON and build workflow |
| [js-validator-api](https://github.com/IATI/js-validator-api) | `develop`, plus `main` or `master` if present | Validator services, advisory definitions, schemas, configuration and selected program and dependency files |

Additional watches follow all paths in [the service lock](../standards/validator-sources.json) for `validator-web`, `apim-iati-gateway`, `validator-services`, `datastore-solr-configs`, `bulk-data-service` and `datastore-services` on `develop`. These include test reports, the gateway contract, report queries, Solr schemas and data converters. The scanner also watches Validator service logic and the [XPath implementation](https://github.com/IATI/xpath) on `master` used by the private rules oracle. Toolchain and npm transitive dependencies need separate review. The scan summary compares the selected commits with the repository locks and calls out missing pinned paths. Scanner changes require a new policy review.

Versioned sources require `version-2.01`, `version-2.02` and `version-2.03`. The scanner also discovers newer branches matching the same numeric naming convention. A new branch creates a review item. Supporting a new version in the crates requires a separate decision. The exact filters are in `wanted()` and `valid_ref()` in [the scanner](../scripts/iati_upstream.py).

For each branch, the scanner resolves an immutable commit, checks its tree and records matching paths and Git object IDs. It compares added, changed and removed entries. Changes outside the selected paths leave the recorded commit unchanged. The pinned Datastore service README is itself an input. Compare links may include unrelated changes. Use the inventory diff to identify the relevant files.

This is a daily snapshot. A change introduced and reverted between scans can go unseen. Private pipelines, alternate branch names, changes outside the filters and production-only changes are outside its coverage. A changed tracker row or JavaScript file is evidence to investigate. Only evidence from the hosted service can establish what it actually returned for a particular document. Keep full report identities and original validation dates.

## Preview and first run

1. Check the watch list against the package generators, version locks and validator sources. Account for any private or untracked inputs separately. Test the offline suite on Python 3.11 or newer. Its Python code uses only the standard library.
2. From the root of a trusted project checkout, run the commands below. The preview uses Git over HTTPS to read public heads and shallow commits and trees in an isolated temporary bare repository. It disables credential helpers, checkout, hooks, tags and user configuration. Use a current Git with partial clone support. Hosted inspection uses REST with the built-in read token.
3. After authorized rollout on the default branch `main`, select **Actions → IATI upstream review → Run workflow**. Leave **Open or refresh the owner review PR** unchecked. Confirm that the summary shows all expected inputs. The preview has no write job.
4. Verify that the repository permits PR creation by GitHub Actions under **Settings → Actions → General → Workflow permissions**. The setting is named **Allow GitHub Actions to create and approve pull requests**. Review the consequences for other workflows first. This monitor never submits approval reviews. Keep required CI, ownership review and protection rules in force. No personal token is required.
5. When ready for **both daily and manual proposals**, Cody can select **Settings → Secrets and variables → Actions → Variables → New repository variable**. Set `IATI_UPSTREAM_PROPOSALS` to `1`. This non-secret switch permits the guarded write job to start. A missing or different value keeps inspection read-only, even when a manual run requests a PR. Manual proposals also require checking **Open or refresh the owner review PR**. The first proposal contains the complete inventory. Reconcile every source with the active project locks and record any differences before accepting it.
6. Verify the PR author, head, base, single changed path and review request. Confirm the usual independent checks run on the exact proposed head. For workflows started by a token-created PR, GitHub can require **Approve workflows to run**. This starts CI and is distinct from approving the PR. Keep the required `IATI required` check. Do not grant the bot a bypass.
7. Repeat the scan to verify that no redundant PR or commit appears. After accepting the baseline, run another preview. It should show no differences unless an input has changed. Record the run, PR, CI and review URLs in the deployment evidence.

```sh
python3 -B scripts/test_iati_upstream.py
env -u GH_TOKEN python3 -I -B scripts/iati_upstream.py inspect
```

## Subsequent reviews

- The scanner opens one combined PR per reviewed baseline and refreshes it with new changes. The title is **Review IATI upstream inputs**. The body summarizes added, changed and removed paths by source with links to upstream evidence.
- Review every new head. The bot requests Cody’s review when necessary. It avoids duplicate pending requests and respects a completed review of the same head. Closing a proposal without merging suppresses an identical proposal. If all pending changes revert to baseline, the bot closes its obsolete PR. A later recurrence is eligible for review.
- Keep the bot branch for generated inventory only. Use separate branches for edits and adoption. The job checks the branch tip, authorship, generation marker and diff, and refuses to replace unexpected work. It never force-pushes. A newer main revision can require a fresh base commit and review even with the same pending inventory. If checks fail, inspect the branch and preserve human work before retrying.
- For each upstream change, identify the affected versions, element paths, lists, codes, severity, applicability and licence terms. Inspect the source even if row counts stay constant. For tracker CSVs, account for duplicate IDs, row multiplicity and path differences. Review any new organisation budget or expenditure paths against the financial fixtures.
- Record the decision to adopt, defer or decline. If adopting, update project pins and generated assets in a separate reviewed change. Verify hashes, licences, positive and negative fixtures, version and feature isolation, monetary outputs and downstream consumers. Preserve historical reports and explain any new decisions produced by refreshed evidence.

## Operational controls

The read-only job checks out the triggering project commit with persisted credentials disabled. It reads upstream metadata through GitHub REST. It never executes upstream code, builds upstream packages, calls the hosted Validator or submits XML. The PR job validates the bounded snapshot again. It uses the repository token with `contents: write` and `pull-requests: write` for the allowed operations. Those GitHub permissions are broader than the script’s write paths. Protect the workflow and its scripts through independent review.

Both jobs check the repository name, numeric ID and `main` ref. Writes also require Cody’s actor ID, triggering login, the exact workflow ref and matching source SHA. Ensure Cody is the actor for scheduled runs and any rerun. A different principal cannot propose a PR through this workflow. Verify the signed Actions bot identity reported by GitHub on both generated commits and PRs. A missing verified bot signature stops automation. Inspect any leftover branch privately before retrying. It has no pull-request trigger and no release permissions beyond the repository contents scope required for creating the branch. It does not write main, create tags, publish crates or change rulesets. Its branch name starts with `automation/iati-upstream-` and ends in a digest of the reviewed inventory. A newer baseline gets a different branch after a merge.

Missing required branches, malformed data, incomplete trees, excessive response sizes, rate limits or network failures stop the scan. The last reviewed inventory remains on main. A failure during PR creation may leave a generated branch or an outstanding reviewer request. Inspect the run summary and rerun after resolving the cause. Missing permissions are a deployment issue. Never substitute personal credentials or weaken checks to make the job pass.

To pause proposals while keeping inspection active, delete `IATI_UPSTREAM_PROPOSALS` or set it to `0`. Cancel any queued or running proposals separately. The monitor checks the switch before starting the privileged job and again before processing a proposal in the script.

Scheduled runs can be delayed. GitHub can disable schedules in public repositories after 60 days of inactivity. Check the most recent successful run during maintenance and before releases. If IATI announces a change, run the manual preview immediately. Disable the workflow in Actions to pause future runs without changing the reviewed inventory.

## Private message comparison

Keep snapshots outside source control and CI artifacts. Choose a new destination and an immutable commit from the review. Only `--capture` downloads a public source archive. It retains the original archive, available notices and README, three raw CSVs and a parser-versioned receipt with hashes and UTC retrieval time. Do not infer redistribution permission from repository visibility. Pin the receipt separately.

```sh
python3 -B scripts/test_compare_tracker.py
python3 -I -B scripts/compare_tracker.py --capture "$COMMIT" "$NEW"
python3 -I -B scripts/compare_tracker.py "$OLD" "$NEW"
```

Use the first complete capture as a baseline when there is no prior review. Comparison accepts raw local folders too. Exit 0 means identical evidence without unresolved row identities. Exit 1 requests review, including byte-only changes. Exit 2 indicates an input failure. Keep the prior reviewed snapshot on every failure. Treat all output as untrusted and private.

Compare family, literal version and ID, then complete row multiplicities. The parser trims heading spaces and tabs only. Embedded whitespace, paths, repeated IDs, route conditions, subtype and data values survive. Do not resolve `9.129.1` by ID alone. In 2.03 it occurs for both a sector and a transaction aid type. Preserve `all` and `N/A` literally.

Independently inspect the rule operators, predicates and code sets. Use [pinned inputs and differential checks](../standards/README.md) and compare `rule_mapping.xml` and `codelist_rules.json`, including conditional branches. Exercise both accepted and rejected XML before adoption. Local code cannot establish live deployment, publisher and registry state or equivalence with all application and third-party validation. See [current observations](verification-owner.md) and [report preservation](validation.md#changing-catalogues-and-evidence).

## GitHub references

- [Scheduled workflows and the default branch](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)
- [Repository workflow permissions](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository)
- [Workflow runs triggered by GitHub Actions](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow#triggering-a-workflow-from-a-workflow)
