"""Compare a tool's totals with the independently calculated expectation.

    python3 -B benchmarks/check_totals.py CORPUS/expected.json TOTALS.csv \\
        [--section totals] [--types 3] [--tolerance 0] [--relative 0] [--amounts-only]

Sections are totals, recipients, converted and converted_recipients. The CSV needs
the key columns of the section (type, period or year, then code or recipient, then
currency where the section has them) and amount. Sections with counts also need
transactions. Counts must match exactly. Amounts must match exactly unless a
tolerance is given, for binary floating point or for a rounded conversion.
Pass --amounts-only when a tool's output cannot count source transactions.
Exit status 1 means a mismatch.

EXPECTED can also be a CSV of totals from another tool, for input that has no
independent answer. The result then shows whether two tools agree. It cannot
show that either is right. --relative accepts a difference up to that share of
the expected amount, for binary floating point sums of any size. A second line
then sorts the groups: identical, equal within the tolerance, different in
amount, different in count, and present on one side only.
"""

import argparse
import csv
import decimal
import json
import sys

ALIASES = {"year": ("year", "period"), "code": ("code", "recipient", "sector")}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("expected")
    parser.add_argument("totals")
    parser.add_argument("--section", default="totals")
    parser.add_argument("--types", help="comma separated transaction type codes the tool reports")
    parser.add_argument("--tolerance", default="0", help="largest accepted absolute difference per group")
    parser.add_argument("--relative", default="0", help="largest accepted difference as a share of the amount")
    parser.add_argument(
        "--amounts-only",
        action="store_true",
        help="for output that splits a transaction into several rows and keeps no transaction key",
    )
    args = parser.parse_args()
    tolerance, relative = decimal.Decimal(args.tolerance), decimal.Decimal(args.relative)
    types = set(args.types.split(",")) if args.types else None
    if args.expected.endswith(".csv"):
        with open(args.expected, newline="") as source:
            rows = [
                {"type": r["type"], "year": r.get("year", r.get("period")), **r} for r in csv.DictReader(source)
            ]
        if not rows:
            sys.exit(f"{args.expected}: no rows")
    else:
        rows = json.load(open(args.expected))[args.section]
    columns = [c for c in ("type", "year", "code", "currency") if c in rows[0]]
    counted = "transactions" in rows[0] and not args.amounts_only
    want = {
        tuple(r[c] for c in columns): (
            int(r["transactions"]) if "transactions" in r else None,
            decimal.Decimal(r["amount"]),
        )
        for r in rows
        if types is None or r["type"] in types
    }
    got = {}
    with open(args.totals, newline="") as source:
        for r in csv.DictReader(source):
            key = tuple(next(r[a] for a in ALIASES.get(c, (c,)) if a in r) for c in columns)
            if key in got:
                sys.exit(f"{args.totals}: group {key} appears twice")
            got[key] = (int(r["transactions"]) if counted else None, decimal.Decimal(r["amount"]))
    missing, unexpected = sorted(want.keys() - got.keys()), sorted(got.keys() - want.keys())
    problems = [f"missing group {k}" for k in missing]
    problems += [f"unexpected group {k}" for k in unexpected]
    absent = len(problems)
    worst = decimal.Decimal(0)
    sorts = {"identical": 0, "within_tolerance": 0, "amount_differs": 0, "count_differs": 0}
    for key in sorted(want.keys() & got.keys()):
        (n, total), (m, found) = want[key], got[key]
        worst = max(worst, abs(total - found))
        if counted and n != m:
            sorts["count_differs"] += 1
        elif abs(total - found) > tolerance + relative * abs(total):
            sorts["amount_differs"] += 1
        elif total != found:
            sorts["within_tolerance"] += 1
        else:
            sorts["identical"] += 1
            continue
        if (counted and n != m) or abs(total - found) > tolerance + relative * abs(total):
            problems.append(f"{key}: expected {n} / {total}, found {m} / {found}")
    for line in problems[:20]:
        print(line, file=sys.stderr)
    print(
        f"section={args.section} groups={len(want)} counts={'checked' if counted else 'not compared'} "
        f"largest_difference={worst:.3E} problems={len(problems)}"
        + (f" (groups on one side only: {absent})" if absent else "")
    )
    if args.expected.endswith(".csv"):
        line = f"agreement: shared={len(want.keys() & got.keys())} " + " ".join(f"{k}={v}" for k, v in sorts.items())
        line += f" only_first={len(missing)} only_second={len(unexpected)}"
        if counted:
            line += f" transactions_first={sum(n for n, _ in want.values())}"
            line += f" transactions_second={sum(n for n, _ in got.values())}"
        print(line)
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
