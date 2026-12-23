"""Run all twelve marked README programs in independent, offline Cargo projects."""

import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path

import workspace as w


def block(text, key, language):
    start, end = f"<!-- iati:{key} -->", f"<!-- /iati:{key} -->"
    if text.count(start) != 1 or text.count(end) != 1 or text.index(end) < text.index(start):
        raise ValueError(f"Missing or ambiguous {key} section")
    body = text.partition(start)[2].partition(end)[0].strip()
    match = re.fullmatch(r"```" + language + r"\n(.*?)\n```", body, re.DOTALL)
    if not match or "```" in match.group(1):
        raise ValueError(f"Expected one {language} example")
    return match.group(1)


def example(page, package, root=False):
    text = page.read_text(encoding="utf-8")
    conf = tomllib.loads(block(text, "dependency", "toml"))
    deps = conf["dependencies"] if root else conf
    names = [package]
    if package in {"iati-fx", "iati-transform"}:
        names.append("iati-types")
    expected = {
        "iati" if root else n.replace("-", "_"): {
            "package": n,
            "path": f"../iati-crates/crates/{n}",
        }
        for n in names
    }
    if deps != expected or (root and set(conf) != {"dependencies"}):
        raise ValueError(f"{package}: incorrect local dependency example")
    code = block(text, "example", r"rust(?:,no_run)?")
    return deps, code + "\n"


def run(crates, *, packaged):
    pages = {"root": w.ROOT / "README.md"}
    # A command's guide shows commands. The rehearsal installs and runs it instead.
    pages.update(
        {name: crates[name] / "README.md" for name in w.CATALOG if name not in w.COMMANDS}
    )
    env = dict(os.environ, CARGO_NET_OFFLINE="true")
    if not env.get("CARGO_TARGET_DIR"):
        env["CARGO_TARGET_DIR"] = str(w.ROOT / "target")
    with tempfile.TemporaryDirectory(prefix="iati-readmes-") as tmp:
        for name, page in pages.items():
            package = "iati-crates" if name == "root" else name
            deps, rust = example(page, package, name == "root")
            project = Path(tmp) / name
            (project / "src").mkdir(parents=True)
            (project / "src/main.rs").write_text(rust)
            manifest = [
                "[workspace]",
                "[package]",
                f'name = "readme-{name}"',
                'edition = "2024"',
                'rust-version = "1.95"',
                'version = "0.0.0"',
                "publish = false",
                "[dependencies]",
            ]
            for alias, spec in deps.items():
                crate = spec["package"]
                path = json.dumps(str(crates[crate]))
                manifest.append(f'{alias} = {{ package = "{crate}", path = {path} }}')
            if packaged:
                manifest.append("[patch.crates-io]")
                for crate, directory in crates.items():
                    manifest.append(f"{crate} = {{ path = {json.dumps(str(directory))} }}")
            (project / "Cargo.toml").write_text("\n".join(manifest) + "\n")
            shutil.copyfile(w.ROOT / "Cargo.lock", project / "Cargo.lock")
            if name in {"root", "iati-schema", "iati-xml"}:
                fixture = "full-activity.xml" if name == "iati-schema" else "wwf.xml"
                shutil.copyfile(
                    crates["iati-crates"] / "tests/data" / fixture, project / "activities.xml"
                )
            output = subprocess.check_output(
                ["cargo", "run", "--offline", "--quiet"], cwd=project, env=env, text=True
            )
            checks = {
                "root": ["350070", "800"],
                "iati-xml": ["XM-DEMO-MULTI"],
                "iati-schema": ["3\n3\n"],
                "iati-codelists": ["Disbursement"],
            }
            if any(value not in output for value in checks.get(name, [])):
                raise ValueError(f"{name}: unexpected example output")
            if name == "iati-crates":
                # Compile the complete CLI against just the facade schema feature.
                base = crates[name]
                shutil.copyfile(base / "examples/organisation_budgets.rs", project / "src/main.rs")
                (project / "tests/data").mkdir(parents=True)
                shutil.copyfile(
                    base / "tests/data/zambia-2.03.xml", project / "tests/data/zambia-2.03.xml"
                )
                manifest = [
                    line.replace(" }", ', default-features = false, features = ["schema"] }')
                    if line.startswith("iati_crates = ")
                    else line
                    for line in manifest
                ]
                (project / "Cargo.toml").write_text("\n".join(manifest) + "\n")
                actual = subprocess.check_output(
                    ["cargo", "run", "--offline", "--quiet"], cwd=project, env=env, text=True
                )
                if (
                    actual.strip()
                    != "demo@v1 record 1 budget 1 | XM-DEMO-1001 via XM-DEMO-1001 | ZM 2027-01-01..2027-12-31 | USD 250000.00 (inherited) | status 2 (committed) | value-date 2026-10-01"
                ):
                    raise ValueError("Unexpected downstream organisation answer")
                print("Verified downstream organisation budget", flush=True)
            print(f"Ran {'packaged' if packaged else 'local'} README: {name}", flush=True)


if __name__ == "__main__":
    run({name: w.ROOT / "crates" / name for name in w.metadata()}, packaged=False)
