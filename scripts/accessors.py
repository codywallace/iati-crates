"""Generate a downstream Rust test of every declared path from the audited TSV."""

import csv
import json
from collections import Counter
from pathlib import Path


def exercise(schema: Path, consumer: Path):
    lines = ["use iati::schema::{self, Lexical, kind, v201, v202, v203};"]
    variables = {}
    counts = Counter()
    with (schema / "schema-paths.tsv").open() as data:
        for n, row in enumerate(csv.DictReader(data, delimiter="\t")):
            path = row["path"]
            version = row["version"].replace(".", "")
            parent, _, name = path.rpartition("/")
            category = row["category"]
            counts[category] += 1
            if category == "element":
                view = row["view"]
                variable = f"v{n}"
                variables[version, path] = variable
                if not parent:
                    if n:
                        lines.append("}")
                    fixture = schema / "tests" / "data" / f"v{version}-{name}.xml"
                    lines.extend(
                        [
                            "#[test]",
                            f"fn check_{version}_{name.replace('-', '_')}() {{",
                            f"let root = schema::parse(&include_bytes!({json.dumps(str(fixture))})[..], Default::default()).unwrap();",
                            f"let {variable} = {view}::get(&root).unwrap();",
                        ]
                    )
                else:
                    method = name.replace("-", "_")
                    unwrap = (
                        ".next().unwrap()"
                        if row["max"] == "unbounded"
                        else ".unwrap()"
                        if row["min"] == "0"
                        else ""
                    )
                    expr = f"{variables[version, parent]}.{method}(){unwrap}"
                    lines.append(f"let {variable}: {view}<'_> = {expr};")
                lines.append(
                    f'assert_eq!({variable}.node().rule().unwrap().path, "{path}");'
                )
                scalar = row["scalar"]
                if scalar != "complex":
                    counts["text"] += 1
                    unwrap = ".unwrap()" if scalar == "Any" else ""
                    kind = "Text" if scalar == "Any" else scalar
                    lines.append(
                        f"let text: Lexical<'_,kind::{kind}> = {variable}.text(){unwrap};"
                    )
                    lines.append(
                        f"assert_eq!(Some(text.as_str()), {variable}.node().text());"
                    )
                continue
            variable = variables[version, parent]
            if category == "attribute":
                name = name.removeprefix("@")
                method = (
                    name.replace("-", "_")
                    .replace(":", "_")
                    .replace("srsName", "srs_name")
                )
                unwrap = ".unwrap()" if row["min"] == "0" else ""
                lines.append(
                    f"let field: Lexical<'_,kind::{row['scalar']}> = {variable}.attr_{method}(){unwrap};"
                )
                lines.append(
                    f'assert_eq!(Some(field.as_str()), {variable}.node().attribute("{name}"));'
                )
            elif category == "extension":
                lines.append(
                    f"assert!({variable}.node().extensions().next().is_some());"
                )
            elif category == "extension attribute":
                lines.append(
                    f'assert_eq!({variable}.node().attribute("ext:attr"), Some("preserved"));'
                )
            else:
                raise ValueError("Unknown declaration category " + category)
    lines.append("}")
    (consumer / "tests").mkdir()
    (consumer / "tests" / "typed.rs").write_text("\n".join(lines) + "\n")
    print("Downstream typed coverage", dict(counts), flush=True)
