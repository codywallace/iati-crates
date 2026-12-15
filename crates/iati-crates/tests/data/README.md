# Offline examples

Every publication and rate here is synthetic. The filenames `usaid.xml`, `wwf.xml` and `malaria.xml` retain the existing scenario paths. None is publisher data. Rebuild the financial examples and matching SDMX messages with `python3 -B scripts/financial_fixtures.py --write` from the [workspace](https://github.com/codywallace/iati-crates). Omit `--write` to verify them.

| Scenario | Code 3 rows | Native balances | Illustrative USD |
| --- | ---: | --- | ---: |
| usaid | 202 | USD 20,010 | 20,010.00 |
| wwf | 3 | CNY 350,070 and GBP 800 | 51,014.00 |
| malaria | 182 | GBP 712 and NGN 8,900 | 979.00 |

The signed scenario also contains 16 expenditures. The snapshot holds 189 invented monthly observations. Never use them for actual valuation. January 2016 CNY 350,000 uses 7 units per USD. February CNY 70 uses 5. The third transaction inherits GBP and uses 0.8. Price at the value date and report at the transaction date.

The two `full-*` files illustrate 2.03 records. The `country.xml` example separates an exclusive Zambia allocation from a shared flow. The `loan.xml` variant adds a loan stock, an interest receipt and a forecast. These are separate from actual transaction flows.

`zambia-2.03.xml` is a synthetic organisation publication. The USD 250,000 Zambia header and USD 150,000 partial line breakdown overlap. No activity, transaction or official verdict is implied. Identifier and reporting organisation are invented.
