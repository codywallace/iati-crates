# Standard rules inventory

Rule IDs and severities are extracted from the pinned standard.json files, including loop bodies. See the validation documentation for local policy, prerequisites and divergences.

## 2.01

| Context | Operator | Rule | Severity |
|---|---|---|---|
| /iati-activities/iati-activity | unique | 1.1.3 | error |
| /iati-activities/iati-activity | startswith | 1.1.21 | warning |
| /iati-activities/iati-activity | startswith | 1.14.8 | warning |
| /iati-activities/iati-activity | atleast_one | 6.11.1 | error |
| /iati-activities/iati-activity | atleast_one | 6.2.2 | error |
| /iati-activities/iati-activity | one_or_all | 4.1.1 | error |
| /iati-activities/iati-activity | one_or_all | 6.7.2 | error |
| /iati-activities/iati-activity | one_or_all | 7.8.1 | error |
| /iati-activities/iati-activity | date_now | 11.1.1 | error |
| /iati-activities/iati-activity | date_order | 11.1.2 | error |
| /iati-activities/iati-activity | date_order | 11.1.3 | error |
| /iati-activities/iati-activity | date_order | 11.1.4 | error |
| /iati-activities/iati-activity | date_order | 11.1.5 | error |
| /iati-activities/iati-activity | date_order | 11.2.1 | error |
| /iati-activities/iati-activity | date_order | 11.2.2 | error |
| /iati-activities/iati-activity | regex_matches | 1.3.13 | warning |
| /iati-activities/iati-activity | regex_matches | 1.14.13 | warning |
| /iati-activities/iati-activity | no_spaces | 1.3.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.14.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.16.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.6.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.7.1 | warning |
| /iati-activities/iati-activity | loop / strict_sum | 2.1.2 | error |
| /iati-activities/iati-activity | loop / if_then | 3.4.1 | error |
| /iati-activities/iati-activity | loop / if_then | 3.4.4 | error |
| /iati-activities/iati-activity | loop / strict_sum | 3.4.2 | error |
| /iati-activities/iati-activity | loop / if_then | 2.1.1 | error |
| /iati-activities/iati-activity | loop / if_then | 2.1.4 | error |
| /iati-activities/iati-activity | strict_sum | 2.1.2 | error |
| /iati-activities/iati-activity | strict_sum | 3.1.2 | error |
| /iati-activities/iati-activity | range | 12.1.2 | error |
| /iati-activities/iati-activity | range | 12.1.2 | error |
| /iati-activities/iati-activity | range | 12.3.2 | error |
| /iati-activities/iati-activity | range | 12.2.2 | error |
| /iati-activities/iati-activity | range | 12.2.2 | error |
| /iati-activities/iati-activity | if_then | 2.2.1 | error |
| /iati-activities/iati-activity | if_then | 102.1.1 | warning |
| /iati-activities/iati-activity | if_then | 2.1.1 | error |
| /iati-activities/iati-activity | if_then | 2.1.4 | error |
| /iati-activities/iati-activity | if_then | 6.6.2 | error |
| /iati-activities/iati-activity | if_then | 3.6.2 | error |
| /iati-activities/iati-activity | if_then | 3.7.1 | error |
| /iati-activities/iati-activity | if_then | 3.7.2 | error |
| /iati-activities/iati-activity | if_then | 3.1.1 | error |
| /iati-activities/iati-activity | if_then | 3.1.4 | error |
| /iati-activities/iati-activity/other-identifier/owner-org | atleast_one | 6.8.1 | error |
| /iati-activities/iati-activity/other-identifier/owner-org | no_spaces | 1.11.1 | warning |
| /iati-activities/iati-activity/other-identifier/owner-org | regex_matches | 1.11.13 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | atleast_one | 6.9.1 | error |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | regex_matches | 1.10.13 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | no_spaces | 1.10.1 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | no_spaces | 1.4.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | atleast_one | 6.9.2 | error |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | no_spaces | 1.15.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | no_spaces | 1.5.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | regex_matches | 1.15.13 | warning |
| /iati-activities/iati-activity/policy-marker | atleast_one | 6.14.1 | error |
| /iati-activities/iati-activity/policy-marker | atleast_one | 6.13.1 | error |
| /iati-organisations/iati-organisation | startswith | 1.18.8 | warning |
| /iati-organisations/iati-organisation | regex_matches | 1.12.13 | warning |
| /iati-organisations/iati-organisation | regex_matches | 1.18.13 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.12.1 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.17.1 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.18.1 | warning |
| /iati-organisations/iati-organisation | date_now | 11.4.1 | error |
| /iati-organisations/iati-organisation | one_or_all | 4.5.1 | error |
| /iati-organisations/iati-organisation | one_or_all | 7.8.2 | error |
| /iati-activities/iati-activity/participating-org | atleast_one | 6.10.1 | error |
| /iati-activities/iati-activity/participating-org | regex_matches | 1.8.13 | warning |
| /iati-activities/iati-activity/participating-org | no_spaces | 1.8.1 | warning |
| /iati-activities/iati-activity/participating-org | no_spaces | 1.9.1 | warning |
| /iati-activities/iati-activity/planned-disbursement | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/budget | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/total-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/total-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | between_dates | 11.3.1 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-org-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-org-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-region-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-region-budget | time_limit | 7.5.3 | error |
| /iati-activities/iati-activity/result/indicator | no_more_than_one | 8.11.1 | error |
| /iati-activities/iati-activity/result/indicator/period | date_order | 8.6.1 | error |
| /iati-organisations/iati-organisation/total-expenditure | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/total-expenditure | date_order | 8.6.3 | error |
| //title | atleast_one | 4.3.1 | error |
| //description | atleast_one | 4.4.1 | error |

## 2.02

| Context | Operator | Rule | Severity |
|---|---|---|---|
| /iati-activities/iati-activity | unique | 1.1.3 | error |
| /iati-activities/iati-activity | startswith | 1.1.21 | warning |
| /iati-activities/iati-activity | startswith | 1.14.8 | warning |
| /iati-activities/iati-activity | atleast_one | 6.11.1 | error |
| /iati-activities/iati-activity | atleast_one | 6.2.2 | error |
| /iati-activities/iati-activity | one_or_all | 4.1.1 | error |
| /iati-activities/iati-activity | one_or_all | 6.7.2 | error |
| /iati-activities/iati-activity | one_or_all | 7.8.1 | error |
| /iati-activities/iati-activity | date_now | 11.1.1 | error |
| /iati-activities/iati-activity | date_order | 11.1.2 | error |
| /iati-activities/iati-activity | date_order | 11.1.3 | error |
| /iati-activities/iati-activity | date_order | 11.1.4 | error |
| /iati-activities/iati-activity | date_order | 11.1.5 | error |
| /iati-activities/iati-activity | date_order | 11.2.1 | error |
| /iati-activities/iati-activity | date_order | 11.2.2 | error |
| /iati-activities/iati-activity | regex_matches | 1.3.13 | warning |
| /iati-activities/iati-activity | regex_matches | 1.14.13 | warning |
| /iati-activities/iati-activity | no_spaces | 1.3.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.14.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.16.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.6.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.7.1 | warning |
| /iati-activities/iati-activity | loop / strict_sum | 2.1.2 | error |
| /iati-activities/iati-activity | loop / if_then | 3.4.1 | error |
| /iati-activities/iati-activity | loop / if_then | 3.4.4 | error |
| /iati-activities/iati-activity | loop / strict_sum | 3.4.2 | error |
| /iati-activities/iati-activity | loop / if_then | 2.1.1 | error |
| /iati-activities/iati-activity | loop / if_then | 2.1.4 | error |
| /iati-activities/iati-activity | strict_sum | 2.1.2 | error |
| /iati-activities/iati-activity | strict_sum | 3.1.2 | error |
| /iati-activities/iati-activity | range | 12.1.2 | error |
| /iati-activities/iati-activity | range | 12.1.2 | error |
| /iati-activities/iati-activity | range | 12.3.2 | error |
| /iati-activities/iati-activity | range | 12.2.2 | error |
| /iati-activities/iati-activity | range | 12.2.2 | error |
| /iati-activities/iati-activity | if_then | 2.2.1 | error |
| /iati-activities/iati-activity | if_then | 102.1.1 | warning |
| /iati-activities/iati-activity | if_then | 2.1.1 | error |
| /iati-activities/iati-activity | if_then | 2.1.4 | error |
| /iati-activities/iati-activity | if_then | 6.6.2 | error |
| /iati-activities/iati-activity | if_then | 3.6.2 | error |
| /iati-activities/iati-activity | if_then | 3.7.1 | error |
| /iati-activities/iati-activity | if_then | 3.7.2 | error |
| /iati-activities/iati-activity | if_then | 3.1.1 | error |
| /iati-activities/iati-activity | if_then | 3.1.4 | error |
| /iati-activities/iati-activity/other-identifier/owner-org | atleast_one | 6.8.1 | error |
| /iati-activities/iati-activity/other-identifier/owner-org | no_spaces | 1.11.1 | warning |
| /iati-activities/iati-activity/other-identifier/owner-org | regex_matches | 1.11.13 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | atleast_one | 6.9.1 | error |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | regex_matches | 1.10.13 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | no_spaces | 1.10.1 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | no_spaces | 1.4.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | atleast_one | 6.9.2 | error |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | no_spaces | 1.15.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | no_spaces | 1.5.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | regex_matches | 1.15.13 | warning |
| /iati-activities/iati-activity/policy-marker | atleast_one | 6.14.1 | error |
| /iati-activities/iati-activity/policy-marker | atleast_one | 6.13.1 | error |
| /iati-organisations/iati-organisation | startswith | 1.18.8 | warning |
| /iati-organisations/iati-organisation | regex_matches | 1.12.13 | warning |
| /iati-organisations/iati-organisation | regex_matches | 1.18.13 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.12.1 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.17.1 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.18.1 | warning |
| /iati-organisations/iati-organisation | date_now | 11.4.1 | error |
| /iati-organisations/iati-organisation | one_or_all | 4.5.1 | error |
| /iati-organisations/iati-organisation | one_or_all | 7.8.2 | error |
| /iati-activities/iati-activity/participating-org | atleast_one | 6.10.1 | error |
| /iati-activities/iati-activity/participating-org | regex_matches | 1.8.13 | warning |
| /iati-activities/iati-activity/participating-org | no_spaces | 1.8.1 | warning |
| /iati-activities/iati-activity/participating-org | no_spaces | 1.9.1 | warning |
| /iati-activities/iati-activity/planned-disbursement | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/budget | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/total-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/total-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | between_dates | 11.3.1 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-org-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-org-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-region-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-region-budget | time_limit | 7.5.3 | error |
| /iati-activities/iati-activity/result/indicator | no_more_than_one | 8.11.1 | error |
| /iati-activities/iati-activity/result/indicator/period | date_order | 8.6.1 | error |
| /iati-organisations/iati-organisation/total-expenditure | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/total-expenditure | date_order | 8.6.3 | error |
| //title | atleast_one | 4.3.1 | error |
| //description | atleast_one | 4.4.1 | error |

## 2.03

| Context | Operator | Rule | Severity |
|---|---|---|---|
| /iati-activities/iati-activity | unique | 1.1.3 | error |
| /iati-activities/iati-activity | startswith | 1.1.21 | warning |
| /iati-activities/iati-activity | startswith | 1.14.8 | warning |
| /iati-activities/iati-activity | atleast_one | 6.11.1 | error |
| /iati-activities/iati-activity | atleast_one | 6.2.2 | error |
| /iati-activities/iati-activity | one_or_all | 4.1.1 | error |
| /iati-activities/iati-activity | one_or_all | 6.7.2 | error |
| /iati-activities/iati-activity | one_or_all | 7.8.1 | error |
| /iati-activities/iati-activity | date_now | 11.1.1 | error |
| /iati-activities/iati-activity | date_order | 11.1.2 | error |
| /iati-activities/iati-activity | date_order | 11.1.3 | error |
| /iati-activities/iati-activity | date_order | 11.1.4 | error |
| /iati-activities/iati-activity | date_order | 11.1.5 | error |
| /iati-activities/iati-activity | date_order | 11.2.1 | error |
| /iati-activities/iati-activity | date_order | 11.2.2 | error |
| /iati-activities/iati-activity | regex_matches | 1.3.13 | warning |
| /iati-activities/iati-activity | regex_matches | 1.14.13 | warning |
| /iati-activities/iati-activity | no_spaces | 1.3.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.14.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.16.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.6.1 | warning |
| /iati-activities/iati-activity | no_spaces | 1.7.1 | warning |
| /iati-activities/iati-activity | loop / strict_sum | 2.1.2 | error |
| /iati-activities/iati-activity | loop / if_then | 3.4.1 | error |
| /iati-activities/iati-activity | loop / if_then | 3.4.4 | error |
| /iati-activities/iati-activity | loop / strict_sum | 3.4.2 | error |
| /iati-activities/iati-activity | loop / strict_sum | 7.9.2 | warning |
| /iati-activities/iati-activity | loop / atleast_one | 7.9.1 | warning |
| /iati-activities/iati-activity | loop / if_then | 7.9.4 | warning |
| /iati-activities/iati-activity | loop / no_more_than_one | 107.1.2 | warning |
| /iati-activities/iati-activity | loop / if_then | 2.1.1 | error |
| /iati-activities/iati-activity | loop / if_then | 2.1.4 | error |
| /iati-activities/iati-activity | no_more_than_one | 107.1.2 | warning |
| /iati-activities/iati-activity | strict_sum | 2.1.2 | error |
| /iati-activities/iati-activity | strict_sum | 3.1.2 | error |
| /iati-activities/iati-activity | range | 12.1.1 | error |
| /iati-activities/iati-activity | range | 12.1.1 | error |
| /iati-activities/iati-activity | range | 12.3.1 | error |
| /iati-activities/iati-activity | range | 12.2.1 | error |
| /iati-activities/iati-activity | range | 12.2.1 | error |
| /iati-activities/iati-activity | if_then | 2.2.1 | error |
| /iati-activities/iati-activity | if_then | 102.1.1 | warning |
| /iati-activities/iati-activity | if_then | 2.1.1 | error |
| /iati-activities/iati-activity | if_then | 2.1.4 | error |
| /iati-activities/iati-activity | if_then | 107.1.1 | warning |
| /iati-activities/iati-activity | if_then | 107.2.1 | warning |
| /iati-activities/iati-activity | if_then | 6.6.2 | error |
| /iati-activities/iati-activity | if_then | 3.6.2 | error |
| /iati-activities/iati-activity | if_then | 3.7.1 | error |
| /iati-activities/iati-activity | if_then | 3.7.2 | error |
| /iati-activities/iati-activity | if_then | 3.1.1 | error |
| /iati-activities/iati-activity | if_then | 3.1.4 | error |
| /iati-activities/iati-activity/transaction | no_more_than_one | 107.2.2 | warning |
| /iati-activities/iati-activity/transaction | loop / no_more_than_one | 107.2.2 | warning |
| /iati-activities/iati-activity/other-identifier/owner-org | atleast_one | 6.8.1 | error |
| /iati-activities/iati-activity/other-identifier/owner-org | no_spaces | 1.11.1 | warning |
| /iati-activities/iati-activity/other-identifier/owner-org | regex_matches | 1.11.13 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | atleast_one | 6.9.1 | error |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | regex_matches | 1.10.13 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | no_spaces | 1.10.1 | warning |
| /iati-activities/iati-activity/transaction/provider-org or /iati-activities/iati-activity/planned-disbursement/provider-org | no_spaces | 1.4.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | atleast_one | 6.9.2 | error |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | no_spaces | 1.15.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | no_spaces | 1.5.1 | warning |
| /iati-activities/iati-activity/transaction/receiver-org or /iati-activities/iati-activity/planned-disbursement/receiver-org | regex_matches | 1.15.13 | warning |
| /iati-activities/iati-activity/policy-marker | atleast_one | 6.14.1 | error |
| /iati-activities/iati-activity/policy-marker | atleast_one | 6.13.1 | error |
| /iati-organisations/iati-organisation | startswith | 1.18.8 | warning |
| /iati-organisations/iati-organisation | regex_matches | 1.12.13 | warning |
| /iati-organisations/iati-organisation | regex_matches | 1.18.13 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.12.1 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.17.1 | warning |
| /iati-organisations/iati-organisation | no_spaces | 1.18.1 | warning |
| /iati-organisations/iati-organisation | date_now | 11.4.1 | error |
| /iati-organisations/iati-organisation | one_or_all | 4.5.1 | error |
| /iati-organisations/iati-organisation | one_or_all | 7.8.2 | error |
| /iati-activities/iati-activity/participating-org | atleast_one | 6.10.1 | error |
| /iati-activities/iati-activity/participating-org | regex_matches | 1.8.13 | warning |
| /iati-activities/iati-activity/participating-org | no_spaces | 1.8.1 | warning |
| /iati-activities/iati-activity/participating-org | no_spaces | 1.9.1 | warning |
| /iati-activities/iati-activity/planned-disbursement | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/budget | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/total-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/total-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | between_dates | 11.3.1 | error |
| /iati-organisations/iati-organisation/recipient-country-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-org-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-org-budget | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/recipient-region-budget | date_order | 8.6.3 | error |
| /iati-organisations/iati-organisation/recipient-region-budget | time_limit | 7.5.3 | error |
| /iati-activities/iati-activity/result/indicator | no_more_than_one | 8.11.1 | error |
| /iati-activities/iati-activity/result/indicator/period | date_order | 8.6.1 | error |
| /iati-organisations/iati-organisation/total-expenditure | time_limit | 7.5.3 | error |
| /iati-organisations/iati-organisation/total-expenditure | date_order | 8.6.3 | error |
| /iati-activities/iati-activity/result/indicator[@measure='1' or @measure='2' or @measure='3' or @measure='4']/baseline | atleast_one | 8.8.1 | error |
| /iati-activities/iati-activity/result/indicator[@measure='1' or @measure='2' or @measure='3' or @measure='4']/baseline | if_then | 8.8.2 | warning |
| /iati-activities/iati-activity/result/indicator[@measure='5']/baseline | if_then | 8.8.3 | warning |
| /iati-activities/iati-activity/result/indicator[@measure='1' or @measure='2' or @measure='3' or @measure='4']/period/target | atleast_one | 8.9.1 | error |
| /iati-activities/iati-activity/result/indicator[@measure='1' or @measure='2' or @measure='3' or @measure='4']/period/target | if_then | 8.9.2 | warning |
| /iati-activities/iati-activity/result/indicator[@measure='5']/period/target | if_then | 8.9.3 | warning |
| /iati-activities/iati-activity/result/indicator[@measure='1' or @measure='2' or @measure='3' or @measure='4']/period/actual | atleast_one | 8.10.1 | error |
| /iati-activities/iati-activity/result/indicator[@measure='1' or @measure='2' or @measure='3' or @measure='4']/period/actual | if_then | 8.10.2 | warning |
| /iati-activities/iati-activity/result/indicator[@measure='5']/period/actual | if_then | 8.10.3 | warning |
| //title | atleast_one | 4.3.1 | error |
| //description | atleast_one | 4.4.1 | error |
