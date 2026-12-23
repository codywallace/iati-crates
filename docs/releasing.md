# Releasing the Rust packages

Use one version for a coordinated release and retain the existing per-package tag format. Twelve packages are released together: the eleven libraries and `iati-cli`, which installs the `iati` command. For example, a release of `iati-types` at version `0.2.0` would have tag `iati-types-v0.2.0`. A release of the facade would use `iati-crates-v0.2.0`. Multiple package tags may identify the same commit. Keep every existing tag and registry version immutable.

**Routine CI stops after verification.** A passing build, a merged PR or an available token is never authorisation to publish. Only the chief maintainer approves the exact packages, versions, source commit, tag names and release notes for distribution.

See the [0.2.0 readiness matrix](release-readiness.md) and [owner activation checklist](maintainers.md#owner-acceptance-checklist). The candidate archives are developer builds. Their VCS records are dirty and must be replaced for an approved release.

## Prepare a release PR

1. Review public APIs, defaults, feature and type compatibility, migration risks and the oldest compiler. Apply [Cargo compatibility guidance](https://doc.rust-lang.org/cargo/reference/semver.html). Check the version of every sibling dependency as well as the package version, including optional and renamed dependencies.
2. Verify the description, license files, repository URL, docs.rs settings, keywords, categories and examples of each package. Put user-visible changes and the recalculation warning in the [changelog](../CHANGELOG.md). Check package READMEs as rendered independently on crates.io.
3. Retain the pinned data provenance, redistribution terms and downstream consumer evidence. Neither a downloaded archive nor a successful validation report conveys permission to redistribute all data.
4. Run the checks below. Separate a registry name lookup, an offline package test and an authenticated publication in the release notes. A failure in any one cannot be cleared by a success in another.

```sh
python3 -B scripts/workspace.py check
python3 -B scripts/workspace.py plan
RUSTUP_TOOLCHAIN=1.95.0 bash scripts/dev.sh full
RUSTUP_TOOLCHAIN=stable bash scripts/dev.sh full
RUSTUP_TOOLCHAIN=stable bash scripts/dev.sh nextest
RUSTUP_TOOLCHAIN=stable python3 -B scripts/rehearse.py
```

The plan derives a conservative order from Cargo metadata, including optional and build dependencies. It uses the actual package name under an alias, requires coordinated sibling lower bounds, includes versioned development dependencies and rejects cycles. Cargo drops unversioned, path-only development edges. Inspect the normalized manifests before changing that assumption. A candidate order cannot prove that compatible sibling releases exist on the registry. The [package harness](../scripts/consumers.py) exercises extracted archives and local sibling patches during development.

### Rehearse with isolated consumers

Prime the public dependency cache with `cargo fetch --locked`. The [rehearsal](../scripts/rehearse.py) uses `cargo vendor --frozen` in a fresh temporary directory, then invokes `cargo package --frozen --allow-dirty -p NAME` once per member. It checks each archive before making it available in the temporary directory source. Each downstream client requests only exact candidate versions, verifies the resolved checksum and runs its README program offline. For `iati-cli` the client is the installed command: the rehearsal runs `cargo install --frozen` from the directory source and requires the documented first answer. No registry, tag or repository settings change. Keep the hashes from the same compiler and source tree. A different compiler may change the compressed bytes and dependent lockfile checksums.

Before release, replace development-only installation text with versioned examples for the intended release and verify them in the rehearsal. Keep the local checkout instructions intact for source users. Any change to a crate README, manifest, data file or source invalidates earlier candidate hashes.

## Inspect candidate bytes

With the fresh archives from the same run, pass their actual directory to the checker. For example, if the harness retained them under `target/package`, run the following.

```sh
python3 -B scripts/release_check.py archives target/package
```

It checks gzip integrity, normalized package metadata and dependencies, expected files, exact source bytes, README and license text, duplicate or private paths, host path leakage and several common credential patterns. It prints a SHA-256 for each file. It does not extract archives. It limits expanded input to 128 MiB and 50,000 files per package. The check is deliberately conservative and cannot prove the absence of secrets, source authenticity or legal permission to redistribute. Review the full file lists and compare the candidates against the approved clean revision. Discard stale archives.

## Check the public registry

This separate command makes rate-limited public GET requests to crates.io. It does not load dotenv, use an API token, write settings or upload files.

```sh
python3 -B scripts/release_check.py registry
```

It checks both hyphen and underscore spellings for first releases, the canonical repository, current sole maintainer and version collisions, including yanked versions. Update the reviewed ownership policy if governance changes. A 404 means that no listing was found. It cannot reserve a name, guarantee availability or establish the permissions of a credential. A network error leaves this check incomplete. Inspect unexpected owner changes independently. Also check remote tag names and the [effective tag protections](maintainers.md) before approving a release.

## Distribute only after explicit approval

Use a clean, reviewed commit with passing hosted CI. Use a trusted isolated environment and short-lived, least-privilege credentials. Prefer [crates.io Trusted Publishing](https://crates.io/docs/trusted-publishing) for future automation when configured for the relevant packages. Keep release authority out of PR workflows, build scripts and test jobs. Never source a project dotenv file or paste a token into a command, workflow, issue or transcript.

Follow the [Cargo publishing guide](https://doc.rust-lang.org/cargo/reference/publishing.html) in this order for each row of the matrix.

1. From the approved revision, confirm `git status --porcelain` is empty, `git rev-parse HEAD` matches the release record and the exact tag is absent locally and remotely. Verify branch and tag protections. Rerun the public ownership and version checks before the first upload. On a partial release, check remaining rows individually because the checker intentionally rejects any already occupied version.
2. Use the real crates.io source with no overrides or local patches. Wait until every preceding dependency resolves. Inspect `cargo package --locked --list -p NAME`, package afresh without `--allow-dirty`, inspect `.cargo_vcs_info.json` and compare the source digest, licenses, README and normalized metadata. Run `cargo publish --dry-run --locked -p NAME`. A dry run can fail until a new sibling is indexed. Stop on a mismatch. Never skip verification.
3. Only under separate release authority, have the owner publish that one package using `cargo publish --locked -p NAME`. Wait for index propagation. If interrupted, reconcile the registry before retrying. Never republish an occupied version.
4. Download the exact published archive. Compare its SHA-256 with the index checksum and the reviewed artifact. Check its clean VCS commit, install into an empty project by exact version, run the example and verify docs.rs and feature combinations. Investigate any discrepancy before tagging or continuing.
5. Only the owner creates and pushes the single annotated `NAME-vVERSION` tag at the verified commit. Confirm the remote tag resolves to that commit. Keep a receipt with the package, version, commit, registry checksum, tag and links to the successful production checks. Never move a release tag.
6. Publish approved notes per tag, with the covered packages, migration and recalculation guidance, supported compiler and standards, data terms, limitations and checksums. If a release fails halfway, report precisely which versions exist, preserve the successful tags and resume only after reviewing the remaining order. Use a new version for fixes.

Once the first release of a crate is confirmed, add its name to [the registry list](../.github/registry.toml). Run `python3 -B scripts/workspace.py refresh`, which reads the public registry once and records a dated total that counts the new package, and then `python3 -B scripts/workspace.py render`. The root table and package badges then link to live versions, docs and download counts. Review the generated diff and update development status and installation text in a follow-up PR. Download counters belong to individual packages. Adding them together would count transitive installations multiple times.

## Executables and wheels for the command

`iati-cli` is also distributed as executables for Linux, macOS and Windows and as Python wheels that carry them. The [Command workflow](../.github/workflows/cli.yml) builds and tests these files. It holds no registry or release credential, so publication stays with the owner.

1. When the release commit is on `main` and its checks have passed, the owner starts the workflow there with `gh workflow run cli.yml --ref main -f attest=true`. It builds five targets from that commit, checks how each program is linked, installs each archive and wheel on a second machine with no compiler on the path, and records build provenance for the files named in `SHA256SUMS`. The provenance job runs only for the owner's own request on `main`. A run builds the commit `main` held when it started, so keep `main` at the release commit until this run has finished. A run started after another merge would build that later commit, and the tags name this one. A job that never acquires a hosted runner is cancelled by the service. `gh run rerun RUN --failed` starts it again at the same commit and keeps the jobs that passed.
2. Download the `iati-release` artifact of that run into a new, empty directory. Run `python3 -B scripts/dist.py verify DIR --commit SHA`. It requires one archive and one wheel for each target, matching checksums, the reviewed licence texts, and programs built from that commit. Run `gh attestation verify FILE --repo codywallace/iati-crates` for each file.
3. Publish `iati-cli` and create its tag as described above. Then attach the verified files and `SHA256SUMS` to the release for `iati-cli-vVERSION`. Never replace an attached file. A fix needs a new version.
4. Download the public files and compare them with `SHA256SUMS` again. Start the workflow with `-f release=iati-cli-vVERSION` to time every install route on five platforms from the public addresses. [onboard.sh](../scripts/onboard.sh) runs the same routes on one machine. Describe a route in the README only after it has passed. The install commands in the root README and the [command guide](../crates/iati-cli/README.md#install) name the version in each address, so update them in the same follow-up PR as the registry list.

The executables carry checksums and build provenance and no vendor code signature. The wheels are attached to the release and are on no package index. Say both in the release notes.

## Future Trusted Publishing

[crates.io’s setup guide](https://crates.io/docs/trusted-publishing) requires a prior release. The eight proposed first releases need a separately authorised initial upload. For subsequent releases, consider linking each package to the exact GitHub repository, reviewed workflow filename and protected release environment. Pilot with one existing package. Confirm the owner can run the gate independently before enabling any additional reviewer requirement.

Use a separate manually dispatched workflow restricted to an approved main revision. Grant `id-token: write` only to the isolated publishing job, pin the exchange action by full commit, restrict artifact provenance and request a short-lived credential just in time. Keep untrusted code, pull requests and all ordinary CI jobs outside that job. Never export a long-lived publishing credential. Keep release tag creation with Cody. Consider [Trusted Publishing Only](https://blog.rust-lang.org/2026/01/21/crates-io-development-update/) after testing renewal, recovery and repo transfer procedures. No publishing workflow or trust relationship is enabled by these files.

## Rights and revision gate

Before exposing a revision, inspect every reachable object and the exact proposed files for secrets and redistribution rights. Confirm all grants, source attribution, retained notices, immutable upstream inputs and approved contributor terms. Compare every packaged `THIRD-PARTY-NOTICES.md` with the [canonical notices](legal/THIRD-PARTY-NOTICES.md). Check the complete historical texts and the Rulesets attribution. [Independent checks](assurance.md) remain a deployment proposal. No rights are established by a successful build. After merge regenerate receipts on a clean release commit. Compare downloaded archives, normalized metadata, licences and embedded revision before the corresponding immutable tag. Historical artifacts and tags must remain untouched.

For 0.2.0 verify the sole current software grant `AGPL-3.0-only` in Cargo metadata and both forms of each archived manifest. Check the version-only badges and compare `LICENSE` and the consolidated notices with the reviewed hashes. Reject standalone legacy licences. Verify the exact [CLA](legal/CLA.md) against its approved digest. Confirm the matching Corresponding Source, build and installation materials and necessary network offer for the intended distribution. Recheck contributor authority and [CLA scope](assurance.md) on the release SHA. Proprietary permissions require an individual agreement with Cody Wallace for specified components and versions. No registry publication or tag grants separate proprietary terms.
