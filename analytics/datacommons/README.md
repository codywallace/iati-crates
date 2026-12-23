# Data notices for the Data Commons prototype

Two small files in this directory come from sources outside the project. Keep this notice with them. Neither file is part of a crate package, an executable or a wheel. Everything else the prototype reads is the synthetic sample.

| File | Contents | Source and terms |
| --- | --- | --- |
| [kenya-2020.json](kenya-2020.json) | One observation: net official development assistance received by Kenya in 2020, in current US dollars, indicator `DT.ODA.ODAT.CD` | **The World Bank: World Development Indicators: Development Assistance Committee, Organisation for Economic Co-operation and Development.** The indicator's own metadata gives the licence as [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), under the World Bank's [public licences](https://datacatalog.worldbank.org/public-licenses#cc-by). |
| [places.csv](places.csv) | 251 pairs of an IATI country code and a Data Commons place identifier | **Data Commons, [datacommons.org](https://datacommons.org).** Its [FAQ](https://datacommons.org/faq) says the knowledge graph and the compilation of the datasets are licensed under CC BY. The IATI codes follow the IATI Country codelist, which the [workspace notices](../../docs/legal/THIRD-PARTY-NOTICES.md) cover. |

## What was changed

- **The observation.** It was read through the Data Commons observation API on 22 December 2026. The file keeps the request, the retrieval time, the SHA-256 of the response and the one observation with its facet. The value is unchanged.
- **The table.** It was derived from public Data Commons node properties read on 22 December 2026. Only the code pairs and a `basis` column are kept: `listed` for the 246 codes that Data Commons records as the alpha-2 code of the place, and `reviewed` for the five places it holds without one, which were matched by name. No names or descriptions are copied.

## What was checked, and what was not

- The World Bank metadata service returned `License_Type: CC BY-4.0` for this indicator on 23 December 2026.
- The Data Commons pages read on that day name no version of CC BY, and state no terms for keeping identifiers obtained through the API. The maintainer should review this before the table is reused elsewhere.
- Naming these sources is attribution. It does not establish clearance, and neither source endorses this project.
