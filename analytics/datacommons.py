"""Shape an `iati export` dataset as Data Commons observations and join a pinned observation, offline.

    python analytics/datacommons.py iati-data target/observations
    python analytics/datacommons.py iati-data target/observations --sample

An experimental prototype. It needs duckdb and makes no network request. Nothing
is uploaded or submitted. The destination must be a new directory.

Each transaction is already divided once among its recipients in the dataset's
recipients table, so a payment shared by two countries is never counted in full
for both. This script totals those parts by recipient country, reporting year
and currency, maps ISO country codes to Data Commons places through the checked
table in analytics/datacommons/places.csv and writes:

  observations.csv, observations.parquet   one row per place, variable, year and unit
  excluded.csv                             amounts with no country: regions, unattributed, unknown codes
  observations.metadata.json               definitions, method, source revision, coverage, provenance
  observations.tmcf, nodes.mcf             the same rows described for the Data Commons import tool
  comparison.csv                           IATI and pinned observations for the same place, year and unit

The variable identifiers are local to this prototype. Data Commons defines no
IATI variable, so none of these names is an official definition. A Data Commons
variable is identified by its properties, so each reported currency has its own
variable, constrained by that currency, beside one total converted to US dollars.

  --type CODE     transaction type to total, default 3 for disbursements
  --pinned FILE   pinned observations to join, default analytics/datacommons/kenya-2020.json
  --sample        also require the known answers for the bundled sample
"""

import argparse
import csv
import hashlib
import json
import sys
from decimal import Decimal
from pathlib import Path

HERE = Path(__file__).resolve().parent / "datacommons"
# Amounts in every currency converted to US dollars. The reported amounts in one
# currency use this name followed by an underscore and its ISO 4217 code.
CONVERTED = "iatiCratesPrototype/NetFlow_ReportedToIATI"
KEY = "snapshot, dataset, activity_ordinal, transaction_ordinal"


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def text(value):
    return format(Decimal(value).normalize(), "f")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("dataset", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--type", default="3")
    parser.add_argument("--pinned", type=Path, default=HERE / "kenya-2020.json")
    parser.add_argument("--sample", action="store_true")
    args = parser.parse_args()
    import duckdb

    root = args.dataset
    if not (root / "manifest.json").is_file():
        sys.exit(f"{root}: no manifest.json. Give the directory written by iati export")
    found = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    if found.get("format") != "iati-dataset/v2":
        sys.exit(f"{root}: manifest.json is not an iati-dataset/v2 manifest. Export again with iati 0.3 or later")
    # The files of one export, as `iati files` lists them. The directories can hold
    # files of earlier exports as well, so they are never listed instead.
    files = {
        table: [str(root / path) for path in found["tables"][table]["files"]]
        for table in ("transactions", "recipients")
    }
    if not files["recipients"]:
        sys.exit(f"{root}: the dataset holds no recipient shares")
    args.out.mkdir(parents=True, exist_ok=False)
    con = duckdb.connect(":memory:")
    for table, listed in files.items():
        names = ", ".join("'" + f.replace("'", "''") + "'" for f in listed)
        con.execute(f"CREATE VIEW {table} AS FROM read_parquet([{names}])")
    con.execute(
        "CREATE TABLE places AS FROM read_csv(?, header = true, all_varchar = true)",
        [str(HERE / "places.csv")],
    )
    if con.execute("SELECT count(*) - count(DISTINCT iati_code) FROM places").fetchone()[0]:
        sys.exit("places.csv maps one code to several places")

    # One row per recipient, year and currency. Nothing is dropped: each row is either
    # mapped to a place or kept with the reason it has none.
    con.execute(
        f"""
        CREATE TABLE grouped AS
        SELECT r.dimension, r.code, p.dcid AS entity,
               CASE WHEN r.code IS NULL THEN r.basis
                    WHEN r.dimension = 'recipient-region' THEN 'region'
                    WHEN p.dcid IS NULL THEN 'unknown-country-code'
                    ELSE 'mapped' END AS outcome,
               year(r.transaction_date) AS year, r.currency,
               count(DISTINCT ({KEY})) AS transactions,
               sum(r.amount) AS amount,
               sum(r.converted_amount) AS converted,
               count(*) FILTER (r.converted_amount IS NULL) AS unpriced
        FROM recipients AS r
        LEFT JOIN places AS p ON r.dimension = 'recipient-country' AND r.code = p.iati_code
        WHERE r.type_code = ?
        GROUP BY ALL
        """,
        [args.type],
    )
    # The parts must add back to the transactions they came from, currency by currency.
    whole = con.execute(
        "SELECT currency, sum(amount) FROM transactions WHERE type_code = ? GROUP BY ALL", [args.type]
    ).fetchall()
    parts = con.execute("SELECT currency, sum(amount) FROM grouped GROUP BY ALL").fetchall()
    if sorted(whole, key=str) != sorted(parts, key=str):
        sys.exit("Recipient shares do not add up to the transactions")

    target = (found["settings"].get("valuation") or {}).get("target")
    con.execute("CREATE TABLE units AS SELECT * FROM (VALUES ('USD', 'USDollar')) AS u(currency, unit)")
    con.execute(
        f"""
        CREATE TABLE observations AS
        SELECT entity, '{CONVERTED}_' || g.currency AS variable, CAST(year AS VARCHAR) AS date,
               amount AS value, coalesce(u.unit, g.currency) AS unit, 'P1Y' AS observationPeriod,
               code AS recipient_iso2, g.currency AS currency_iso4217, transactions
        FROM grouped AS g LEFT JOIN units AS u USING (currency)
        WHERE outcome = 'mapped' AND g.currency IS NOT NULL
        UNION ALL
        SELECT entity, '{CONVERTED}', CAST(year AS VARCHAR), sum(converted), 'USDollar', 'P1Y',
               code, 'USD', sum(transactions)
        FROM grouped
        WHERE outcome = 'mapped' AND ? = 'USD'
        GROUP BY entity, year, code
        HAVING sum(unpriced) = 0
        ORDER BY ALL
        """,
        [target or ""],
    )
    con.execute(
        "CREATE TABLE excluded AS SELECT outcome, dimension, code, year, currency, transactions, amount"
        " FROM grouped WHERE outcome <> 'mapped' OR currency IS NULL ORDER BY ALL"
    )
    con.execute(f"COPY observations TO '{args.out / 'observations.csv'}' (HEADER, DELIMITER ',')")
    con.execute(f"COPY observations TO '{args.out / 'observations.parquet'}' (FORMAT parquet)")
    con.execute(f"COPY excluded TO '{args.out / 'excluded.csv'}' (HEADER, DELIMITER ',')")

    pinned = json.loads(args.pinned.read_text(encoding="utf-8"))
    rows = []
    for seen in pinned["observations"]:
        match = con.execute(
            "SELECT variable, value FROM observations WHERE entity = ? AND date = ? AND unit = ?"
            " AND variable = ?",
            [seen["entity"], seen["date"], seen["unit"], CONVERTED],
        ).fetchall()
        if len(match) > 1:
            sys.exit(f"Several observations match {seen['entity']} {seen['date']}")
        rows.append(
            [
                seen["entity"], seen["date"], seen["unit"],
                match[0][0] if match else "", text(match[0][1]) if match else "",
                seen["variable"], seen["value"], seen["facet"], seen["measurementMethod"],
                "joined" if match else "no IATI observation for this place, year and unit",
            ]
        )  # fmt: skip
    with open(args.out / "comparison.csv", "w", newline="", encoding="utf-8") as handle:
        out = csv.writer(handle, lineterminator="\n")
        out.writerow(
            ["entity", "date", "unit", "iati_variable", "iati_value", "pinned_variable",
             "pinned_value", "pinned_facet", "pinned_method", "outcome"]
        )  # fmt: skip
        out.writerows(rows)

    coverage = [
        {"outcome": o, "currency": c, "transactions": n, "amount": text(a), "unpriced_shares": u}
        for o, c, n, a, u in con.execute(
            "SELECT outcome, currency, sum(transactions), sum(amount), sum(unpriced)"
            " FROM grouped GROUP BY ALL ORDER BY ALL"
        ).fetchall()
    ]
    variables = {
        CONVERTED: {
            "definition": f"Sum of signed IATI transactions of type {args.type} attributed to a"
            " recipient country in a calendar year, converted to US dollars with the monthly rate"
            " for each transaction's value date. Refunds are negative. Written only for a place"
            " and year in which every transaction could be priced.",
            "currency": None,
        }
    }
    reported = con.execute(
        "SELECT DISTINCT currency_iso4217 FROM observations WHERE variable <> ? ORDER BY ALL", [CONVERTED]
    ).fetchall()
    for (currency,) in reported:
        variables[f"{CONVERTED}_{currency}"] = {
            "definition": f"Sum of signed IATI transactions of type {args.type} attributed to a"
            f" recipient country in a calendar year and reported in {currency}. Not converted.",
            "currency": currency,
        }
    metadata = {
        "status": "Experimental prototype. Local identifiers. Not submitted to Data Commons.",
        "variables": variables,
        "method": {
            "period": "Calendar year of the transaction date. observationPeriod P1Y.",
            "allocation": "recipient-shares/v1. A recipient on the transaction takes the whole amount."
            " Otherwise the activity's percentages apply when they total 100. Anything else"
            " stays whole in excluded.csv.",
            "places": "ISO 3166-1 alpha-2 recipient-country codes through places.csv."
            " Regions and unknown codes are excluded and listed.",
            "valuation": found["settings"].get("valuation"),
        },
        "source": {
            "format": found["format"],
            "generator": found["generator"],
            "complete": found["complete"],
            "revision": digest(root / "manifest.json"),
            "publications": [
                {"dataset": p["dataset"], "snapshot": p.get("snapshot"), "status": p["status"]}
                for p in found["publications"]
            ],
        },
        "coverage": coverage,
        "provenance": {
            "places_sha256": digest(HERE / "places.csv"),
            "pinned": {k: pinned[k] for k in ("retrieved", "request", "response_sha256")},
        },
        "rows": con.execute("SELECT count(*) FROM observations").fetchone()[0],
    }
    (args.out / "observations.metadata.json").write_text(
        json.dumps(metadata, indent=1) + "\n", encoding="utf-8"
    )
    (args.out / "observations.tmcf").write_text(
        "Node: E:observations->E0\n"
        "typeOf: dcs:StatVarObservation\n"
        "observationAbout: C:observations->entity\n"
        "variableMeasured: C:observations->variable\n"
        "observationDate: C:observations->date\n"
        "value: C:observations->value\n"
        "unit: C:observations->unit\n"
        "observationPeriod: C:observations->observationPeriod\n",
        encoding="utf-8",
    )
    nodes = []
    for name, variable in variables.items():
        constraint = f"currency: dcs:{variable['currency']}\n" if variable["currency"] else ""
        nodes.append(
            f"Node: dcid:{name}\ntypeOf: dcs:StatisticalVariable\n"
            f'name: "{name.split("/")[1].replace("_", " ")} (prototype)"\n'
            f'description: "{variable["definition"]}"\n'
            "populationType: dcs:EconomicActivity\nmeasuredProperty: dcs:amount\n"
            f"statType: dcs:measuredValue\n{constraint}"
        )
    (args.out / "nodes.mcf").write_text("\n".join(nodes), encoding="utf-8")

    mapped = con.execute("SELECT count(*), count(DISTINCT entity) FROM observations").fetchone()
    left = con.execute("SELECT count(*) FROM excluded").fetchone()[0]
    print(f"{mapped[0]} observations for {mapped[1]} places, {left} excluded groups listed")
    print("Shares add up to the transactions in every currency.")
    for row in rows:
        print(f"{row[0]} {row[1]} {row[2]}: IATI {row[4] or 'none'}, pinned {row[6]} ({row[9]})")
    if args.sample:
        native = con.execute(
            "SELECT entity, date, unit, value FROM observations WHERE variable <> ? ORDER BY ALL", [CONVERTED]
        ).fetchall()
        expected = [
            ("country/KEN", "2020", "GBP", Decimal("100")),
            ("country/KEN", "2020", "USDollar", Decimal("-20")),
            ("country/MWI", "2020", "USDollar", Decimal("200")),
            ("country/ZMB", "2019", "USDollar", Decimal("75")),
            ("country/ZMB", "2020", "GBP", Decimal("100")),
            ("country/ZMB", "2020", "USDollar", Decimal("280")),
        ]
        unattributed = con.execute(
            "SELECT outcome, year, currency, amount FROM excluded ORDER BY ALL"
        ).fetchall()
        if native != expected or unattributed != [
            ("undeclared", 2017, "CNY", Decimal("350070")),
            ("undeclared", 2017, "GBP", Decimal("800")),
        ]:
            sys.exit("Unexpected observations for the bundled sample")
        print("Sample answers match.")


if __name__ == "__main__":
    main()
