# Release readiness for 0.2.0

**Local release rehearsal passed for all eleven packages. Publication remains pending.** This review covers the local candidate before its first commit, based on `e6b4dce990fd` on 15 December 2026 UTC. The developer archives record dirty VCS state. Generate release bytes from the approved clean commit. No credential, publication, tag or remote change was needed for this review.

The owner confirmed clearance for this candidate. The [public grant](../LICENSE) is version 3 only. [Cody Wallace personally offers separate proprietary terms](legal/LICENSING.md) by agreement. [CLA 1.0](legal/CLA.md) applies to new outside contributions. Keep individual grant verification and source delivery distinct from the undeployed hosted checks. No signature, commercial agreement or release follows from the local checks.

## Publication and tagging order

The [plan](../scripts/workspace.py) reads Cargo metadata. All rows use **0.2.0**, edition 2024, Rust 1.95 and `AGPL-3.0-only`. All eleven passed both compiler suites, local and packaged README programs, extracted-package tests and offline version-only clients. Each row gives the exact proposed tag **after** the corresponding registry artifact has been verified. For parallel preparation the independent roots are rows 1–3.

| Order | Package and proposed tag | Public registry baseline | Direct sibling prerequisites | Standalone package without simulated siblings | Stable files / compressed bytes |
| ---: | --- | --- | --- | --- | ---: |
| 1 | `iati-codelists-v0.2.0` | First release | None | Passed | 88 / 182,999 |
| 2 | `iati-types-v0.2.0` | [0.1.1](https://crates.io/crates/iati-types) | None | Passed | 13 / 31,324 |
| 3 | `iati-validator-v0.2.0` | First release | None | Passed | 22 / 62,432 |
| 4 | `iati-fx-v0.2.0` | First release | types | Needs types | 20 / 46,007 |
| 5 | `iati-schema-v0.2.0` | First release | codelists\*, types\* | Needs codelists | 40 / 127,825 |
| 6 | `iati-transform-v0.2.0` | [0.1.1](https://crates.io/crates/iati-transform) | fx\*, types | Needs fx | 12 / 34,069 |
| 7 | `iati-xml-v0.2.0` | [0.1.0](https://crates.io/crates/iati-xml) | schema\*, types, types† | Needs schema | 18 / 41,180 |
| 8 | `iati-arrow-v0.2.0` | First release | codelists\*, fx, schema\*, types, validator\*, xml† | Needs codelists | 14 / 44,220 |
| 9 | `iati-bulk-v0.2.0` | First release | xml† | Needs xml | 14 / 47,795 |
| 10 | `iati-json-v0.2.0` | First release | schema\*, types, transform†, xml† | Needs schema | 20 / 49,057 |
| 11 | `iati-crates-v0.2.0` | First release | arrow\*, bulk\*, codelists\*, fx\*, json\*, schema\*, transform\*, types, validator\*, xml\* | Needs arrow | 41 / 72,811 |

Sibling names omit `iati-`. An asterisk marks optional edges, † marks versioned development edges. The standalone column records the first resolver failure for `cargo package --locked --offline --allow-dirty -p NAME` with the ordinary cache. **Every** prerequisite must resolve before distribution. All sibling requirements normalize to `^0.2.0`. No current internal build, renamed or cyclic edges were found. Offline graph tests cover those cases, path mismatches, incompatible versions and publication targets.

## What the checks establish

- **Public identity.** The earlier registry check used rate-limited unauthenticated [registry requests](../scripts/release_check.py) and found only three listings. The current package rehearsal ran offline. Each reports the canonical GitHub repository and a single user owner, `codywallace`, crates.io ID `343850`. All five existing versions were unyanked and attributed to this user. No 0.2.0 version was listed. The eight first-release candidates returned no listing for either hyphenated or underscore spelling. No name is reserved. Recheck immediately before release.
- **Compatibility.** The older packages expose a public currency tuple, different transaction and activity fields, unchecked rollups, a parity-based fixed strategy and different parser acceptance. [Cargo caret ranges](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#caret-requirements) for 0.1 exclude 0.2.0. Retain the coordinated minor version boundary. M15–M17 changed no Rust library source, defaults or dependency versions. Follow the [migration guide](migration.md) and recalculate affected 0.1 financial results.
- **Local distribution.** The workspace package build verifies every archive using Cargo’s temporary registry. The [consumer suite](../scripts/consumers.py) replays the same files with local sibling patches. The [ordered rehearsal](../scripts/rehearse.py) instead verifies one package at a time against a disposable Cargo directory source. Eleven exact-version clients resolved their expected checksums and ran independently on each compiler. Neither method establishes crates.io acceptance, availability, docs.rs results for 0.2.0 or publication authority.
- **Archive integrity.** Each toolchain produced 302 files across eleven packages. The compressed sizes and checksums include pre-commit VCS metadata. [Stable receipts](verification-owner-stable.sha256) and [1.95 receipts](verification-owner-ms.sha256) cover the same files checked before extraction. The sequential rehearsal reproduced each compiler’s complete set. Compare receipts from the same compiler and source state. Compiler-specific compression can change the package checksum. For this candidate all eleven compressed archive digests also matched across the two toolchains. See [current checks](verification-owner.md).
- **License and provenance.** Each archive includes the full GNU AGPL version 3 text, the [consolidated notices](legal/THIRD-PARTY-NOTICES.md) including the complete historical MIT and Apache grants, its own README, normalized and original manifests, lockfile and source. The [synthetic financial scenarios](../crates/iati-crates/tests/data/README.md), [illustrative SDMX samples](../crates/iati-fx/README.md), [schema and rules](../crates/iati-schema/README.md) and [codelists](../crates/iati-codelists/README.md) retain separate attribution. Review publisher, IMF, IATI and external vocabulary redistribution terms before approval. Packaging checks cannot confer rights.

## Existing release history

The five [public tags](https://github.com/codywallace/iati-crates/tags) match local tag targets. No candidate tag or GitHub Release was listed. All five downloaded 0.1 archives matched their registry SHA-256 values. The commit recorded in each archive differs from its tag target.

| Existing tag | Archive commit | Tag commit | Rust files in archive compared with tag |
| --- | --- | --- | --- |
| `iati-types-v0.1.0` | `5952d24adef9` | `eb483cd2767f` | Whitespace only in `src/tx.rs` |
| `iati-types-v0.1.1` | `ceb0ab3b9cd4` | `bcf23d1bf7e0` | Identical |
| `iati-transform-v0.1.0` | `ceb0ab3b9cd4` | `b207cfaa13c8` | Identical |
| `iati-transform-v0.1.1` | `f0e77b21dcb0` | `d77bfea82428` | Identical |
| `iati-xml-v0.1.0` | `d19161fe8803` | `95bae3d5da23` | Identical |

Preserve these historical tags. Use the downloaded crate for exact reproduction. For 0.2.0 require a clean `.cargo_vcs_info.json` matching both the reviewed commit and annotated tag target. Follow the [release procedure](releasing.md) after the [owner checklist](maintainers.md#owner-acceptance-checklist) and separate release approval.
