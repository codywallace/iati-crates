"""Independently audit source XML, inventories, contexts and normalized tables via lxml."""

import csv
import hashlib
import json
import re
import sys
from collections import Counter
from pathlib import Path

from lxml import etree as ET

base = Path(sys.argv[1])
root = Path(__file__).resolve().parents[1]
out = root / "crates/iati-codelists"
reference = json.loads((root / "standards/inventory.json").read_text())
index = json.loads((out / "checksums.json").read_text())
tables = {}
for filename, digest in index.items():
    blob = (out / "data" / filename).read_bytes()
    assert hashlib.sha256(blob).hexdigest() == digest
    tables[filename] = json.loads(blob)
declarations = list(
    csv.DictReader(
        (root / "crates/iati-schema/schema-paths.tsv").open(), delimiter="\t"
    )
)
schema203 = ET.XMLSchema(ET.parse(str(base / "IATI-Codelists-2.03/codelist.xsd")))
for version, listed in reference.items():
    v = version.replace(".", "")
    directory = base / ("IATI-Codelists-" + version)
    local = ET.XMLSchema(ET.parse(str(directory / "codelist.xsd")))
    files = sorted((directory / "xml").glob("*.xml")) + sorted(
        (base / "IATI-Codelists-NonEmbedded-master/xml").glob("*.xml")
    )
    names = {x.stem for x in files}
    assert {n.lower() for n in names} | {"vocabulary"} == set(listed)
    html = base / ("index" + v + ".html")
    if html.exists():
        assert (
            sorted(
                set(
                    re.findall(
                        r'href="/en/iati-standard/' + v + r'/codelists/([^/"]+)/"',
                        html.read_text(),
                    )
                )
            )
            == listed
        )
    stats = Counter()
    for f in files:
        xml = ET.parse(str(f))
        if f.parent.parent == directory:
            local.assertValid(xml)
        else:
            schema203.assertValid(xml)
            if not local.validate(xml):
                stats["shared_format_newer"] += 1
        options = sorted(
            k
            for k, r in tables.items()
            if r["name"] == f.stem
            and (k == f.stem + ".json" or k <= f.stem + "-" + version + ".json")
        )
        data = tables[options[-1]]
        entries = xml.xpath("/codelist/codelist-items/codelist-item")
        assert len(entries) == len(data["entries"])
        stats[data["kind"]] += 1
        stats["rows"] += len(entries)
        for item, row in zip(
            sorted(entries, key=lambda e: e.xpath("string(code)")),
            data["entries"],
            strict=True,
        ):
            assert item.xpath("string(code)") == row["code"]
            for attr, val in item.attrib.items():
                assert row[attr.replace("-", "_")] == val
            for key in ["category", "url"]:
                assert row.get(key) == item.findtext(key)
            for name, target in [("name", "labels"), ("description", "descriptions")]:
                vals = [
                    [
                        n.get("{http://www.w3.org/XML/1998/namespace}lang", "en"),
                        n.xpath("string(.)").strip(),
                    ]
                    for n in item.xpath(name + "/narrative")
                ]
                if name == "description" and data["kind"] == "Replicated":
                    assert target not in row
                    continue
                assert row.get(target, []) == vals
                stats[target] += len(vals)
    paths = {x["path"] for x in declarations if x["version"] == version}
    for rule in ET.parse(str(directory / "mapping.xml")).xpath("//mapping"):
        path = rule.findtext("path")[1:].removesuffix("/text()")
        name = rule.find("codelist").get("ref")
        assert name in names
        assert any(p.endswith(path) for p in paths), path
        if rule.find("condition") is not None:
            ET.XPath(rule.findtext("condition"))
        stats["mappings"] += 1
    print(version, dict(stats))
