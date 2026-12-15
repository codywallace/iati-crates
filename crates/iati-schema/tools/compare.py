"""Check generated fixtures, optional ledger data and local archive against lxml/libxml2."""

import argparse, csv
from collections import Counter
from pathlib import Path
import subprocess, struct, json, zipfile, hashlib
from lxml import etree as ET

ROOT = Path(__file__).resolve().parents[1]


def digest(p):
    h = hashlib.sha256()
    with p.open("rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


# Ignore indentation only in declared element-only content. Keep even
# whitespace-only strings on narrative leaves and all extension nodes.
with (ROOT / "schema-paths.tsv").open() as index:
    complex_fields = {
        (r["version"], r["path"])
        for r in csv.DictReader(index, delimiter="\t")
        if r["scalar"] == "complex"
    }


def tree(node, extension=False, path="", version=None):
    version = version or node.get("version")
    path = path + "/" + node.tag
    extension = extension or node.tag.startswith("{")
    content = []

    def add(t):
        if t and (
            extension or t.strip(" \r\n\t") or (version, path) not in complex_fields
        ):
            if content and isinstance(content[-1], str):
                content[-1] += t
            else:
                content.append(t)

    add(node.text)
    for child in node:
        if isinstance(child.tag, str):
            content.append(tree(child, extension, path, version))
        add(child.tail)
    return [node.tag, dict(node.attrib), content]


def main():
    a = argparse.ArgumentParser()
    a.add_argument("dirs", nargs=3, type=Path)
    a.add_argument("--archive", type=Path)
    a.add_argument("--ledger", type=Path)
    a.add_argument(
        "--inventory",
        type=Path,
        help="mirror JSON to select exact profile rows and verify hashes",
    )
    a.add_argument("--max-bytes", type=int, default=1 << 20)
    a.add_argument(
        "--compare-all",
        action="store_true",
        help="compare fields on every accepted archive record",
    )
    args = a.parse_args()
    pins = json.loads((ROOT / "schema-lock.json").read_text())
    schemas = {}
    for v, d in zip(pins, args.dirs, strict=True):
        for name, h in pins[v]["sha256"].items():
            if digest(d / name) != h:
                raise ValueError(f"XSD changed in {d} for {name}")
        for name in ["iati-activities", "iati-organisations"]:
            schemas[(v, name)] = ET.XMLSchema(ET.parse(str(d / (name + "-schema.xsd"))))
    subprocess.run(
        [
            "cargo",
            "build",
            "--release",
            "--example",
            "schema_audit",
            "--features",
            "legacy",
        ],
        check=True,
        cwd=ROOT,
    )
    target = Path(
        json.loads(
            subprocess.check_output(
                ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
            )
        )["target_directory"]
    )
    proc = subprocess.Popen(
        [target / "release/examples/schema_audit"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    )

    def rust(b, detail=False):
        proc.stdin.write(struct.pack("<I", len(b) | (int(detail) << 31)) + b)
        proc.stdin.flush()
        return json.loads(proc.stdout.readline())

    def parse(b):
        return ET.fromstring(
            b,
            ET.XMLParser(
                no_network=True,
                resolve_entities=False,
                load_dtd=False,
                remove_comments=True,
                remove_pis=True,
            ),
        )

    def compare(b, doc, label):
        result = rust(b, True)
        if "ok" not in result:
            raise ValueError((label, result))
        if tree(doc) != result["ok"]:
            raise ValueError(f"content mismatch {label}")

    try:
        positives = 0
        controls = 0
        for f in sorted((ROOT / "tests/data").glob("v*-iati-*.xml")):
            b = f.read_bytes()
            doc = parse(b)
            schema = schemas[doc.get("version"), doc.tag]
            schema.assertValid(doc)
            compare(b, doc, f.name)
            positives += 1
            for mode in [
                "no_version",
                "unknown",
                "duplicate",
                "no_identifier",
                "bad_timestamp",
                "no_record",
                "order",
            ]:
                d = parse(b)
                if mode == "no_version":
                    del d.attrib["version"]
                elif mode == "unknown":
                    d[0].set("surprise", "x")
                elif mode == "duplicate":
                    d[0].insert(0, parse(ET.tostring(d[0][0])))
                elif mode == "no_identifier":
                    d[0].remove(d[0][0])
                elif mode == "bad_timestamp":
                    d.set("generated-datetime", "2023-02-29T23:00:00Z")
                elif mode == "no_record":
                    d.remove(d[0])
                elif mode == "order":
                    d[0].insert(0, d[0][1])
                if schema.validate(d) or "error" not in rust(ET.tostring(d)):
                    raise ValueError((f, mode))
                controls += 1
        if positives != 6:
            raise ValueError("fixture count")
        print(
            "Controls",
            positives,
            "valid,",
            controls,
            "invalid. All matched",
            flush=True,
        )
        if args.ledger:
            count = 0
            for f in sorted(args.ledger.glob("*.xml")):
                b = f.read_bytes()
                doc = parse(b)
                key = (doc.get("version"), doc.tag)
                if key not in schemas:
                    continue
                schemas[key].assertValid(doc)
                compare(b, doc, f.name)
                count += 1
            print("Independent content comparisons", count, flush=True)
        if args.archive:
            allowed = {}
            if args.inventory:
                audit = json.loads(args.inventory.read_text())[0]
                if audit["archive_sha256"] != digest(args.archive):
                    raise ValueError("archive mismatch")
                for rec in audit["outcomes"]:
                    if (
                        rec["status"] == "Verified"
                        and rec["version"] in pins
                        and rec["bytes"] <= args.max_bytes
                    ):
                        if rec["member"] in allowed:
                            raise ValueError("duplicate member in inventory")
                        allowed[rec["member"]] = rec
            checked = set()
            status = Counter()
            reasons = Counter()
            malformed = Counter()
            fields = 0
            with zipfile.ZipFile(args.archive) as z:
                for member in z.infolist():
                    if (
                        member.file_size > args.max_bytes
                        or not member.filename.endswith(".xml")
                    ):
                        continue
                    expected = allowed.get(member.filename)
                    if args.inventory and expected is None:
                        continue
                    if member.filename in checked:
                        raise ValueError("duplicate member in ZIP")
                    checked.add(member.filename)
                    b = z.read(member)
                    if expected and hashlib.sha256(b).hexdigest() != expected["sha256"]:
                        raise ValueError("member mismatch")
                    try:
                        doc = parse(b)
                    except ET.XMLSyntaxError:
                        malformed[expected["version"] if expected else "other"] += 1
                        if "ok" in rust(b):
                            raise ValueError(
                                "Rust accepted malformed XML " + member.filename
                            )
                        continue
                    # Select by the inventory root or the local name. The XSD must
                    # see the actual namespace, including an invalid namespace.
                    key = (
                        (expected["version"], expected["root"])
                        if expected
                        else (doc.get("version"), ET.QName(doc).localname)
                    )
                    if key not in schemas:
                        if expected:
                            raise ValueError("unclassified versioned source")
                        continue
                    ok = schemas[key].validate(doc)
                    res = rust(b, False)
                    passed = "ok" in res
                    status[(key[0], ok, passed)] += 1
                    if passed:
                        if res["ok"] != sum(
                            ch.tag in ["iati-activity", "iati-organisation"]
                            for ch in doc
                        ):
                            raise ValueError("record count")
                        if args.compare_all:
                            compare(b, doc, member.filename)
                            fields += 1
                    if passed != ok:
                        why = (
                            res.get("error")
                            if ok
                            else schemas[key].error_log[0].type_name
                        )
                        reasons[(ok, passed, why)] += 1
            total = sum(status.values()) + sum(malformed.values())
            if args.inventory and (checked != set(allowed) or total != len(allowed)):
                raise ValueError("incomplete comparison")
            print("Document outcomes", total)
            for k, n in sorted(status.items()):
                print(k, n)
            print("Disagreements", reasons.most_common(30))
            print("Malformed XML rejected by both", malformed)
            print("Compared full content for", fields, "archive documents")
            if reasons:
                raise ValueError("schema and reader disagree, inspect evidence")
    finally:
        proc.stdin.write(bytes(4))
        proc.stdin.close()
        proc.wait()
    if proc.returncode:
        raise ValueError("audit failed")


if __name__ == "__main__":
    main()
