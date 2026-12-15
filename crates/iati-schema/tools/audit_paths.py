"""Independent XSD-to-inventory check. Uses lxml, without importing generate.py."""

from pathlib import Path
import csv, sys
from collections import Counter
from lxml import etree as ET

ROOT = Path(__file__).resolve().parents[1]
NS = {"s": "http://www.w3.org/2001/XMLSchema"}


def find(n, q):
    return n.xpath(q, namespaces=NS)


def fields(directory, name):
    sources = [
        ET.parse(str(directory / f))
        for f in ("iati-common.xsd", name + "-schema.xsd", "xml.xsd")
    ]

    def declaration(kind, key):
        if key == "xml:lang":
            return find(sources[2], "/s:schema/s:attribute[@name='lang']")[0]
        nodes = [
            n
            for tree in sources[:2]
            for n in find(tree, f"/s:schema/s:{kind}[@name='{key}']")
        ]
        if len(nodes) != 1:
            raise ValueError((kind, key))
        return nodes[0]

    def scalar(t):
        if not t.startswith("xsd:"):
            raise ValueError(t)
        return (
            t.split(":", 1)[1]
            .lower()
            .replace("string", "text")
            .replace("anyuri", "uri")
        )

    def parts(n):
        # Relate each descendant declaration to its nearest enclosing element
        # or named type. Exclude the contents of nested element declarations.
        for entry in find(
            n,
            ".//s:element | .//s:attribute | .//s:extension | .//s:any | .//s:anyAttribute",
        ):
            ancestor = find(
                entry, "ancestor::*[self::s:element or self::s:complexType[@name]][1]"
            )
            if ancestor and ancestor[0] is n:
                yield entry

    def visit(e, parent):
        tag = e.get("ref") or e.get("name")
        path = parent + "/" + tag
        d = declaration("element", tag) if e.get("ref") else e
        t = d.get("type")
        value = "complex"
        scopes = [d]
        if t:
            if t.startswith("xsd:"):
                value = scalar(t)
            else:
                scopes.append(declaration("complexType", t))
        elif not find(d, "./s:complexType"):
            value = "any"
        for scope in scopes:
            for item in parts(scope):
                kind = ET.QName(item).localname
                if kind == "extension":
                    base = item.get("base")
                    if base.startswith("xsd:"):
                        value = scalar(base)
                    else:
                        scopes.append(declaration("complexType", base))
                elif kind == "element":
                    yield from visit(item, path)
                elif kind == "attribute":
                    key = item.get("ref") or item.get("name")
                    a = declaration("attribute", key) if item.get("ref") else item
                    typ = "language" if key == "xml:lang" else scalar(a.get("type"))
                    yield (
                        path + "/@" + key,
                        "attribute",
                        typ,
                        "1" if item.get("use") == "required" else "0",
                        "1",
                    )
                elif kind in ("any", "anyAttribute"):
                    suffix, cat = (
                        ("/<other>", "extension")
                        if kind == "any"
                        else ("/@<other>", "extension attribute")
                    )
                    yield (
                        path + suffix,
                        cat,
                        item.get("namespace") + "/" + item.get("processContents"),
                        "0",
                        "unbounded",
                    )
                else:
                    raise ValueError(kind)
        yield (path, "element", value, e.get("minOccurs", "1"), e.get("maxOccurs", "1"))

    yield from visit(declaration("element", name), "")


def main():
    with (ROOT / "schema-paths.tsv").open() as file:
        rows = list(csv.DictReader(file, delimiter="\t"))
    for version, folder in zip(["2.01", "2.02", "2.03"], sys.argv[1:], strict=True):
        expected = Counter(
            x
            for root in ["iati-activities", "iati-organisations"]
            for x in fields(Path(folder), root)
        )
        actual = Counter(
            (
                r["path"].split("[")[0],
                r["category"],
                r["scalar"].lower(),
                r["min"],
                r["max"],
            )
            for r in rows
            if r["version"] == version
        )
        if expected != actual:
            raise ValueError(
                (
                    version,
                    (expected - actual).most_common(4),
                    (actual - expected).most_common(4),
                )
            )
        print(
            version,
            len(expected),
            "distinct path entries,",
            sum(expected.values()),
            "declarations including extension slots, matched",
        )


if __name__ == "__main__":
    main()
