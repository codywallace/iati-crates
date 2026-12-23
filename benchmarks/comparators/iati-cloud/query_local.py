#!/usr/bin/env python3
"""Query the locally indexed IATI.cloud transaction core the way an API consumer would.

Reference question: transactions of type 3 (disbursement), grouped by the year of the
transaction date and by currency, with the row count and the sum of the value.

Core: ``transaction_trimmed`` - on the pinned commit the indexer no longer writes the
``transaction`` core (direct_indexing/processing/dataset.py::index_subtypes skips it).
One Solr document is one transaction with trimmed activity context.

Two equivalent retrievals are offered:

  facet  one /select request, rows=0, JSON Facet API: range facet (+1YEAR) on
         ``transaction.transaction-date.iso-date`` -> terms facet on
         ``transaction.value.currency`` (with the missing bucket broken down by the
         activity ``default-currency``) -> ``sum(transaction_value)``.
  rows   cursorMark paging over the filtered documents, aggregated client-side.

Only the standard library is used.  Example:

  "$IC_PY" -I benchmarks/comparators/iati-cloud/query_local.py --mode both --repeat 5
"""
from __future__ import annotations

import argparse
import json
import statistics
import sys
import time
import urllib.parse
import urllib.request
from collections import defaultdict
from decimal import Decimal

CORE = "transaction_trimmed"
F_TYPE = "transaction.transaction-type.code"        # string, multiValued
F_DATE = "transaction.transaction-date.iso-date"    # pdates
F_VALUE = "transaction.value"                       # pdoubles
F_VALUE_SINGLE = "transaction_value"                # copyField of transaction.value, single-valued double
F_CURRENCY = "transaction.value.currency"           # text_general: only present when <value currency=...> is
F_DEFAULT_CURRENCY = "default-currency"             # text_general_single: activity @default-currency
F_VALUE_DATE = "transaction.value.value-date"       # pdates
F_VALUE_USD = "transaction.value-usd"               # pdouble, IMF monthly average at the value date
F_ACTIVITY = "iati-identifier"                      # non_case_sensitive (keyword + lowercase)
F_COUNTRY = "recipient-country.code"                # string, multiValued (activity level)
F_SECTOR = "sector.code"                            # string, multiValued (activity level)


def facet_request(transaction_type: str) -> dict:
    sums = {"sum_value": f"sum({F_VALUE_SINGLE})"}
    by_default = {"type": "terms", "field": F_DEFAULT_CURRENCY, "limit": -1, "missing": True, "facet": sums}
    by_currency = {
        "type": "terms", "field": F_CURRENCY, "limit": -1, "missing": True,
        "facet": {**sums, "default_currency": by_default},
    }
    return {
        "q": "*:*",
        "fq": [f"{F_TYPE}:{transaction_type}"],
        "rows": 0,
        "wt": "json",
        "json.facet": json.dumps({
            "year": {
                "type": "range", "field": F_DATE,
                "start": "1900-01-01T00:00:00Z", "end": "2100-01-01T00:00:00Z", "gap": "+1YEAR",
                "mincount": 1, "other": "all",
                "facet": {"currency": by_currency},
            },
            "no_transaction_date": {"type": "query", "q": f"-{F_DATE}:[* TO *]", "facet": {"currency": by_currency}},
        }),
    }


def get(base: str, params: dict, timeout: float = 600.0) -> tuple[dict, float]:
    url = f"{base}/{CORE}/select?" + urllib.parse.urlencode(params, doseq=True)
    start = time.perf_counter()
    with urllib.request.urlopen(url, timeout=timeout) as reply:
        body = reply.read()
    return json.loads(body), time.perf_counter() - start


def groups_from_facets(facets: dict) -> tuple[list[dict], dict]:
    """Flatten the facet tree into (year, effective currency) groups.  The effective
    currency is the transaction's own currency or, when absent, the activity default."""
    merged: dict[tuple, list] = defaultdict(lambda: [0, 0.0])
    provenance = {"explicit_currency_rows": 0, "default_currency_rows": 0, "no_currency_rows": 0}

    def absorb(year: str, node: dict) -> None:
        currency = node.get("currency", {})
        for bucket in currency.get("buckets", []):
            key = (year, str(bucket["val"]).upper())
            merged[key][0] += bucket["count"]
            merged[key][1] += bucket.get("sum_value", 0.0)
            provenance["explicit_currency_rows"] += bucket["count"]
        missing = currency.get("missing", {})
        default = missing.get("default_currency", {})
        for bucket in default.get("buckets", []):
            key = (year, str(bucket["val"]).upper())
            merged[key][0] += bucket["count"]
            merged[key][1] += bucket.get("sum_value", 0.0)
            provenance["default_currency_rows"] += bucket["count"]
        orphan = default.get("missing", {})
        if orphan.get("count"):
            key = (year, None)
            merged[key][0] += orphan["count"]
            merged[key][1] += orphan.get("sum_value", 0.0)
            provenance["no_currency_rows"] += orphan["count"]

    for bucket in facets.get("year", {}).get("buckets", []):
        absorb(str(bucket["val"])[:4], bucket)
    undated = facets.get("no_transaction_date", {})
    if undated.get("count"):
        absorb(None, undated)
    groups = [
        {"year": year, "currency": currency, "count": count, "sum_value": total}
        for (year, currency), (count, total) in sorted(merged.items(), key=lambda item: (str(item[0][0]), str(item[0][1])))
    ]
    return groups, provenance


def groups_from_rows(base: str, fq: list[str], page: int) -> tuple[list[dict], dict]:
    fields = [F_ACTIVITY, F_TYPE, F_DATE, F_VALUE, F_CURRENCY, F_DEFAULT_CURRENCY, F_VALUE_DATE, F_COUNTRY, F_SECTOR]
    cursor, seconds, pages, rows, qtime = "*", 0.0, 0, 0, 0
    merged: dict[tuple, list] = defaultdict(lambda: [0, Decimal(0), 0.0])
    while True:
        reply, elapsed = get(base, {
            "q": "*:*", "fq": fq, "fl": ",".join(fields), "sort": "id asc",
            "rows": page, "cursorMark": cursor, "wt": "json",
        })
        seconds += elapsed
        qtime += reply["responseHeader"]["QTime"]
        pages += 1
        for doc in reply["response"]["docs"]:
            rows += 1
            dates = doc.get(F_DATE) or [None]
            currency = (doc.get(F_CURRENCY) or [doc.get(F_DEFAULT_CURRENCY)])[0]
            value = (doc.get(F_VALUE) or [0.0])[0]
            key = (dates[0][:4] if dates[0] else None, currency.upper() if currency else None)
            merged[key][0] += 1
            merged[key][1] += Decimal(repr(value))
            merged[key][2] += value
        if reply["nextCursorMark"] == cursor:
            break
        cursor = reply["nextCursorMark"]
    groups = [
        {"year": year, "currency": currency, "count": count, "sum_value": float_sum, "sum_value_decimal": str(decimal_sum)}
        for (year, currency), (count, decimal_sum, float_sum) in sorted(merged.items(), key=lambda item: (str(item[0][0]), str(item[0][1])))
    ]
    return groups, {"seconds": seconds, "pages": pages, "rows": rows, "solr_qtime_ms": qtime}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--solr-url", default="http://127.0.0.1:18983/solr")
    parser.add_argument("--transaction-type", default="3")
    parser.add_argument("--fq", action="append", default=[], help='extra filter query, e.g. dataset.name:wwf (repeatable)')
    parser.add_argument("--mode", choices=("facet", "rows", "both"), default="facet")
    parser.add_argument("--repeat", type=int, default=1, help="run each retrieval this many times; the first is reported separately")
    parser.add_argument("--page-size", type=int, default=1000, help="rows per cursorMark page in rows mode")
    parser.add_argument("--print-url", action="store_true", help="print the exact request URL of the facet query and exit")
    args = parser.parse_args()
    base = args.solr_url.rstrip("/")

    params = facet_request(args.transaction_type)
    params["fq"] = params["fq"] + args.fq
    if args.print_url:
        print(f"{base}/{CORE}/select?" + urllib.parse.urlencode(params, doseq=True))
        return 0

    out: dict = {"core": CORE, "filters": params["fq"]}
    if args.mode in ("facet", "both"):
        timings, qtimes, reply = [], [], None
        for _ in range(args.repeat):
            reply, elapsed = get(base, params)
            timings.append(elapsed)
            qtimes.append(reply["responseHeader"]["QTime"])
        groups, provenance = groups_from_facets(reply["facets"])
        year = reply["facets"].get("year", {})
        out["facet"] = {
            "matched_rows": reply["response"]["numFound"],
            "groups": groups,
            "grouped_rows": sum(group["count"] for group in groups),
            # rows dated outside 1900-2100 are not in any year bucket; report them rather than drop them
            "rows_before_1900": year.get("before", {}).get("count", 0),
            "rows_after_2100": year.get("after", {}).get("count", 0),
            "currency_provenance": provenance,
            "client_seconds_first": round(timings[0], 6),
            "client_seconds_rest_median": round(statistics.median(timings[1:]), 6) if len(timings) > 1 else None,
            "client_seconds_rest_min": round(min(timings[1:]), 6) if len(timings) > 1 else None,
            "solr_qtime_ms": qtimes,
        }
    if args.mode in ("rows", "both"):
        runs, groups = [], []
        for _ in range(args.repeat):
            groups, stats = groups_from_rows(base, params["fq"], args.page_size)
            runs.append(stats)
        out["rows"] = {
            "groups": groups,
            "retrieved_rows": runs[-1]["rows"],
            "pages": runs[-1]["pages"],
            "client_seconds_first": round(runs[0]["seconds"], 6),
            "client_seconds_rest_median": round(statistics.median(r["seconds"] for r in runs[1:]), 6) if len(runs) > 1 else None,
            "client_seconds_rest_min": round(min(r["seconds"] for r in runs[1:]), 6) if len(runs) > 1 else None,
            "solr_qtime_ms": [r["solr_qtime_ms"] for r in runs],
        }
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
