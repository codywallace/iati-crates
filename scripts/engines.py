"""Run what `iati sql` writes on DuckDB and PostgreSQL against answers worked out here.

    python3 -B scripts/engines.py --iati target/dist/iati
    python3 -B scripts/engines.py --iati target/dist/iati --duckdb duckdb --psql psql --postgres 'dbname=scratch'

Every expected answer is calculated in this file from the XML with the standard
library: the bundled sample, and a harder publication written below. The
command's own answer from the XML, the statement it writes for DuckDB and the
one it writes for PostgreSQL must each equal it, row for row and in the same
order. The script then checks what happens around the query: a load that is
repeated, a script that is older than the dataset, a damaged file and a table
that belongs to someone else.

  --iati PATH       the executable under test
  --duckdb PATH     also pipe each script into the DuckDB program
  --psql PATH       psql, for PostgreSQL. Default: psql
  --postgres INFO   connection string of a scratch database. Schemas named
                    iati_engines_* are created there and dropped again

Needs the duckdb Python module. Nothing is downloaded.
"""

import argparse
import csv
import io
import itertools
import json
import os
import shutil
import subprocess
import sys
import tempfile
from datetime import date
from decimal import Decimal
from fractions import Fraction
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
SAMPLES = ROOT / "crates/iati-cli/samples"
TABLES = ("activities", "allocations", "recipients", "sectors", "transactions")
# What the brief for the first query expects: disbursements in the bundled sample
# by reporting year and currency, covering nine signed transactions.
FIRST_ANSWER = [
    ("3", "2017", "CNY", 2, Decimal("350070")),
    ("3", "2017", "GBP", 1, Decimal("800")),
    ("3", "2019", "USD", 1, Decimal("75")),
    ("3", "2020", "GBP", 2, Decimal("200")),
    ("3", "2020", "USD", 3, Decimal("460")),
]

# A publication that is harder than the sample. Each activity stays inside what the
# sharing policy decides without a choice between code lists:
#   A  countries and a region at 50, 30 and 20 per cent, two sectors at 12.5 and 87.5,
#      a refund, a quarter boundary and type codes 11 and 2, which order as numbers.
#      Seven units of the twelfth place cannot be divided evenly, so the answer shows
#      which rule was applied to the parts
#   B  no currency anywhere, recipients that total 80 per cent and stay unresolved,
#      one sector at 100 per cent whose code is published with a trailing space
#   C  nothing declared on the activity. One payment names its own region and
#      sector, one its own country. A type code with a trailing space, one that
#      is no number, a currency without rates and a value date before the rates
EDGE = """<iati-activities version="2.03">
  <iati-activity default-currency="USD" xml:lang="en">
    <iati-identifier>XM-EDGE-A</iati-identifier>
    <reporting-org ref="XM-EDGE" type="21"><narrative>Synthetic example</narrative></reporting-org>
    <title><narrative>Synthetic example A</narrative></title>
    <description><narrative>Synthetic example</narrative></description>
    <participating-org ref="XM-EDGE" role="1"><narrative>Synthetic example</narrative></participating-org>
    <activity-status code="2"/>
    <activity-date type="1" iso-date="2019-01-01"/>
    <recipient-country code="KE" percentage="50"/>
    <recipient-country code="TZ" percentage="30"/>
    <recipient-region code="298" percentage="20"/>
    <sector code="11110" percentage="12.5"/>
    <sector vocabulary="1" code="12220" percentage="87.5"/>
    <transaction>
      <transaction-type code="3"/>
      <transaction-date iso-date="2020-03-31"/>
      <value value-date="2020-03-31">1000.40</value>
    </transaction>
    <transaction>
      <transaction-type code="3"/>
      <transaction-date iso-date="2020-04-01"/>
      <value value-date="2020-04-01">-0.80</value>
    </transaction>
    <transaction>
      <transaction-type code="11"/>
      <transaction-date iso-date="2019-12-31"/>
      <value currency="GBP" value-date="2016-05-10">800</value>
    </transaction>
    <transaction>
      <transaction-type code="2"/>
      <transaction-date iso-date="2020-10-15"/>
      <value value-date="2020-10-15">5</value>
    </transaction>
    <transaction>
      <transaction-type code="3"/>
      <transaction-date iso-date="2020-07-01"/>
      <value value-date="2020-07-01">0.000000000007</value>
    </transaction>
  </iati-activity>
  <iati-activity xml:lang="en">
    <iati-identifier>XM-EDGE-B</iati-identifier>
    <reporting-org ref="XM-EDGE" type="21"><narrative>Synthetic example</narrative></reporting-org>
    <title><narrative>Synthetic example B</narrative></title>
    <description><narrative>Synthetic example</narrative></description>
    <participating-org ref="XM-EDGE" role="1"><narrative>Synthetic example</narrative></participating-org>
    <activity-status code="2"/>
    <activity-date type="1" iso-date="2019-01-01"/>
    <recipient-country code="KE" percentage="40"/>
    <recipient-country code="TZ" percentage="40"/>
    <sector vocabulary="2" code="111 " percentage="100"/>
    <transaction>
      <transaction-type code="3"/>
      <transaction-date iso-date="2020-01-15"/>
      <value value-date="2020-01-15">7.25</value>
    </transaction>
  </iati-activity>
  <iati-activity default-currency="EUR" xml:lang="en">
    <iati-identifier>XM-EDGE-C</iati-identifier>
    <reporting-org ref="XM-EDGE" type="21"><narrative>Synthetic example</narrative></reporting-org>
    <title><narrative>Synthetic example C</narrative></title>
    <description><narrative>Synthetic example</narrative></description>
    <participating-org ref="XM-EDGE" role="1"><narrative>Synthetic example</narrative></participating-org>
    <activity-status code="2"/>
    <activity-date type="1" iso-date="2019-01-01"/>
    <transaction>
      <transaction-type code="3 "/>
      <transaction-date iso-date="2020-02-29"/>
      <value value-date="2020-02-29">10</value>
    </transaction>
    <transaction>
      <transaction-type code="A"/>
      <transaction-date iso-date="2020-02-29"/>
      <value currency="USD" value-date="2020-02-29">1.5</value>
      <sector vocabulary="2" code="151"/>
      <recipient-region vocabulary="99" code="X1"/>
    </transaction>
    <transaction>
      <transaction-type code="3"/>
      <transaction-date iso-date="2020-12-31"/>
      <value currency="CNY" value-date="2016-01-20">700</value>
      <recipient-country code="MW"/>
    </transaction>
    <transaction>
      <transaction-type code="3"/>
      <transaction-date iso-date="2021-01-01"/>
      <value currency="NGN" value-date="2015-06-01">12345.67</value>
    </transaction>
  </iati-activity>
</iati-activities>
"""
STORED = Decimal(1).scaleb(-12)  # Amounts are stored to twelve places.


class Failure(Exception):
    pass


def check(condition, message):
    if not condition:
        raise Failure(message)


# The answer worked out from the XML.


def shares(transaction, activity, names, trim):
    """The parts of one transaction as (code, vocabulary, basis, share of the amount)."""

    def read(text):
        return text.strip() if trim and text is not None else text

    def part(element, share):
        vocabulary = None
        if element.tag != "recipient-country":
            vocabulary = read(element.get("vocabulary")) or "1"
        return read(element.get("code")), vocabulary, None, share

    own = [e for e in transaction if e.tag in names]
    if own:
        check(len(own) == 1, "this calculation covers one declaration on a transaction")
        return [part(own[0], Fraction(1))]
    declared = [e for e in activity if e.tag in names]
    if not declared:
        return [(None, None, "undeclared", Fraction(1))]
    lists = {read(e.get("vocabulary")) or "1" for e in declared if e.tag != "recipient-country"}
    check(len(lists) <= 1, "this calculation covers one code list on an activity")
    unresolved = [(None, None, "unresolved", Fraction(1))]
    if len(declared) == 1:
        percentage = declared[0].get("percentage")
        whole = percentage is None or Fraction(Decimal(percentage)) == 100
        return [part(declared[0], Fraction(1))] if whole else unresolved
    if any(e.get("percentage") is None for e in declared):
        return unresolved
    percentages = [Fraction(Decimal(e.get("percentage"))) for e in declared]
    if sum(percentages) != 100:
        return unresolved
    return [part(e, p / 100) for e, p in zip(declared, percentages) if p]


def flows(paths, trim=False):
    """Every transaction of the activity files, in published order."""
    found = []
    for path in sorted(paths):
        root = ElementTree.parse(path).getroot()
        if root.tag != "iati-activities":
            continue
        for a, activity in enumerate(root.findall("iati-activity"), 1):
            for t, transaction in enumerate(activity.findall("transaction"), 1):
                value = transaction.find("value")
                kind = transaction.find("transaction-type").get("code")
                found.append(
                    {
                        "key": (path.name, a, t),
                        "type": kind.strip() if trim else kind,
                        "date": date.fromisoformat(transaction.find("transaction-date").get("iso-date")),
                        "value_date": date.fromisoformat(value.get("value-date")),
                        "currency": value.get("currency") or activity.get("default-currency"),
                        "amount": Fraction(Decimal(value.text.strip())),
                        "recipient": shares(
                            transaction, activity, ("recipient-country", "recipient-region"), trim
                        ),
                        "sector": shares(transaction, activity, ("sector",), trim),
                    }
                )
    return found


def monthly(path):
    """Units of each currency for one US dollar, by the month of the value date."""
    found = {}
    for o in json.loads(path.read_text(encoding="utf-8"))["observations"]:
        check(o["direction"] == "UnitsPerUsd", "this calculation reads rates per US dollar")
        found[(o["currency"], o["period"]["year"], o["period"]["month"])] = Fraction(Decimal(o["rate"]))
    return found


def dollars(flow, rates):
    if flow["currency"] == "USD":
        return flow["amount"]
    rate = rates.get((flow["currency"], flow["value_date"].year, flow["value_date"].month))
    if rate is None:
        return None
    # The quotient is rounded once, from the exact fraction: twelve places, halves to even.
    units = flow["amount"] / rate / Fraction(STORED)
    whole, rest = divmod(units.numerator, units.denominator)
    if 2 * rest > units.denominator or (2 * rest == units.denominator and whole % 2):
        whole += 1
    return whole * Fraction(STORED)


def label(period, day):
    return {
        "all": None,
        "year": f"{day.year:04}",
        "quarter": f"{day.year:04}-Q{(day.month + 2) // 3}",
        "month": f"{day.year:04}-{day.month:02}",
    }[period]


def order(row):
    """Type codes of one to nine digits as numbers, other text last. Then each field, an absent one first."""
    kind = row[0]
    number = int(kind) if kind.isascii() and kind.isdigit() and len(kind) <= 9 else None
    fields = tuple((value is not None, value or "") for value in row[:-2])
    return (number is None, number or 0, fields)


def expected(found, only=None, period="year", by=None, rates=None):
    """Rows of (type, period, code, vocabulary, basis, currency, transactions, amount)."""
    groups = {}
    for flow in found:
        if only is not None and flow["type"] != only:
            continue
        amount, currency = flow["amount"], flow["currency"]
        if rates is not None:
            amount, currency = dollars(flow, rates), "USD"
            if amount is None:
                continue
        parts = flow[by] if by else [(None, None, None, Fraction(1))]
        # The documented rule for a divided amount: in units of the twelfth place each
        # part is cut off towards zero, and the last part takes what is left over.
        units = amount / Fraction(STORED)
        check(units.denominator == 1, f"{flow['key']}: {amount} has more than twelve places")
        pieces = [int(units * share) for _, _, _, share in parts[:-1]]
        pieces.append(int(units) - sum(pieces))
        seen = set()
        for (code, vocabulary, basis, _), piece in zip(parts, pieces, strict=True):
            key = (flow["type"], label(period, flow["date"]), code, vocabulary, basis, currency)
            count, held = groups.get(key, (0, Fraction(0)))
            groups[key] = (count + (key not in seen), held + piece * Fraction(STORED))
            seen.add(key)
    rows = [(*key, count, Decimal(total.numerator) / Decimal(total.denominator)) for key, (count, total) in groups.items()]
    return sorted(rows, key=order)


# The answers of the command and of the engines.

NAMES = {"type": 0, "type_code": 0, "period": 1, "recipient": 2, "sector": 2, "code": 2,
         "vocabulary": 3, "basis": 4, "currency": 5, "transactions": 6, "amount": 7}


def table(text):
    """CSV with a header, as rows of the eight fields. A field the answer leaves out is absent."""
    rows = list(csv.reader(io.StringIO(text)))
    check(rows, "no header")
    places = [NAMES[name] for name in rows[0]]
    found = []
    for row in rows[1:]:
        full = [None] * 8
        for place, value in zip(places, row, strict=True):
            full[place] = value if value != "" else None
        full[6], full[7] = int(full[6]), Decimal(full[7])
        found.append(tuple(full))
    return found


def run(arguments, stdin=None, env=None, expect=0):
    done = subprocess.run(arguments, input=stdin, capture_output=True, text=True, env=env, check=False)
    if expect is not None and done.returncode != expect:
        raise Failure(
            f"{' '.join(map(str, arguments[:4]))} ... exited {done.returncode}, expected {expect}\n"
            f"{done.stderr.strip()[-2000:]}"
        )
    return done


class Engines:
    def __init__(self, args, home):
        self.iati = str(Path(args.iati).resolve())
        self.duckdb = shutil.which(args.duckdb) if args.duckdb else None
        check(not args.duckdb or self.duckdb, f"{args.duckdb}: no such program")
        self.postgres = args.postgres
        self.psql = shutil.which(args.psql) if args.postgres else None
        check(not args.postgres or self.psql, f"{args.psql}: no such program")
        # A program that reads its own settings must not read the user's.
        self.env = {"PATH": os.environ.get("PATH", ""), "HOME": str(home), "DUCKDB_AGENT_MODE": "0"}
        for name in ("SYSTEMROOT", "TEMP", "TMP", "LANG"):
            if name in os.environ:
                self.env[name] = os.environ[name]
        self.schemas = []

    def command(self, *arguments, expect=0):
        return run([self.iati, *arguments], expect=expect)

    def script(self, dataset, dialect, question=None, extra=()):
        arguments = ["sql", str(dataset), "--dialect", dialect, *extra]
        if dialect == "postgres":
            arguments += ["--program", self.iati]
        if question is not None:
            arguments += ["--totals", *question]
        return self.command(*arguments).stdout

    def module(self, script):
        import duckdb

        con = duckdb.connect(":memory:")
        try:
            result = con.execute(script)
            names = [d[0] for d in result.description]
            places = [NAMES[name] for name in names]
            found = []
            for row in result.fetchall():
                full = [None] * 8
                for place, value in zip(places, row, strict=True):
                    full[place] = value
                found.append(tuple(full))
            return found
        finally:
            con.close()

    def program(self, script):
        done = run([self.duckdb, "-no-init", "-bail", "-csv", "-nullvalue", ""], stdin=script, env=self.env)
        return table(done.stdout)

    def psql_run(self, script, expect=0):
        arguments = [self.psql, "-X", "-q", "--csv", "-v", "ON_ERROR_STOP=1", "-d", self.postgres]
        return run(arguments, stdin=script, env=self.env, expect=expect)

    def query(self, statement):
        return list(csv.reader(io.StringIO(self.psql_run(statement).stdout)))[1:]

    def schema(self, name):
        name = f"iati_engines_{os.getpid()}_{name}"
        self.schemas.append(name)
        return name

    def close(self):
        if self.postgres and self.schemas:
            dropped = "".join(f'DROP SCHEMA IF EXISTS "{name}" CASCADE;\n' for name in self.schemas)
            self.psql_run(dropped)


def questions():
    for only, period, by in itertools.product((None, "3", "3 ", "A"), ("year", "quarter", "month", "all"), (None, "recipient", "sector")):
        flags = ["--period", period]
        if only is not None:
            flags += ["--type", only]
        if by:
            flags += ["--by", by]
        yield (only, period, by), flags


def compare(name, found, wanted):
    if found != wanted:
        lines = [f"{name}: the answer differs from the one worked out from the XML"]
        lines += [f"  expected {row}" for row in wanted if row not in found]
        lines += [f"  found    {row}" for row in found if row not in wanted]
        if sorted(map(repr, found)) == sorted(map(repr, wanted)):
            lines.append("  the rows are the same and their order differs")
        raise Failure("\n".join(lines))


def answers(engines, inputs, dataset, found, rates, schema, pricing=(), asked=0):
    """Ask every question of the XML reader and of each engine."""
    target = ["--to", "USD"] if rates is not None else []
    for (only, period, by), flags in questions():
        wanted = expected(found, only, period, by, rates)
        name = f"{dataset.name} {' '.join(flags + target)}"
        reader = engines.command("totals", str(inputs), "--format", "csv", *flags, *pricing)
        compare(f"iati totals {name}", table(reader.stdout), wanted)
        script = engines.script(dataset, "duckdb", flags + target)
        compare(f"DuckDB module {name}", engines.module(script), wanted)
        if engines.duckdb:
            compare(f"DuckDB program {name}", engines.program(script), wanted)
        if engines.postgres:
            # The tables were loaded once. Only the question is sent.
            statement = engines.script(dataset, "postgres", flags + target, ["--schema", schema])
            question = statement[statement.index("SET search_path TO") :]
            compare(f"PostgreSQL {name}", table(engines.psql_run(question).stdout), wanted)
        asked += 1
    return asked


def counts(engines, schema):
    rows = engines.query(
        "".join(f"SELECT '{t}', count(*) FROM \"{schema}\".\"{t}\"\nUNION ALL\n" for t in TABLES)[:-11]
        + " ORDER BY 1;"
    )
    return {name: int(count) for name, count in rows}


def comments(engines, schema):
    rows = engines.query(
        "SELECT c.relname, obj_description(c.oid, 'pg_class') FROM pg_class c JOIN pg_namespace n"
        f" ON n.oid = c.relnamespace WHERE n.nspname = '{schema}' AND c.relkind = 'r' ORDER BY 1;"
    )
    return dict(rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--iati", required=True)
    parser.add_argument("--duckdb")
    parser.add_argument("--psql", default="psql")
    parser.add_argument("--postgres")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="iati-engines-") as tmp:
        tmp = Path(tmp).resolve()
        engines = Engines(args, tmp)
        try:
            report = checks(engines, tmp)
        except Failure as failure:
            sys.exit(f"engines: {failure}")
        finally:
            engines.close()
    print(". ".join(report) + ".")


def checks(engines, tmp):
    report = []
    # The sample the command writes is the sample these answers were worked out from.
    demo = tmp / "sample-in"
    engines.command("sample", str(demo))
    for path in sorted(SAMPLES.iterdir()):
        check((demo / path.name).read_bytes() == path.read_bytes(), f"{path.name}: iati sample wrote other bytes")
    activity_files = [p for p in demo.glob("*.xml")]
    sample = flows(activity_files)
    first = [(t, p, c, n, a) for t, p, _, _, _, c, n, a in expected(sample, only="3")]
    check(first == FIRST_ANSWER, f"the sample answer worked out here is {first}")
    check(sum(n for *_, n, _ in first) == 9, "the first answer covers nine transactions")
    rates = monthly(demo / "rates.json")

    edge = tmp / "edge-in"
    edge.mkdir()
    (edge / "edge.xml").write_text(EDGE, encoding="utf-8")
    shutil.copy(demo / "shared-countries.xml", edge / "shared-countries.xml")
    edge_files = list(edge.glob("*.xml"))
    pricing = ["--to", "USD", "--rates", str(demo / "rates.json")]

    cases = [
        # name, inputs, files, policy flags, trimmed, priced
        ("sample", demo, activity_files, [], False, False),
        ("sample-usd", demo, activity_files, [], False, True),
        ("edge", edge, edge_files, [], False, False),
        ("edge-usd", edge, edge_files, [], False, True),
        ("edge-trimmed", edge, edge_files, ["--codes", "trimmed"], True, False),
        ("edge-trimmed-usd", edge, edge_files, ["--codes", "trimmed"], True, True),
    ]
    asked = 0
    datasets = {}
    for name, inputs, files, policy, trim, priced in cases:
        dataset = tmp / name
        engines.command("export", str(inputs), "--out", str(dataset), *policy, *(pricing if priced else []))
        engines.command("verify", str(dataset))
        datasets[name] = dataset
        schema = None
        if engines.postgres:
            schema = engines.schema(name.replace("-", "_"))
            engines.psql_run(engines.script(dataset, "postgres", extra=["--schema", schema]))
        asked = answers(
            engines,
            inputs,
            dataset,
            flows(files, trim),
            rates if priced else None,
            schema,
            pricing=policy + (pricing if priced else []),
            asked=asked,
        )
    # A converted answer leaves out what has no rate, and says so nowhere else.
    left_out = [f for f in flows(edge_files) if dollars(f, rates) is None]
    check(len(left_out) == 3, f"three payments of the harder publication have no rate, found {len(left_out)}")
    using = ["the XML reader", "DuckDB"] + (["the DuckDB program"] if engines.duckdb else [])
    using += ["PostgreSQL"] if engines.postgres else []
    report.append(f"{asked} questions of {len(cases)} datasets answered alike by {', '.join(using)}")

    report += duckdb_views(engines, tmp, datasets["sample"], demo)
    if engines.postgres:
        report += postgres_loads(engines, tmp, demo)
    return report


def duckdb_views(engines, tmp, dataset, demo):
    """Views follow one export. They never show part of another."""
    import duckdb

    def total(script):
        con = duckdb.connect(":memory:")
        try:
            con.execute(script)
            found = {t: con.execute(f'SELECT count(*) FROM "{t}"').fetchone()[0] for t in TABLES}
            return found, con.execute("SELECT sum(amount) FROM transactions").fetchone()[0]
        finally:
            con.close()

    manifest = json.loads((dataset / "manifest.json").read_text(encoding="utf-8"))
    views = engines.script(dataset, "duckdb")
    rows, amount = total(views)
    check(rows == {t: manifest["tables"][t]["rows"] for t in TABLES}, f"the views hold {rows}")
    check("*.parquet" not in views, "a view finds its files by a pattern")
    # A table without rows has no files and is still a table.
    plain = tmp / "plain-in"
    plain.mkdir()
    shutil.copy(demo / "value-dates.xml", plain / "value-dates.xml")
    engines.command("export", str(plain), "--out", str(tmp / "plain"))
    empty, _ = total(engines.script(tmp / "plain", "duckdb"))
    check(empty["allocations"] == 0 and empty["transactions"] == 3, f"the plain export holds {empty}")

    # The dataset moves on. The old views keep the old export while its files are
    # retained, and never a mixture.
    work = tmp / "moving-in"
    shutil.copytree(demo, work)
    moving = tmp / "moving"
    engines.command("export", str(work), "--out", str(moving))
    before_views = engines.script(moving, "duckdb")
    before = total(before_views)
    text = (work / "shared-countries.xml").read_text(encoding="utf-8")
    (work / "shared-countries.xml").write_text(text.replace(">500<", ">501<"), encoding="utf-8")
    engines.command("export", str(work), "--out", str(moving))
    check(total(before_views) == before, "views written before an export changed while its files were retained")
    after = total(engines.script(moving, "duckdb"))
    check(after[1] == before[1] + 1, f"the new views total {after[1]}, expected {before[1] + 1}")
    # Once the old files are gone the old views fail. They do not answer from what is left.
    engines.command("export", str(work), "--out", str(moving), "--retain", "0")
    try:
        total(before_views)
    except duckdb.Error:
        pass
    else:
        raise Failure("views of a removed export still answered")
    check(total(engines.script(moving, "duckdb")) == after, "the current views changed without an export")
    return ["DuckDB views follow one export through a later export and its clean-up"]


def postgres_loads(engines, tmp, demo):
    work = tmp / "load-in"
    shutil.copytree(demo, work)
    dataset = tmp / "load"
    engines.command("export", str(work), "--out", str(dataset), "--full")
    schema = engines.schema("load")
    load = engines.script(dataset, "postgres", extra=["--schema", schema, "--keys"])
    manifest = json.loads((dataset / "manifest.json").read_text(encoding="utf-8"))
    wanted = {t: manifest["tables"][t]["rows"] for t in TABLES}

    def state():
        total = engines.query(f'SELECT sum(amount), count(*) FROM "{schema}".transactions;')[0]
        return counts(engines, schema), total, comments(engines, schema)

    engines.psql_run(load)
    first = state()
    check(first[0] == wanted, f"PostgreSQL holds {first[0]}, the manifest records {wanted}")
    full = engines.query(f'SELECT count(*) FROM "{schema}".nodes;')[0][0]
    check(int(full) == manifest["tables"]["nodes"]["rows"], "the full-model tables were not loaded whole")
    # A second load replaces the rows. Nothing is doubled.
    engines.psql_run(load)
    check(state() == first, "loading the same export again changed PostgreSQL")
    keys = engines.query(
        "SELECT count(*) FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace"
        f" WHERE n.nspname = '{schema}' AND c.contype = 'p';"
    )[0][0]
    check(int(keys) >= 4, f"{keys} primary keys were created")
    duplicate = engines.psql_run(
        f'INSERT INTO "{schema}".transactions SELECT * FROM "{schema}".transactions LIMIT 1;', expect=None
    )
    check(duplicate.returncode != 0 and "duplicate key" in duplicate.stderr, "a repeated transaction was accepted")

    # The dataset is exported again. A script written before that names the old
    # export, so it stops and the tables keep what they held.
    text = (work / "shared-countries.xml").read_text(encoding="utf-8")
    (work / "shared-countries.xml").write_text(text.replace(">500<", ">501<"), encoding="utf-8")
    engines.command("export", str(work), "--out", str(dataset), "--full")
    stale = engines.psql_run(load, expect=None)
    check(stale.returncode != 0, "a script older than the dataset was accepted")
    check("exported again" in stale.stderr, f"the refusal does not say why: {stale.stderr.strip()[-400:]}")
    check(state() == first, "a refused load changed PostgreSQL")

    # A damaged file fails its table after other tables were copied. The whole load is undone.
    current = engines.script(dataset, "postgres", extra=["--schema", schema, "--keys"])
    listed = json.loads((dataset / "manifest.json").read_text(encoding="utf-8"))["tables"]["transactions"]["files"]
    victim = dataset / listed[-1]
    kept = victim.read_bytes()
    victim.write_bytes(kept[: len(kept) // 2])
    damaged = engines.psql_run(current, expect=None)
    check(damaged.returncode != 0, "a load from a damaged file was accepted")
    check(state() == first, "a failed load left rows behind")
    victim.write_bytes(kept)
    engines.psql_run(current)
    second = state()
    check(second[1] == [str(Decimal(first[1][0]) + 1), first[1][1]], f"the new export totals {second[1]}")
    check(second[2] != first[2], "the tables do not name the export they were loaded from")

    # A table of the same name that this command did not load is never replaced.
    other = engines.schema("theirs")
    engines.psql_run(f'CREATE SCHEMA "{other}"; CREATE TABLE "{other}".transactions (kept integer);'
                     f'INSERT INTO "{other}".transactions VALUES (7);')
    refused = engines.psql_run(engines.script(dataset, "postgres", extra=["--schema", other]), expect=None)
    check(refused.returncode != 0 and "was not loaded by iati sql" in refused.stderr, "another table was replaced")
    check(engines.query(f'SELECT kept FROM "{other}".transactions;') == [["7"]], "another table was changed")
    return ["PostgreSQL loads replace whole exports and change nothing when a step fails"]


if __name__ == "__main__":
    main()
