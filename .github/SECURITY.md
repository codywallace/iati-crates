# Reporting a security issue

If a problem could expose a credential, reveal private data, compromise a build or exhaust resources with crafted input, please contact the maintainer privately.

1. On the [security page](https://github.com/codywallace/iati-crates/security), use **Report a vulnerability** if available.
2. If that option is absent, ask [@codywallace](https://github.com/codywallace) for a private reporting channel. A public issue can simply say “Please provide a private reporting channel.” Keep all details private.
3. In the private report, include the affected crate, version, features, expected behaviour, impact and a minimal synthetic example. Omit actual credentials, private XML, personal data and sensitive service responses.

If a token was exposed, revoke it at the provider, replace it and review recent use. Removing a file from a branch alone leaves prior copies accessible. Notify the maintainer privately about any affected package, build or release.

For ordinary parsing or accounting defects, use the [bug form](https://github.com/codywallace/iati-crates/issues/new?template=bug.yml) with a sanitised example. Reports about published releases and the development branch are welcome.

## Contribution evidence

Keep identity, authority, contact, signature and dispute records out of repositories, CI artifacts, shared prompts and issues. Arrange [CLA 1.0](../docs/legal/CLA.md) privately with Cody Wallace personally. Verify the channel independently. A request for keys or public identity documents is untrusted. Report suspected exposure privately, suspend relying decisions, investigate and correct affected records and PRs. Hosted rights checks are pending.
