"""Compare the financial projection with each release's official XSD test files."""

from collections import Counter
from pathlib import Path
import json
import os
import subprocess
import argparse
import zipfile
import hashlib
import tempfile

from lxml import etree

target = Path(json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
))["target_directory"])
subprocess.run(["cargo", "build", "--locked", "--release", "-p", "iati-xml",
                "--example", "audit"], check=True)

def controls(directory, schemas):
    version = etree.parse(str(directory / "iati-activities-schema.xsd")).getroot().get("version")
    outcomes = Counter()
    with tempfile.TemporaryDirectory() as tmp:
        def check(data, ok):
            xml = etree.fromstring(data.encode())
            schema = schemas[xml.tag]
            assert schema.validate(xml) == ok, (version, schema.error_log, data)
            path = Path(tmp) / "document.xml"
            path.write_text(data)
            result = subprocess.run([target / "release/examples/audit", path],
                                    env=dict(os.environ, EXTENDED="1"),
                                    capture_output=True, text=True)
            assert result.returncode == (0 if ok else 1), (version, data, result.stderr)
            outcomes[ok] += 1

        for kind in ("activity", "organisation"):
            doc = (Path(__file__).parent / "fixtures" / f"{kind}.xml").read_text().replace("2.03", version)
            check(doc, True)
            if kind == "activity":
                for tag in ("budget", "planned-disbursement", "result", "transaction"):
                    start = doc.index("<" + tag + " ")
                    end = doc.index("</" + tag + ">") + len(tag) + 3
                    check(doc[:end] + doc[start:end] + doc[end:], True)
                for original, replacement in (
                    ('percentage="40"', 'percentage="invalid"'),
                    ('<result type="1">', '<result>'),
                    ('value-date="2020-02-01"', 'value-date="invalid"'),
                    ('<period-end iso-date="2020-12-31"/>', ''),
                    ('<transaction-type code="3"/>', ''),
                    ('<narrative>Water</narrative>', '<narrative><b/></narrative>'),
                ):
                    check(doc.replace(original, replacement), False)
            else:
                check(doc.replace("</name>", "</name><name><narrative>B</narrative></name>"), False)
                check(doc.replace('ref="GB-TEST"', ''), False)
    print(version, "matching controls", dict(outcomes))


def compare_archive(directory, schemas, archive, inventory):
    version = etree.parse(str(directory / "iati-activities-schema.xsd")).getroot().get("version")
    audit, rows = inventory
    outcomes = Counter()
    with zipfile.ZipFile(archive) as z:
        for member in audit["outcomes"]:
            if member["version"] != version or member["root"] not in schemas:
                continue
            if member["status"] != "Verified" or member["bytes"] > 1 << 20:
                continue
            data = z.read(member["member"])
            assert hashlib.sha256(data).hexdigest() == member["sha256"]
            try:
                doc = etree.fromstring(data, etree.XMLParser(no_network=True, resolve_entities=False))
                valid = schemas[member["root"]].validate(doc)
            except etree.XMLSyntaxError:
                valid = False
            accepted = rows[member["id"]][3] is None
            outcomes[valid, accepted] += 1
    print(version, "BDS files up to 1 MiB (XSD valid, projected)", dict(outcomes))


parser = argparse.ArgumentParser()
parser.add_argument("schemas", nargs="+")
parser.add_argument("--archive", type=Path)
parser.add_argument("--inventory", type=Path, help="mirror inventory with legacy profiles enabled")
options = parser.parse_args()
if bool(options.archive) != bool(options.inventory):
    parser.error("supply both --archive and --inventory")
if options.inventory:
    inventory = json.loads(options.inventory.read_bytes())
for name in options.schemas:
    directory = Path(name)
    schemas = {
        k: etree.XMLSchema(etree.parse(str(directory / (k + "-schema.xsd"))))
        for k in ["iati-activities", "iati-organisations"]
    }
    controls(directory, schemas)
    if options.archive:
        compare_archive(directory, schemas, options.archive, inventory)
    counts = Counter()
    errors = Counter()
    for path in sorted((directory / "tests").rglob("*.xml")):
        try:
            root = etree.parse(str(path), etree.XMLParser(no_network=True, resolve_entities=False))
        except etree.XMLSyntaxError:
            counts["malformed"] += 1
            continue
        tag = root.getroot().tag
        if tag not in schemas:
            counts["other-root"] += 1
            continue
        valid = schemas[tag].validate(root)
        result = subprocess.run([target / "release/examples/audit", path],
                                env=dict(os.environ, EXTENDED="1"),
                                stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        assert result.returncode in [0, 1] and "panicked" not in result.stderr, path
        accepted = result.returncode == 0
        counts[f"XSD={valid} projected={accepted}"] += 1
        if valid and not accepted:
            errors[result.stderr.split("cause: ")[-1].split(" }")[0].strip()[:72]] += 1
    print(directory.name, dict(counts), errors.most_common(8))
