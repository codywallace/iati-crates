# Maintaining IATI Crates

[Cody Wallace](https://github.com/codywallace) is the repository owner and chief maintainer. Contributors propose changes through pull requests. Cody reviews contributions and approves releases. Publishing a crate and merging a PR are separate decisions. See the [release checklist](releasing.md).

## Review a contribution

1. Read the change from the perspective of a downstream user. Look at the input and expected output, default features, type compatibility, memory limits and any change to financial or validation policy.
2. Verify the evidence in the [PR template](../.github/PULL_REQUEST_TEMPLATE.md). Reproduce consequential calculations independently. Ask for a smaller example if you cannot explain the result. The same standard applies to AI-assisted and human-written changes.
3. Inspect changes to actions, scripts, generated data, dependencies, licenses and the ownership file. Run unfamiliar code in an isolated environment without personal credentials or a live database. Never expose secrets to a fork.
4. Require a green **IATI required** check on an up-to-date revision. Resolve all threads. Approve the final diff on contributed PRs. For your own PR, follow the owner workflow below. New substantive commits invalidate the previous approval. Prefer a focused squash merge for a single change.
5. Check the build on `main` after merging. Revert a regression through another PR. Preserve published history.

## Enforce the policy in GitHub

The [ownership file](../.github/CODEOWNERS) requests review from `@codywallace` for every path, including itself. **Checking in JSON does not enable protections.** The four files below are proposed repository rulesets. They specify active enforcement when applied. Keep the checks and review settings separate so a review exception can never lift the ban on rewriting history.

| Repository ruleset | Effect once enabled | Exception |
| --- | --- | --- |
| [01 · main integrity](../.github/rulesets/01-main.json) | Block deletion and force pushes to `main`. Require a PR, resolved threads, the current base and the GitHub Actions check `IATI required`. | None |
| [02 · maintainer review](../.github/rulesets/02-review.json) | Require one approving review including code-owner approval and dismiss stale approvals. | Only Cody can use the PR-only review exception. |
| [03 · tag integrity](../.github/rulesets/03-tag-integrity.json) | Protect release tags matching `iati-*-v*` or `v*` against changes and deletion. | None |
| [04 · tag creation](../.github/rulesets/04-tag-creation.json) | Limit creation of matching release tags to Cody. | Only Cody can create them. |

### Merge your own PR as the owner

GitHub prevents authors from approving their own PRs, including repository owners. The acceptance test for the proposed rules is that Cody can merge his own PR without a second reviewer. Live verification is pending.

1. Open a PR to `main` as `@codywallace`. Review the final diff, update the branch if necessary, resolve conversations and wait for `IATI required` to pass.
2. Use the PR-only bypass for **IATI maintainer review** when merging. The PR records the merge without a self-approval. The separate **IATI main integrity** ruleset still applies.
3. On a contributor's PR, give a normal code-owner approval. GitHub grants the exception to the person merging, so it can technically be used on another author's PR. Reserve it for your own.

If GitHub still requires another reviewer, check overlapping rulesets and classic branch protection first. A second review requirement can block the owner even when the intended exception is present. Keep all approval requirements in the review ruleset. Never give the owner a blanket bypass on main integrity.

The exception follows Cody's account. Review account identity, CODEOWNERS and the release tag rules if the repository changes hands.

### What is active today?

The [public main branch](https://api.github.com/repos/codywallace/iati-crates/branches/main) reported `protected: false` on 14 December 2026 at `e6b4dce990fd`. The [effective branch rules](https://api.github.com/repos/codywallace/iati-crates/rules/branches/main) and [public rulesets including inherited rules](https://api.github.com/repos/codywallace/iati-crates/rulesets?includes_parents=true) returned empty lists. The public workflow exists but has no reported run on `main`. No proposed protection or owner exception was verified live. The administrative classic protection endpoint required authentication. Inspect classic settings from an owner account before activation.

### Activate in a controlled order

Only the repository owner should perform this one-time setup after reviewing the live settings. The JSON is specific to `codywallace/iati-crates`. Do not apply these IDs to a fork.

1. Inspect existing protections, rulesets and any inherited requirements. Keep an export of existing settings. Enable private vulnerability reporting and available secret scanning and push protection. Set default Actions permissions to read-only. Disable automatic approval by Actions. Keep secrets and write tokens unavailable to fork PRs.
2. Get the workflow and CODEOWNERS onto the base branch through review. Confirm the ownership file has no syntax warnings and Cody has write access. Run CI successfully, then verify the exact check name and GitHub Actions app on a real PR. A required check that has never run can block every merge.
3. In **Settings → Rules → Rulesets**, compare each proposal with the existing rules. Import or recreate the settings, reviewing the target, actors, check source and effective policy before enabling them. These are [REST request bodies](https://docs.github.com/en/rest/repos/rules#create-a-repository-ruleset). The UI may use a different import format. Preserve stronger protections. Never add a general administrator bypass.
4. Apply main integrity first, then review. Apply tag integrity before tag creation. Confirm `@codywallace` resolves to GitHub user ID `115330226` and the check source to GitHub Actions app ID `15368`. Confirm that only Cody has the review exception before enabling the review rule. If GitHub cannot represent that exception, leave the new review rule pending and retain the main integrity rule. Do not expand the bypass to a role.
5. Verify the effective rules on an owner PR and a contributor PR. Pending or failed CI must block both. After successful CI and resolved conversations, Cody must be able to merge his own PR without another reviewer. Contributors still need his approval. Confirm that stale approvals are dismissed. Test destructive rejection scenarios only in a disposable repository. Inspect rule history after activation and after any transfer or rename.

For a read-only inspection with GitHub CLI, run these commands from a trusted shell.

```sh
repo=codywallace/iati-crates
gh api "repos/$repo" --jq '{default_branch,owner:.owner.login}'
gh api users/codywallace --jq .id
gh api apps/github-actions --jq .id
gh api "repos/$repo/branches/main/protection"
gh api "repos/$repo/codeowners/errors" --jq '.errors'
gh api --paginate "repos/$repo/rulesets?includes_parents=true" --jq '.[] | [.id,.name,.target,.enforcement]'
gh api "repos/$repo/rules/branches/main" --jq '.[].type'
gh api "repos/$repo/commits/main/check-runs" --jq '.check_runs[] | [.name,.app.id,.conclusion]'
```

Inspect each returned ruleset by ID with an authorised maintainer account. Limited read access can hide bypass actors. An empty result is insufficient evidence of protection. If a required check moves, introduce its replacement first, wait for success and update the rule before retiring the old name.

### Owner acceptance checklist

Use the sequence above. Record the effective rule IDs, check-run links, PR numbers, base and head commits and the observed merge state.

- [ ] Confirm account identity, write access, base-branch CODEOWNERS parsing and a single matching owner for a normal source file, a workflow and CODEOWNERS itself. Check all inherited rules and classic protections. Remove conflicting approval requirements through a separately reviewed settings change.
- [ ] Confirm one successful `IATI required` from GitHub Actions on the actual PR revision, including both matrix entries and the evidence job. Select that app as the required check source. Confirm no duplicate names, path filters or alternate workflows can supply the check.
- [ ] After enabling 01 and 02, confirm an out-of-date branch, failed or pending CI and unresolved threads each block **both** actors. Confirm the owner cannot bypass these conditions.
- [ ] On an up-to-date owner PR, pass all checks, resolve every conversation and verify the only remaining exception is the PR-only review bypass for `@codywallace`. Confirm a normal owner-authored change merges through that exception with no second approval. Retain the bypass event as evidence.
- [ ] On an external PR, check that an unrelated approval alone cannot unblock it. Approve as Cody, push a substantive test change to the topic branch through the contributor, verify dismissal and require fresh approval. Merge without bypass.
- [ ] Confirm 03 and 04 target the intended releases, including the five historical per-crate tags. Only the owner may create a matching tag. Nobody, including the owner, may rewrite or delete one. Inspect rule settings in production. Test actual rejected pushes, forced updates, deletions and tag creation only on a separate disposable repository.
- [ ] Verify private reporting, fork token isolation, Actions defaults, Dependabot access and notification routing. Recheck the effective settings after repository transfers and before releases.

The [local policy tests](../scripts/test_workspace.py) reject overlapping rules and unsafe exception changes. They inspect proposals only. GitHub determines the real merge and push decisions. An app-bound check identifies GitHub Actions. Other workflow files can also run under that app. Review workflow diffs and check provenance on every PR.

## CI and dependency maintenance

The [workflow](../.github/workflows/ci.yml) runs on PRs to `main`, updates to `main`, merge groups and manual dispatch. Each compiler runs the same [workspace suite](../scripts/check.sh). Both compilers run the offline examples and doctests. Stable also exercises dependency order and nextest. A separate blocking job checks repository schemas, workflow and shell lint, pinned standards, Validator fixtures and memory behaviour. The final job requires explicit success from both upstream jobs. A skipped, failed or cancelled dependency cannot satisfy it. Keep its name unique. Avoid path filters that can strand a required check.

Use [Dependabot](../.github/dependabot.yml) to propose Cargo and GitHub Actions updates. Inspect the upstream action release against its full commit SHA. For nextest, update the asset version and published SHA-256 together. Run [actionlint](https://github.com/rhysd/actionlint), [ShellCheck](https://www.shellcheck.net/) and both compiler jobs before merging workflow changes. Keep live APIs, database access and releases outside routine CI.

## Reference

[Code owners](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners) · [PR approvals](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/reviewing-changes-in-pull-requests/approving-a-pull-request-with-required-reviews) · [Ruleset controls](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets) · [Secure Actions usage](https://docs.github.com/en/actions/reference/security/secure-use)

## Owner checklist before hosted activation

1. Verify that GitHub discovers the [contribution guide](../.github/CONTRIBUTING.md) and [security policy](../.github/SECURITY.md). Compare [the notices](legal/THIRD-PARTY-NOTICES.md) with each package. The owner approved the [licensing policy](legal/LICENSING.md) and [CLA 1.0](legal/CLA.md). Check the exact proposed files, reachable history, attribution, source availability and specific grants. Use [manual verification](assurance.md) before accepting outside work. Retain independent evidence for owner work. Never store signatures or contact details in Git.
2. Maintain a separate, protected verifier, its registration, approved workflow and policy pins. Test the [deployment contract](assurance.md) with synthetic records in a non-production environment. Establish real App and installation IDs, permission boundaries, webhook replay protection, recovery, expiry and reconciliation. Verify fork and merge-group support on the actual plan. No PR-controlled code in the privileged environment.
3. Bootstrap and inspect exact, fresh results for both compiler jobs, evidence and `IATI required` from Actions. Require successful independently sourced CI, rights and review checks in 01 only after all services are deployed. Replace null IDs privately with verified sources. Never import the disabled companion file. Confirm strict current base, all threads resolved, zero approvals in 01, no bypass, no direct push, update by force or deletion.
4. Verify 02 separately with one code-owner approval, stale dismissal and only the individual owner’s PR-only bypass. Check overlapping protections. Prove a sole-owner green PR can merge without another reviewer. Test red and skipped jobs, stale checks, forged names, removed grants, an outside PR without then with current owner approval, and outside work on an owner branch. Recheck after a new commit or rebase. Verify both tag rules independently without altering existing tags.
5. Read back effective rules, expected integration IDs, check links and the exact tested SHAs. Archive evidence privately. Repeat before every release and after changes. If any control is absent, treat it as pending and pause integration.

## Roll out the upstream monitor

Follow [the monitor runbook](upstream-watch.md) after separate approval. Review both workflow pins and run the read-only dispatch from main first. Require the exact repository, reviewed workflow SHA and owner principal for writes. Leave `IATI_UPSTREAM_PROPOSALS` unset until Cody approves scheduled and manual proposals and confirms the Actions permission for creating PRs. Test a single baseline PR, approval to start workflows if requested, full mandatory checks, an explicit current owner review, no extra paths, a repeat without another request, an upstream change and a reversion. Inspect the actor recorded for scheduled runs at 11:17 UTC. Do not give the bot any review exception. Record run URLs and commit IDs privately. Disable the workflow if scope or provenance fails.
