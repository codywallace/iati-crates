"""Inspect the strict rejections again. Compare every successfully inspected file to one-record XSD controls."""

import hashlib
import json
import subprocess
import sys
import zipfile
from collections import Counter
from pathlib import Path

from lxml import etree as xml

exe, archive, manifest, strict, schema = map(Path, sys.argv[1:])
audit = json.loads(manifest.read_bytes())[0]
with archive.open("rb") as source:
    assert hashlib.file_digest(source, "sha256").hexdigest() == audit["archive_sha256"]
decisions = json.loads(strict.read_bytes())
counts = Counter()
versions = ("2.01", "2.02", "2.03")
kinds = {"iati-activities": "iati-activity", "iati-organisations": "iati-organisation"}
controls = Path(__file__).resolve().parents[1] / "crates/iati-schema/tests/data"
validators = {}
for version in versions:
    for wrapper in kinds:
        fixture = controls / f"v{version.replace('.', '')}-{wrapper}.xml"
        with fixture.open("rb") as f:
            if subprocess.check_output([exe], stdin=f).strip() != b"Y 1 0":
                raise ValueError(
                    "Use a legacy-enabled inspector for all three versions"
                )
        validators[version, wrapper] = xml.XMLSchema(
            xml.parse(str(schema / f"IATI-Schemas-{version}" / f"{wrapper}-schema.xsd"))
        )
expected = {
    hashlib.sha256(row["member"].encode()).hexdigest(): row["version"]
    for row in audit["outcomes"]
    if row["status"] == "Verified" and row["version"] in versions
}
assert {k: v[0] for k, v in decisions.items()} == expected
with zipfile.ZipFile(archive) as z:
    for item in audit["outcomes"]:
        name = item["member"]
        h = hashlib.sha256(name.encode()).hexdigest()
        if h not in decisions or decisions[h][1] == "accepted":
            continue
        assert item["status"] == "Verified" and item["bytes"] <= 512 << 20
        body = z.read(name)
        assert hashlib.sha256(body).hexdigest() == item["sha256"]
        p = subprocess.run([exe], input=body, check=False, capture_output=True)
        if p.returncode:
            assert p.returncode == 1 and b"fatal input error" in p.stderr
            counts["fatal"] += 1
            continue
        result, good, bad = p.stdout.strip().split()
        assert (result.count(b"Y"), result.count(b"N")) == (int(good), int(bad))
        assert int(bad) > 0
        counts["inspected"] += 1
        counts["accepted_records"] += int(good)
        counts["rejected_records"] += int(bad)
        counts["mixed"] += int(int(good) > 0)
        version, wrapper = item["version"], item["root"]
        xsd = validators[version, wrapper]
        counts["inspected_" + version] += 1
        counts[wrapper] += 1
        root = xml.fromstring(
            body, xml.XMLParser(no_network=True, resolve_entities=False)
        )
        single = xml.Element(root.tag, attrib=root.attrib, nsmap=root.nsmap)
        outcomes = bytearray()
        for record in list(root):
            if record.tag != kinds[wrapper]:
                continue
            single.append(record)
            outcomes.extend(b"Y" if xsd.validate(single) else b"N")
            single.remove(record)
        assert outcomes == result, h
        counts["xsd_files"] += 1
        counts["xsd_records"] += len(result)
print(json.dumps(counts, sort_keys=True))
