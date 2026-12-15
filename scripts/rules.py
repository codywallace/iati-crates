"""Compare standard rule ID sets with the pinned upstream JavaScript validator."""

import argparse
import datetime
import json
import subprocess
import tempfile
from collections import defaultdict
from pathlib import Path

from lxml import etree as ET
from validator_sources import prepare

from standards import sources


def controls(scratch):
    """Exercise the same structural and business cases against every revision."""
    for version in ("2.01", "2.02", "2.03"):
        for name in ("activity", "organisation"):
            file = Path("scripts/fixtures") / (name + ".xml")
            xml = file.read_text().replace("2.03", version)
            cases = {
                "original": xml,
                "reporting": xml.replace(
                    'ref="GB-TEST" type=', 'ref="GB-TEST 123" type='
                ),
            }
            if name == "activity":
                cases.update(
                    {
                        "shares": xml.replace('percentage="40"', 'percentage="32.5"'),
                        "period": xml.replace("2020-12-31", "2021-01-03"),
                        "future": xml.replace(
                            'iso-date="2020-02-29"', 'iso-date="2999-02-28"'
                        ),
                        "currency": xml.replace(' default-currency="GBP"', ""),
                        "identifier": xml.replace("GB-TEST-1", "GB-TEST"),
                    }
                )
            for kind, source in cases.items():
                out = scratch / f"{version}-{name}-{kind}.xml"
                out.write_text(source)
                yield out


def fixtures(base, validator, scratch):
    cases = sorted(validator.glob("integration-tests/test-files/*.xml")) + sorted(
        validator.glob("ruleset-unit-tests/*/test-files/*.xml")
    )
    if not cases:
        raise ValueError("Missing upstream cases")
    cases += sorted(Path("crates/iati-crates/tests/data").glob("full-*.xml"))
    cases += list(controls(scratch))
    schemas = {}
    for idx, file in enumerate(cases):
        try:
            doc = ET.parse(
                str(file), ET.XMLParser(no_network=True, resolve_entities=False)
            )
        except ET.XMLSyntaxError:
            continue
        root = doc.getroot()
        version = root.get("version")
        if version not in ("2.01", "2.02", "2.03") or root.tag not in (
            "iati-activities",
            "iati-organisations",
        ):
            continue
        key = (version, root.tag)
        if key not in schemas:
            schemas[key] = ET.XMLSchema(
                ET.parse(
                    str(base / ("IATI-Schemas-" + version) / (root.tag + "-schema.xsd"))
                )
            )
        if not schemas[key].validate(doc):
            if file.parent == scratch:
                schemas[key].assertValid(doc)
            continue
        if file.stat().st_size <= 1 << 20:
            yield version, str(file), file
            continue
        # Standard rules have record-local contexts. Keep XPath results bounded
        # on the two 18,000-activity registry stress cases.
        batch = None
        for i, record in enumerate(list(root)):
            if i % 100 == 0:
                batch = ET.Element(root.tag, attrib=root.attrib, nsmap=root.nsmap)
            batch.append(record)
            if i % 100 == 99 or not len(root):
                part = scratch / f"{idx}-{i}.xml"
                schemas[key].assertValid(batch)
                part.write_bytes(ET.tostring(batch, encoding="utf-8"))
                yield version, str(part), file


def results(*args):
    return [
        set(json.loads(s))
        for s in subprocess.check_output(args, text=True).splitlines()
    ]


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("base", type=Path)
    cli.add_argument("node", nargs="?", default="node")
    cli.add_argument("--fetch", action="store_true")
    args = cli.parse_args()
    base = args.base.resolve()
    sources(base, False)
    subprocess.run(
        [
            "cargo",
            "build",
            "--locked",
            "--release",
            "-p",
            "iati-schema",
            "--example",
            "business_audit",
            "--all-features",
        ],
        check=True,
    )
    target = Path(
        json.loads(
            subprocess.check_output(
                ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"]
            )
        )["target_directory"]
    )
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        validator = prepare(base, scratch, args.fetch)
        rows = list(fixtures(base, validator, scratch))
        if len({p for _, _, p in rows}) != 88 or len(rows) != 446:
            raise ValueError(
                "Unexpected fixture or batch count for the pinned revision"
            )
        cases = scratch / "files.json"
        cases.write_text(json.dumps([(v, path) for v, path, _ in rows]))
        official = results(args.node, "scripts/rules.mjs", base, cases, validator)
        native = results(
            target / "release/examples/business_audit",
            datetime.date.today().isoformat(),
            *[p for _, p, _ in rows],
        )
        diff = 0
        by_file = defaultdict(set)
        for (_, _, p), x, y in zip(rows, official, native, strict=True):
            by_file[p].update(x)
            if x != y:
                if diff < 10:
                    print(
                        p.name,
                        "upstream only",
                        sorted(x - y),
                        "local only",
                        sorted(y - x),
                    )
                diff += 1
        print(
            len(by_file),
            "files",
            len(rows),
            "batches",
            sum(map(len, by_file.values())),
            "upstream findings",
            diff,
            "different sets",
        )
        if diff:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
