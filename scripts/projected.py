"""Exercise extracted JSON associations using IATI's public sample XML.

This test never contacts the Datastore or simulates an HTTP envelope.
"""
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from xml.etree import ElementTree as ET


def nested(element):
    obj = {"@" + key: value for key, value in element.attrib.items()}
    if element.text and element.text.strip():
        obj["text()"] = element.text.strip()
    for child in element:
        obj.setdefault(child.tag, []).append(nested(child))
    return obj


data = Path(sys.argv[1]).read_bytes()
assert sha256(data).hexdigest() == "bbeb8c23aaae1353c127d1347ec20f6dbc71b9e9781434672292300e76219ef5"
doc = ET.fromstring(data)
out = subprocess.check_output(
    ["cargo", "run", "--locked", "--quiet", "-p", "iati-json", "--example", "projected"],
    input=json.dumps(nested(doc)), text=True,
)
rows = list(map(json.loads, out.splitlines()))
transactions = 0
for activity, row in zip(doc.findall("iati-activity"), rows, strict=True):
    assert row["iati_identifier"] == activity.findtext("iati-identifier").strip()
    assert row["default_currency"] == activity.get("default-currency")
    for tx, parsed in zip(activity.findall("transaction"), row["transactions"], strict=True):
        assert tx.get("ref") == parsed["ref"]
        assert tx.find("transaction-type").get("code") == parsed["type_code"]
        assert tx.find("transaction-date").get("iso-date") == parsed["date"]
        value = tx.find("value")
        assert Decimal(value.text) == Decimal(parsed["value"]["amount"])
        assert value.get("currency") == parsed["value"]["currency"]
        assert value.get("value-date") == parsed["value"]["value_date"]
        transactions += 1
assert (len(rows), transactions) == (48, 140)
print(len(rows), "activities", transactions, "transactions matched")
