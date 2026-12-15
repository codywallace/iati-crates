"""Generate the path inventory, typed Rust views and synthetic exercise documents.

Only the pinned IATI grammar is supported. Inputs are local IATI-Schemas checkouts,
in 2.01 / 2.02 / 2.03 order. There is no build-time network or Python dependency.
"""

from __future__ import annotations
from pathlib import Path
from dataclasses import dataclass, field
import sys, hashlib, json, re, csv, xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
VERSIONS = {
    "2.01": "b5870fdf6ce306bb7a435949cafc53e31d60f3df",
    "2.02": "28a581ada6efda0fdb3c6b211547b5e35ae91817",
    "2.03": "b4ead00528d3785b336d9847928274c207704deb",
}
X = "{http://www.w3.org/2001/XMLSchema}"
XML = "{http://www.w3.org/XML/1998/namespace}"
PROBE = "{urn:iati-crates:probe}"
ET.register_namespace("ext", "urn:iati-crates:probe")
TYPES = {
    "string": "Text",
    "decimal": "Decimal",
    "date": "Date",
    "dateTime": "DateTime",
    "boolean": "Boolean",
    "int": "Int",
    "nonNegativeInteger": "NonNegativeInteger",
    "positiveInteger": "PositiveInteger",
    "NMTOKEN": "NmToken",
    "anyURI": "Uri",
    "language": "Language",
}
EXAMPLES = dict(
    Text="A & B",
    Any="GB-TEST-2026",
    Decimal="-123.456789012345678901234567890",
    Date="2024-02-29+02:00",
    DateTime="2024-02-29T23:59:58.125Z",
    Boolean="1",
    Int="-2",
    NonNegativeInteger="0",
    PositiveInteger="2",
    NmToken="N-1",
    Uri="https://example.org/a",
    Language="fr",
)
ROOTS = {
    "iati-activities": "Activities",
    "iati-organisations": "Organisations",
    "iati-activity": "Activity",
    "iati-organisation": "Organisation",
    "transaction": "Transaction",
    "budget": "Budget",
}


def kind(name):
    if not name.startswith("xsd:"):
        raise ValueError(name)
    return TYPES[name[4:]]


def pascal(s):
    return "".join(t[0].upper() + t[1:] for t in re.split("[-_:]", s) if t)


def snake(s):
    s = re.sub(r"([a-z])([A-Z])", r"\1_\2", s).lower()
    name = re.sub("[-:]", "_", s)
    return (
        name + "_"
        if name
        in {
            "type",
            "ref",
            "match",
            "use",
            "in",
            "for",
            "self",
            "mod",
            "where",
            "abstract",
            "move",
        }
        else name
    )


def boolean(v):
    return "true" if v else "false"


q = json.dumps


@dataclass
class Item:
    path: str
    name: str
    rust: str
    idx: int
    minimum: int
    maximum: str
    attrs: list = field(default_factory=list)
    children: list = field(default_factory=list)
    text: str | None = None
    allow_attrs: bool = False


def resolve(folder, version, doc):
    groups = {"element": {}, "complexType": {}, "attribute": {}}
    for stem in ["iati-common", doc + "-schema"]:
        schema = ET.parse(folder / (stem + ".xsd")).getroot()
        if schema.get("version") != version:
            raise ValueError(stem + " schema version")
        for entry in schema:
            t = entry.tag.removeprefix(X)
            if t in groups:
                ident = entry.attrib["name"]
                if ident in groups[t]:
                    raise ValueError(ident)
                groups[t][ident] = entry
            elif t not in ["annotation", "include", "import"]:
                raise ValueError(t)
    out = []

    def body(n, ct):
        for c in ct:
            tag = c.tag.removeprefix(X)
            if tag == "annotation":
                continue
            if tag == "attribute":
                name = c.get("ref") or c.attrib["name"]
                if name == "xml:lang":
                    typ = "Language"
                else:
                    definition = groups["attribute"][name] if c.get("ref") else c
                    typ = kind(definition.attrib["type"])
                if c.get("use", "optional") not in ("required", "optional"):
                    raise ValueError(c.attrib)
                n.attrs.append((name, typ, c.get("use") == "required"))
            elif tag == "sequence":
                if c.attrib:
                    raise ValueError("sequence multiplicity")
                for step in c:
                    if step.tag == X + "element":
                        n.children.append(walk(step, n))
                    elif step.tag == X + "any":
                        if step.attrib != {
                            "namespace": "##other",
                            "minOccurs": "0",
                            "maxOccurs": "unbounded",
                            "processContents": "lax",
                        }:
                            raise ValueError(step.attrib)
                        n.children.append(None)
                    elif step.tag != X + "annotation":
                        raise ValueError(step.tag)
            elif tag == "anyAttribute":
                if c.get("namespace") != "##other" or c.get("processContents") != "lax":
                    raise ValueError(c.attrib)
                n.allow_attrs = True
            elif tag in ("simpleContent", "complexContent"):
                ext = c.find(X + "extension")
                base = ext.attrib["base"]
                if tag == "simpleContent":
                    n.text = kind(base)
                else:
                    body(n, groups["complexType"][base])
                body(n, ext)
            elif tag == "complexType":
                body(n, c)
            else:
                raise ValueError(c.tag)

    def walk(e, parent):
        name = e.get("ref") or e.attrib["name"]
        path = (parent.path if parent else "") + "/" + name
        rust = ROOTS.get(name, (parent.rust if parent else "") + pascal(name))
        low = int(e.get("minOccurs", "1"))
        high = e.get("maxOccurs", "1")
        if low not in (0, 1) or high not in ("1", "unbounded"):
            raise ValueError(path)
        node = Item(path, name, rust, len(out), low, high)
        out.append(node)
        el = groups["element"][name] if e.get("ref") else e
        typ = el.get("type")
        if typ is None and el.find(X + "complexType") is None:
            node.text = "Any"
        elif typ and typ.startswith("xsd:"):
            node.text = kind(typ)
        else:
            body(node, groups["complexType"][typ] if typ else el)
        return node

    root = walk(groups["element"][doc], None)
    return root, out


def sample(n, version):
    e = ET.Element(n.name)
    for attr, t, _ in n.attrs:
        name = XML + "lang" if attr == "xml:lang" else attr
        e.set(name, version if attr == "version" else EXAMPLES[t])
    if n.allow_attrs:
        e.set(PROBE + "attr", "preserved")
    if n.text:
        e.text = EXAMPLES[n.text]
    for child in n.children:
        if child is None:
            ext = ET.SubElement(e, PROBE + "extra")
            ext.text = "before"
            ET.SubElement(ext, PROBE + "marker").tail = "after"
        else:
            e.append(sample(child, version))
    return e


def emit(n, version):
    attrs = ", ".join(
        f"({q(k)},Kind::{t},{boolean(required)})" for k, t, required in n.attrs
    )
    # Every path has an independent declaration even for shared named types.
    children = ", ".join(
        f"Particle::Child({c.idx})" if c else "Particle::Foreign" for c in n.children
    )
    text = "Some(Kind::" + n.text + ")" if n.text else "None"
    v = "V" + version.replace(".", "")
    return (
        f"    Rule {{ path: {q(n.path)}, name: {q(n.name)}, version: Version::{v}, required: {boolean(n.minimum)}, many: {boolean(n.maximum == 'unbounded')}, "
        f"kind: {text}, attrs: &[{attrs}], other_attrs: {boolean(n.allow_attrs)}, sequence: &[{children}] }},"
    )


def views(n):
    lines = [f"view!({n.rust},{n.idx},{q(n.path)},", "    {"]
    if n.text:
        lines.append(f"        scalar!({n.text});")
    for name, t, req in n.attrs:
        fn = "attr_" + snake(name).rstrip("_")
        lines.append(
            f"        attribute!({fn},{q(name)},{t},{'required' if req else 'optional'});"
        )
    for c in n.children:
        if not c:
            continue
        mode = (
            "many"
            if c.maximum == "unbounded"
            else "required"
            if c.minimum
            else "optional"
        )
        lines.append(f"        element!({snake(c.name)},{c.rust},{c.idx},{mode});")
    lines += ["    }", ");"]
    return "\n".join(lines)


def generate(root, version, ledger):
    rows = []
    mod = "v" + version.replace(".", "")
    fixtures = ROOT / "tests/data"
    fixtures.mkdir(exist_ok=True, parents=True)
    for name in ["iati-activities", "iati-organisations"]:
        node, local = resolve(root, version, name)
        for n in local:
            n.idx += len(rows)
        rows += local
        ET.ElementTree(sample(node, version)).write(
            fixtures / (mod + "-" + name + ".xml"),
            encoding="utf-8",
            xml_declaration=True,
        )
    seen = set()
    for r in rows:
        if r.rust in seen:
            raise ValueError("duplicate type " + r.rust + " " + r.path)
        seen.add(r.rust)
        base = [version, mod + "::" + r.rust]
        ledger.writerow(
            base + [r.path, "element", r.text or "complex", r.minimum, r.maximum]
        )
        for k, t, req in r.attrs:
            ledger.writerow(base + [r.path + "/@" + k, "attribute", t, int(req), "1"])
        for i, c in enumerate(r.children):
            if c is None:
                ledger.writerow(
                    base
                    + [
                        r.path + f"/<other>[{i}]",
                        "extension",
                        "##other/lax",
                        0,
                        "unbounded",
                    ]
                )
        if r.allow_attrs:
            ledger.writerow(
                base
                + [
                    r.path + "/@<other>",
                    "extension attribute",
                    "##other/lax",
                    0,
                    "unbounded",
                ]
            )
    pre = [
        "// Generated by tools/generate.py. Edit the generator, not this file. Eligible generator code is AGPL-3.0-only. See THIRD-PARTY-NOTICES.md for the source terms of these adaptations.",
        "use super::*;",
        "pub(crate) static RULES:&[Rule]=&[",
    ]
    out = pre + [emit(r, version) for r in rows] + ["];", ""] + [views(n) for n in rows]
    (ROOT / "src" / (mod + ".rs")).write_text("\n".join(out) + "\n")
    for name in ["iati-activities", "iati-organisations", "transaction", "budget"]:
        subtree = [r for r in rows if name in r.path.split("/")]
        print(
            version,
            name,
            len(subtree),
            "elements",
            sum(len(r.attrs) for r in subtree),
            "attributes",
        )
    print(
        version,
        "total",
        len(rows),
        sum(len(n.attrs) for n in rows),
        "of which simple",
        sum(n.text is not None for n in rows),
    )


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit("usage: generate.py DIR201 DIR202 DIR203")
    paths = {v: Path(p) for v, p in zip(VERSIONS, sys.argv[1:], strict=True)}
    pins = {
        v: {
            "commit": VERSIONS[v],
            "sha256": {
                f: hashlib.sha256((p / f).read_bytes()).hexdigest()
                for f in [
                    "iati-activities-schema.xsd",
                    "iati-organisations-schema.xsd",
                    "iati-common.xsd",
                    "xml.xsd",
                ]
            },
        }
        for v, p in paths.items()
    }
    pinfile = ROOT / "schema-lock.json"
    if pinfile.exists() and json.loads(pinfile.read_text()) != pins:
        sys.exit("Schema bytes differ from schema-lock.json")
    pinfile.write_text(json.dumps(pins, indent=2) + "\n")
    (ROOT / "src").mkdir(exist_ok=True)
    with (ROOT / "schema-paths.tsv").open("w", newline="") as fp:
        w = csv.writer(fp, delimiter="\t", lineterminator="\n")
        w.writerow(["version", "view", "path", "category", "scalar", "min", "max"])
        for v, p in paths.items():
            generate(p, v, w)
