# Licensing IATI Crates

IATI Crates 0.2.0 offers the project’s own software under the **GNU Affero General Public License, version 3 only** (`AGPL-3.0-only`). You may also contact **Cody Wallace, acting personally**, to negotiate a separate proprietary license for specified components and versions. A separate agreement is optional when your use complies with the public license.

The [license text](../../LICENSE) controls the public grant. This guide summarizes common cases. It adds no fees, restrictions or exceptions to the AGPL.

## What does this mean for a vendor?

| Scenario | Practical effect |
| --- | --- |
| Clone the code, change it and test it locally without sharing it or offering remote interaction | There is no general obligation to publish those changes or pay a fee. See section 2. |
| Publish a fork of the project’s source | Keep the license, notices and warranty statements. Identify modifications and dates and provide the covered work under the AGPL as required by sections 4 and 5. |
| Sell a compiled application that forms a single covered work with the crates | Commercial distribution is permitted. Apply the relevant terms to the whole covered work and provide its Corresponding Source by a method permitted in section 6. For a download, a typical approach offers matching source alongside the binary at no additional charge. |
| Modify a covered program and let users interact with that version remotely over a network | Under section 13, prominently offer every such user free network access to the Corresponding Source of the version they interact with. An upstream project link alone is inadequate if it omits the modifications. |
| Use the unmodified program to generate a budget table | Running it does not by itself place the resulting data under the AGPL. Check the rights in the data and whether the output itself contains covered material. |
| Ship independent programs together | Mere aggregation does not extend the AGPL to independent works. Whether an application, a Rust library and other components form a single covered work depends on the facts. |

A customer receiving a binary and a user interacting with a modified online service may have different rights. An obligation to supply source to the relevant people does not always require a public GitHub repository. Those who receive covered code may redistribute it under the AGPL. There is no requirement to send changes upstream to Cody. A service can charge subscription fees while complying with the AGPL.

### An example for a hosted IATI application

A vendor changes a covered IATI validation service and makes that modified version available to users over a network. The vendor can offer a prominent source link from the service to a downloadable archive for the deployed version, including the code and required build and installation materials. A link to an unchanged release that omits the vendor’s covered modifications falls short. Customer data, credentials and unrelated independent systems are outside that illustrative source package. See sections 1 and 13 for the actual scope.

If a vendor wants to withhold source that the AGPL would require it to provide, it can negotiate alternative permission before that use, change the design or stop the use. The AGPL does not create an automatic invoice. Separate terms cannot override rights held by other parties.

## Requesting separate terms

Contact [@codywallace](https://github.com/codywallace) through the [project](https://github.com/codywallace/iati-crates) to arrange a private discussion. Identify the versions, crates, planned integration, distribution or hosting model, and permissions needed. Keep confidential designs, customer names and pricing out of public issues. A request or payment alone confers no extra rights. Separate permissions arise from the applicable agreement.

## Previous releases and other materials

Earlier versions and source copies made available under MIT or Apache-2.0 retain those grants. This release does not withdraw previous permissions or extend them to newly written AGPL-only code. A vendor may continue using earlier material under the terms it received. Preserve the relevant notices. Dependencies, generated or adapted materials, codelists, schemas, third-party data and other exceptions keep their applicable terms. See the [third-party notices and historic grants](THIRD-PARTY-NOTICES.md) and the notices accompanying individual files. These terms provide no permissive alternative for the 0.2.0 release as a whole.

## Contributing

The [Contributor License Agreement](CLA.md) concerns submissions to this project. You retain your copyright and give Cody Wallace permission to use and sublicense covered contributions under the public and proprietary models. You can exercise your software license, including maintaining your own fork, without signing the CLA. Contact the maintainer privately before submitting work for inclusion. Never post signatures or personal records in a public issue or pull request.

## References

- [GNU Affero General Public License version 3 only, sections 0–6, 10 and 13](https://spdx.org/licenses/AGPL-3.0-only.html)
- [Open Source Initiative guidance on commercial use](https://opensource.org/faq)
- [The MIT License](https://opensource.org/license/mit) and [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0)
