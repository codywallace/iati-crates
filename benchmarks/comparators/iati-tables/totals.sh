#!/usr/bin/env bash
# The first question on the IATI Tables database: transactions and signed amounts by type,
# reporting year and currency, as CSV for check_totals.py.
#
# IATI Tables stores the transaction's own currency and leaves it empty when the publisher
# relied on the activity default, so the query resolves it the way the tool's own
# value_usd step does. Pass a number to repeat the query and print timings to stderr.
# IT_SKIP is a comma separated list of datasets to leave out, for comparing only the
# publications that another tool also accepted.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$HERE/env.sh"
QUERY="select t.transactiontype_code, extract(year from t.transactiondate_isodate)::int,
         coalesce(t.value_currency, a.defaultcurrency), count(*), trim_scale(sum(t.value)::numeric)
  from transaction t join activity a using (_link_activity)
  where t.prefix <> 'seed' and t.dataset <> all(string_to_array(:'skip', ','))
  group by 1, 2, 3 order by 1, 2, 3;"
# The names reach the server as one quoted value. psql fills variables only in a script.
run() { bash "$HERE/pg.sh" psql -At -F',' -v skip="${IT_SKIP:-}" "$@"; }
echo "type,period,currency,transactions,amount"
run <<< "$QUERY"
for ((i = 0; i < ${1:-0}; i++)); do
  run <<< "\\timing on
$QUERY" | grep '^Time:' >&2
done
