"""Compare pinned files to a separate XML traversal. Run from the workspace root."""

import collections
from decimal import Decimal
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parent
files = json.loads((root / "ledger.json").read_text())
sample = Path(sys.argv[1])
target = Path(
    json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
        )
    )["target_directory"]
)
subprocess.run(
    ["cargo", "build", "--release", "--locked", "-p", "iati-xml", "--example", "audit"],
    check=True,
)
counts = collections.Counter()
names = "IncomingFunds OutgoingCommitment Disbursement Expenditure InterestPayment LoanRepayment Reimbursement PurchaseOfEquity SaleOfEquity CreditGuarantee IncomingCommitment OutgoingPledge IncomingPledge".split()
kinds = ["PlannedStart", "ActualStart", "PlannedEnd", "ActualEnd"]
schemas = {}
if len(sys.argv) > 2:
    from lxml import etree

    schemas = {
        kind: etree.XMLSchema(
            etree.parse(str(Path(sys.argv[2]) / (kind + "-schema.xsd")))
        )
        for kind in ["iati-activities", "iati-organisations"]
    }


def party(node, field):
    child = node.find(field)
    if child is None:
        return None
    name = next(
        (
            e.text.strip()
            for e in child.findall("narrative")
            if e.text and e.text.strip()
        ),
        None,
    )
    return dict(ref_id=child.get("ref"), name=name)


LANG = "{http://www.w3.org/XML/1998/namespace}lang"


def offset(day):
    suffix = day[10:]
    if not suffix:
        return None
    if suffix == "Z":
        return 0
    return (int(suffix[1:3]) * 60 + int(suffix[4:])) * (-1 if suffix[0] == "-" else 1)


def narratives(node, fields, language):
    return [
        {"field": f.tag, "language": n.get(LANG, f.get(LANG, language)),
         "text": (n.text or "").strip()}
        for f in node if f.tag in fields for n in f.findall("narrative")
    ]


def allocations(node, actual):
    for item, row in zip(
        (v for v in node if v.tag in {"sector", "recipient-country", "recipient-region"}),
        actual, strict=True,
    ):
        assert item.tag == row["dimension"] and item.get("code") == row["code"]
        assert item.get("vocabulary") == row["vocabulary"]
        expected = item.get("percentage")
        if expected is None:
            assert row["percentage"] is None
        else:
            assert Decimal(expected) == Decimal(row["percentage"])
        counts["allocations"] += 1


def compare(node, record, extended):
    lang = node.get(LANG, doc.get(LANG))
    details = record["details"]
    assert (details["language"], details["updated"], details["hierarchy"]) == (
        lang, node.get("last-updated-datetime"), node.get("hierarchy")
    )
    assert details["narratives"] == narratives(node, {"title", "description", "reporting-org"}, lang)
    assert [offset(d.get("iso-date")) for d in node.findall("activity-date")] == [
        d["offset"] for d in details["dates"]
    ]
    for name, planned, actual in [("activity_start", "1", "2"), ("activity_end", "3", "4")]:
        by_kind = {d.get("type"): d.get("iso-date")[:10] for d in node.findall("activity-date")}
        assert record[name] == by_kind.get(actual, by_kind.get(planned))
    assert node.findtext("iati-identifier").strip() == record["iati_identifier"]
    assert node.get("default-currency") == record["default_currency"]
    assert party(node, "reporting-org") == record["reporting_org"]
    assert [
        (kinds[int(d.get("type")) - 1], d.get("iso-date")[:10])
        for d in node.findall("activity-date")
    ] == [(d["kind"], d["date"]) for d in record["details"]["dates"]]
    if extended:
        counts["activities"] += 1
        counts["reporters"] += int(record["reporting_org"] is not None)
        counts["dates"] += len(record["details"]["dates"])
        summary = record["details"]
        planned = [v for v in node if v.tag in {"budget", "planned-disbursement"}]
        for p, q in zip(planned, summary["planned"], strict=True):
            assert p.tag == q["kind"]
            assert p.find("period-start").get("iso-date")[:10] == q["start"]
            assert Decimal(p.findtext("value")) == Decimal(q["value"]["amount"])
            end = p.find("period-end")
            assert q["end"] == (end.get("iso-date")[:10] if end is not None else None)
            assert q["value"]["value_date"] == p.find("value").get("value-date")[:10]
            assert q["value"]["currency"] == p.find("value").get("currency")
            counts[p.tag] += 1
        for result, actual in zip(
            node.findall("result"), summary["results"], strict=True
        ):
            assert result.get("type") == actual["kind"]
            assert len(result.findall("indicator")) == actual["indicators"]
            assert actual["titles"] == narratives(result, {"title"}, result.get(LANG, lang))
            counts["results"] += 1
        allocations(node, summary["allocations"])
    for t, r in zip(node.findall("transaction"), record["transactions"], strict=True):
        v = t.find("value")
        tx = r["details"]
        assert tx["raw_type"] is None and r["currency_hint"] is None
        assert tx["narratives"] == narratives(
            t, {"description", "provider-org", "receiver-org"}, t.get(LANG, lang)
        )
        assert tx["date_offset"] == offset(t.find("transaction-date").get("iso-date"))
        assert tx["value_offset"] == offset(v.get("value-date"))
        humanitarian = t.get("humanitarian")
        assert tx["humanitarian"] == (humanitarian in ("1", "true") if humanitarian else None)
        if extended:
            allocations(t, tx["allocations"])
        assert t.get("ref") == r["details"]["reference"]
        assert t.find("transaction-date").get("iso-date")[:10] == r["date"]
        assert names[int(t.find("transaction-type").get("code")) - 1] == r["tx_type"]
        assert Decimal(v.text) == Decimal(r["value"]["amount"])
        assert v.get("currency") == r["value"]["currency"]
        assert v.get("value-date")[:10] == r["value"]["value_date"]
        for side in ["provider", "receiver"]:
            org = t.find(side + "-org")
            assert tx[side + "_activity"] == (org.get(side + "-activity-id") if org is not None else None)
            assert party(t, side + "-org") == r[side + "_org"]
            if extended:
                counts[side] += int(r[side + "_org"] is not None)
        if extended:
            counts["transactions"] += 1


for url, sha in files.items():
    path = sample / url.split("/")[-1]
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != sha:
        raise ValueError(f"Source drift in {url}")
    doc = ET.fromstring(data)
    version = doc.get("version")
    extended = version == "2.03"
    if extended and schemas:
        schemas[doc.tag].assertValid(etree.fromstring(data))
    env = os.environ.copy()
    env.pop("EXTENDED", None)
    if extended:
        env["EXTENDED"] = "1"
    proc = subprocess.run(
        [target / "release/examples/audit", path],
        env=env,
        text=True,
        capture_output=True,
    )
    if version == "1.03":
        assert proc.returncode != 0 and "unsupported" in proc.stderr.lower()
        counts["legacy_unsupported"] += 1
        continue
    if proc.returncode:
        raise RuntimeError(proc.stderr)
    rows = list(map(json.loads, proc.stdout.splitlines()))
    if doc.tag == "iati-organisations":
        counts["organisation_files"] += 1
        for org, row in zip(doc, rows, strict=True):
            assert row["identifier"] == org.findtext("organisation-identifier").strip()
            assert row["names"] == narratives(org, {"name"}, org.get(LANG, doc.get(LANG)))
            assert row["reporting_org"] == party(org, "reporting-org")
        continue
    if path.name == "atnf-activities.xml":
        assert any(row["iati_identifier"] == "NL-KVK-58279199-M&E" for row in rows)
    counts[version] += 1
    for node, record in zip(doc, rows, strict=True):
        compare(node, record, extended)
print(json.dumps(counts, sort_keys=True))
assert [
    counts[k]
    for k in [
        "2.03",
        "activities",
        "transactions",
        "reporters",
        "dates",
        "provider",
        "receiver",
    ]
] == [20, 346, 3355, 346, 1180, 1875, 2532]
