# Data Commons interoperability

This page records an **experimental prototype**. It shapes IATI totals as [Data Commons](https://docs.datacommons.org/data_model.html) observations and joins one pinned observation offline. Nothing was uploaded or submitted, and the variable names are local to this repository.

## What the prototype does

[datacommons.py](../analytics/datacommons.py) reads a dataset written by `iati export` and needs only DuckDB.

```sh
iati sample demo
iati export demo --out iati-data --to USD --rates demo/rates.json
python analytics/datacommons.py iati-data target/observations --sample
```

```text
10 observations for 3 places, 2 excluded groups listed
Shares add up to the transactions in every currency.
country/KEN 2020 USDollar: IATI 111.309417511424, pinned 3990595703.125 (joined)
Sample answers match.
```

It totals the dataset's `recipients` table, where each payment is already [divided once](dataset.md#divide-a-payment-once). A USD 500 payment shared 60 to 40 by Zambia and Malawi contributes USD 300 and USD 200. It is never counted in full for both.

| File | Contents |
| --- | --- |
| `observations.csv`, `observations.parquet` | One row per place, variable, year and unit |
| `excluded.csv` | Amounts with no country: regions, undeclared or unresolved recipients, unknown codes |
| `observations.metadata.json` | Variable definitions, method, valuation, source revision, coverage and provenance |
| `observations.tmcf`, `nodes.mcf` | The same rows described for the Data Commons import tool |
| `comparison.csv` | IATI and pinned observations for the same place, year and unit |

Every group is either mapped or listed with its reason. The script stops unless the parts add back to the transaction totals in each currency.

## How IATI maps to an observation

| Data Commons property | IATI source |
| --- | --- |
| `observationAbout` | Recipient country code through [places.csv](../analytics/datacommons/places.csv), for example `KE` to `country/KEN` |
| `variableMeasured` | A local variable for the transaction type and reported currency |
| `observationDate` | Calendar year of the transaction date |
| `observationPeriod` | `P1Y` |
| `value` | Signed sum of the recipient's parts. Refunds stay negative. |
| `unit` | `USDollar` for US dollars, otherwise the ISO 4217 code |

Data Commons identifies a variable by its properties. One variable holding pounds and dollars failed the import tool's check, so each reported currency has its own variable constrained by `currency`. A separate variable holds the total converted to US dollars. It is written only for a place and year in which every payment could be priced at its value date.

| Local identifier | Meaning |
| --- | --- |
| `iatiCratesPrototype/NetFlow_ReportedToIATI_GBP` | Net disbursements reported in pounds sterling, not converted |
| `iatiCratesPrototype/NetFlow_ReportedToIATI` | Net disbursements in every currency, converted to US dollars |

Data Commons defines no IATI variable today. Keep these names local until the definitions are reviewed there.

## Places

[places.csv](../analytics/datacommons/places.csv) maps all 251 codes of the IATI Country codelist to a Data Commons place.

- **246 `listed`** codes are the alpha-2 code Data Commons records for that place.
- **5 `reviewed`** codes are places Data Commons holds without an alpha-2 code. Each was matched by name: `AX`, `BQ`, `CW`, `SS` and `XK`. Kosovo is `country/XKS`.
- No code maps to two places and no place has two codes.

Regions such as `298` and codes outside the codelist are never guessed. They stay in `excluded.csv` with their amounts.

The table was derived from public Data Commons node properties read on 22 December 2026. The [data notice](../analytics/datacommons/README.md) beside it gives the source, the licence statement that was found and what could not be confirmed.

## The pinned Kenya observation

[kenya-2020.json](../analytics/datacommons/kenya-2020.json) holds one observation with its request, retrieval time and the SHA-256 of the response.

| Field | Value |
| --- | --- |
| Variable | `worldBank/DT_ODA_ODAT_CD`, net official development assistance received in current US dollars |
| Place and year | `country/KEN`, 2020 |
| Value | 3,990,595,703.125 `USDollar` |
| Facet | `14651043320882170264`, method `WorldBank_WDI_CSV`, period `P1Y` |
| Source | World Bank World Development Indicators through Data Commons. The indicator's metadata states CC BY 4.0. See the [data notice](../analytics/datacommons/README.md). |

The join matches place, year and unit. It puts the two figures side by side and does not expect them to agree. The World Bank series follows the OECD definition of official development assistance for all donors. The IATI figure is whatever the publishers in your dataset reported. The synthetic sample gives USD 111.31 for Kenya in 2020: GBP 100 priced on its December 2019 value date, less a USD 20 refund.

## What is proven and what is not

| Claim | Evidence | Status |
| --- | --- | --- |
| The join is correct locally | Known answers for the sample, a shared payment divided once, regions and unknown codes listed, totals reconciled by currency | **Tested** |
| The files are well formed for import | `datacommons-import-tool` v0.4.0 `lint` reported 10 rows, 0 errors and 0 warnings with existence and statistics checks off | **Tested offline** |
| The places and units exist in the live graph | Needs the tool's existence checks against the service | Not run |
| Data Commons accepts the variables and the data | Needs a [data request](https://docs.datacommons.org/contributing/) and schema review by the Data Commons team | External |

The import tool ran from a private scratch directory with a Java 17 runtime. Neither is part of this repository.

```sh
java -jar datacommons-import-tool-v0.4.0-jar-with-dependencies.jar lint \
  --existence-checks=false --existence-checks-place=false --resolution=LOCAL \
  --stat-checks=false --summary-report=false \
  observations.tmcf observations.csv nodes.mcf
```

## Routes into Data Commons

- **Base Data Commons.** Contributions start with a data request. Accepted imports are a CSV, a template file and schema nodes, which is the shape this prototype writes.
- **Your own instance.** The self-hosted Docker version of Custom Data Commons has reached end of life and its images are due to be removed on 15 January 2027. Its successor, the Data Commons Platform, is in private preview. This prototype targets neither.
- **Reading.** The [observation API](https://docs.datacommons.org/api/rest/v2/observation.html) needs an API key. Keep the key out of the repository and pin each response by its digest, as the Kenya file does.

## Open questions

- Which existing Data Commons variables, if any, should IATI flows align with, and how should publisher-reported flows be distinguished from official statistics?
- Should the unit of a non-dollar amount be the ISO 4217 code? The offline check cannot confirm those unit nodes exist.
- A country-year total mixes publishers. A useful import probably needs the reporting organisation as a constraint or a separate provenance for each publisher.
- IATI publishers license their data individually. An import needs a licence review for each source.
