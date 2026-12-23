"""Write a deterministic synthetic IATI 2.03 corpus and its independently calculated totals.

    python3 -B benchmarks/synthetic.py OUT_DIR --files 20 --activities 250 --transactions 20
    python3 -B benchmarks/synthetic.py REVISED_DIR --files 20 --activities 250 --transactions 20 --revise 0

Every organisation, identifier and exchange rate is invented. The same arguments
always give byte-identical files. `expected.json` is calculated here from the
generated values and never by the code under test. It holds, for every transaction
type and calendar year of the transaction date:

  totals                count and exact sum for each resolved currency
  recipients            exact sum for each recipient code and currency
  converted             count and US dollar sum after pricing at the value date
  converted_recipients  US dollar sum for each recipient code

`OUT_DIR-rates.json` is a monthly snapshot in the iati-fx layout. A transaction is
priced with the rate for the month of its value date and each amount is divided by
its activity's recipient percentages.

Each publication has its own random stream. `--revise` gives the listed
publications new contents under the same names, as a publisher's update would, and
leaves every other file byte-identical. Use the two directories to test a refresh.

Shape, chosen so that each compared tool keeps every transaction:
  * one to three recipient countries with percentages that total exactly 100,
    sometimes with region 298 for the last share, and one to three DAC sectors;
  * transaction types 3 (60%), 2 (15%), 4 (15%), 1 (5%) and 11 (5%);
  * a value date up to 45 days before the transaction date, an explicit currency
    on about 35% of transactions and a negative amount on about 3%;
  * two annual budgets on every fourth activity.
"""

import argparse
import collections
import datetime
import decimal
import hashlib
import json
import random
from pathlib import Path

COUNTRIES = "ZM MW KE NG TZ UG ET GH MZ RW BD NP PK VN PH ID KH HT CO PE BO JO LB YE AF ML NE SN SL LR".split()
SECTORS = (
    "11110 11120 11220 12220 12240 13020 14030 15110 15150 16010 "
    "21020 23110 31120 31161 41010 43040 72010 73010 74020 99810"
).split()
CURRENCIES = ["USD", "GBP", "EUR", "CAD", "JPY", "NOK", "SEK", "CHF", "AUD", "DKK"]
TYPES = ["3"] * 60 + ["2"] * 15 + ["4"] * 15 + ["1"] * 5 + ["11"] * 5
SPLITS = {1: [[100]], 2: [[60, 40], [50, 50], [75, 25]], 3: [[50, 30, 20], [40, 40, 20]]}
EPOCH = datetime.date(2015, 1, 1)
# Invented units of each currency per US dollar. Value dates fall between late 2014 and 2023.
PARITY = {
    "GBP": "0.78", "EUR": "0.91", "CAD": "1.32", "JPY": "118.4", "NOK": "9.1",
    "SEK": "9.6", "CHF": "0.95", "AUD": "1.41", "DKK": "6.8",
}  # fmt: skip
RATE_MONTHS = [(year, month) for year in range(2014, 2025) for month in range(1, 13)]


def rate(currency, year, month):
    """Units per US dollar for one month, moved up to five percent from parity by a fixed rule."""
    if currency == "USD":
        return decimal.Decimal(1)
    step = ((year * 12 + month) * 7 + len(currency) + ord(currency[0])) % 41 - 20
    return (decimal.Decimal(PARITY[currency]) * (400 + step) / 400).quantize(decimal.Decimal("0.0001"))


def snapshot():
    rows = [
        {
            "currency": currency,
            "period": {"year": year, "month": month},
            "series": f"SYNTHETIC.{currency}_USD.M",
            "direction": "UnitsPerUsd",
            "rate": format(rate(currency, year, month), "f"),
        }
        for currency in sorted(PARITY)
        for year, month in RATE_MONTHS
    ]
    body = {"format": "iati-fx/monthly-average/v1", "provider": "Synthetic", "mapping": "benchmark"}
    body["revision"] = hashlib.sha256(json.dumps(rows, sort_keys=True).encode()).hexdigest()
    body["observations"] = rows
    return json.dumps(body, separators=(",", ":")) + "\n"


def publication(rnd, seed, index, activities, transactions, book):
    parts = [
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<iati-activities version="2.03" generated-datetime="2026-01-01T00:00:00Z">\n'
    ]
    for a in range(activities):
        ident = "XM-DEMO-S%d-F%03d-A%05d" % (seed, index, a)
        default = rnd.choice(CURRENCIES[:4])
        codes = rnd.sample(COUNTRIES, rnd.choice([1, 1, 1, 2, 2, 3]))
        shares = rnd.choice(SPLITS[len(codes)])
        region = len(codes) > 1 and rnd.random() < 0.15
        sectors = rnd.sample(SECTORS, rnd.choice([1, 1, 2, 2, 3]))
        sector_shares = rnd.choice(SPLITS[len(sectors)])
        humanitarian = ' humanitarian="1"' if rnd.random() < 0.1 else ""
        start = EPOCH + datetime.timedelta(days=rnd.randrange(0, 365 * 4))
        p = [
            '  <iati-activity default-currency="%s" xml:lang="en"%s last-updated-datetime="2026-01-01T00:00:00Z">\n'
            % (default, humanitarian),
            "    <iati-identifier>%s</iati-identifier>\n" % ident,
            '    <reporting-org ref="XM-DEMO" type="21"><narrative>Synthetic example</narrative></reporting-org>\n',
            "    <title><narrative>Synthetic activity %s</narrative></title>\n" % ident,
            "    <description><narrative>Synthetic description %s</narrative></description>\n" % ident,
            '    <participating-org ref="XM-DEMO" role="1" type="21"><narrative>Synthetic example</narrative></participating-org>\n',
            '    <participating-org ref="XM-IMPL-%d" role="4" type="22"><narrative>Synthetic implementer %d</narrative></participating-org>\n'
            % (a % 7, a % 7),
            '    <activity-status code="2"/>\n',
            '    <activity-date type="1" iso-date="%s"/>\n' % start.isoformat(),
        ]
        for i, (code, share) in enumerate(zip(codes, shares)):
            if region and i == len(codes) - 1:
                codes[i] = "298"
                p.append('    <recipient-region code="298" vocabulary="1" percentage="%d"/>\n' % share)
            else:
                p.append('    <recipient-country code="%s" percentage="%d"/>\n' % (code, share))
        for code, share in zip(sectors, sector_shares):
            p.append('    <sector vocabulary="1" code="%s" percentage="%d"/>\n' % (code, share))
        p.append(
            '    <default-flow-type code="10"/>\n    <default-finance-type code="110"/>\n'
            '    <default-aid-type code="C01" vocabulary="1"/>\n'
        )
        if a % 4 == 0:
            for kind, year in ((1, start.year), (2, start.year + 1)):
                p.append(
                    '    <budget type="%d" status="2"><period-start iso-date="%d-01-01"/>'
                    '<period-end iso-date="%d-12-31"/><value value-date="%d-01-01">%d</value></budget>\n'
                    % (kind, year, year, year, rnd.randrange(10000, 900000))
                )
        for _ in range(transactions):
            day = start + datetime.timedelta(days=rnd.randrange(0, 365 * 5))
            value_day = day - datetime.timedelta(days=rnd.randrange(0, 46))
            cents = rnd.randrange(100, 2500000)
            if rnd.random() < 0.03:
                cents = -cents
            amount = "%s%d.%02d" % ("-" if cents < 0 else "", abs(cents) // 100, abs(cents) % 100)
            explicit = rnd.choice(CURRENCIES) if rnd.random() < 0.35 else None
            code = rnd.choice(TYPES)
            p.append(
                '    <transaction><transaction-type code="%s"/><transaction-date iso-date="%s"/>'
                '<value%s value-date="%s">%s</value></transaction>\n'
                % (code, day.isoformat(), ' currency="%s"' % explicit if explicit else "", value_day.isoformat(), amount)
            )
            currency, year, value = explicit or default, str(day.year), decimal.Decimal(amount)
            dollars = value / rate(currency, value_day.year, value_day.month)
            for name, key, add in (
                ("totals", (code, year, currency), value),
                ("converted", (code, year, "USD"), dollars),
            ):
                slot = book[name][key]
                slot[0] += 1
                slot[1] += add
            for place, share in zip(codes, shares):
                book["recipients"][(code, year, place, currency)][1] += value * share / 100
                book["converted_recipients"][(code, year, place)][1] += dollars * share / 100
        p.append("  </iati-activity>\n")
        parts.append("".join(p))
    parts.append("</iati-activities>\n")
    return "".join(parts).encode("utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("out", type=Path)
    parser.add_argument("--files", type=int, default=20)
    parser.add_argument("--activities", type=int, default=250)
    parser.add_argument("--transactions", type=int, default=20)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--revise", default="", help="comma separated file numbers to regenerate")
    args = parser.parse_args()
    revised = {int(n) for n in args.revise.split(",") if n}
    decimal.getcontext().prec = 60
    args.out.mkdir(parents=True, exist_ok=True)
    book = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, decimal.Decimal(0)]))
    sums, size = [], 0
    for index in range(args.files):
        rnd = random.Random(f"{args.seed}/{index}/{int(index in revised)}")
        data = publication(rnd, args.seed, index, args.activities, args.transactions, book)
        name = "synthetic-s%d-%03d.xml" % (args.seed, index)
        (args.out / name).write_bytes(data)
        sums.append("%s  %s\n" % (hashlib.sha256(data).hexdigest(), name))
        size += len(data)
    (args.out / "SHA256SUMS").write_text("".join(sums))
    # The rate snapshot sits beside the corpus directory so that a tool given the
    # directory reads publications only.
    rates = snapshot()
    args.out.with_name(args.out.name + "-rates.json").write_text(rates)

    def section(name, columns, counted, places=None):
        rows = []
        for key, (n, v) in sorted(book[name].items()):
            row = dict(zip(columns, key))
            if counted:
                row["transactions"] = n
            row["amount"] = format(v if places is None else round(v, places), "f")
            rows.append(row)
        return rows
    expected = {
        "generator": "benchmarks/synthetic.py",
        "arguments": {
            k: getattr(args, k) for k in ("files", "activities", "transactions", "seed", "revise")
        },
        "files": args.files,
        "activities": args.files * args.activities,
        "transactions": args.files * args.activities * args.transactions,
        "bytes": size,
        "corpus_sha256": hashlib.sha256("".join(sums).encode()).hexdigest(),
        "rates_sha256": hashlib.sha256(rates.encode()).hexdigest(),
        "totals": section("totals", ("type", "year", "currency"), True),
        "recipients": section("recipients", ("type", "year", "code", "currency"), False),
        "converted": section("converted", ("type", "year", "currency"), True, 12),
        "converted_recipients": section("converted_recipients", ("type", "year", "code"), False, 12),
    }
    (args.out / "expected.json").write_text(json.dumps(expected, indent=1) + "\n")
    print(
        "files=%d activities=%d transactions=%d bytes=%d corpus_sha256=%s"
        % (args.files, expected["activities"], expected["transactions"], size, expected["corpus_sha256"])
    )


if __name__ == "__main__":
    main()
