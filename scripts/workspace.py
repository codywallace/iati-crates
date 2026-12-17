"""Render small README sections and plan release order without using registry credentials."""

from __future__ import annotations

import argparse
import hashlib
import graphlib
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO = "https://github.com/codywallace/iati-crates"
CI = f"{REPO}/actions/workflows/ci.yml"
SHIELDS = "https://img.shields.io"
# Descriptions and features refer to the facade.
CATALOG = {
    "iati-crates": ("Combine the specialists through one API", "Defaults or types only"),
    "iati-types": ("Share activity, transaction and money types", "Always present"),
    "iati-xml": ("Stream financial fields from XML", "`xml` · default"),
    "iati-transform": ("Roll up native amounts and review omissions", "`transform` · default"),
    "iati-fx": ("Value flows with historical rates", "`fx`, `imf`"),
    "iati-schema": (
        "Read full activity and organisation trees",
        "`schema`, `legacy`, `validation`, `full-json`",
    ),
    "iati-codelists": ("Resolve codes, labels and vocabularies", "`codelists`"),
    "iati-json": ("Read JSON and query the Datastore", "`json`, `full-json`, `datastore`"),
    "iati-bulk": ("Verify archives and sync publications", "`bulk`"),
    "iati-validator": (
        "Inspect official reports and apply policies",
        "`validator`, `validator-http`, `validator-submit`",
    ),
    "iati-arrow": (
        "Export transactions, fields and quality tables",
        "`arrow`, `parquet`, `analytics`, `quality`",
    ),
}


def metadata():
    data = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
        )
    )
    if Path(data["workspace_root"]).resolve() != ROOT:
        raise ValueError("Run from this workspace")
    return {
        p["name"]: p
        for p in data["packages"]
        if p["id"] in data["workspace_members"] and p["publish"] != []
    }


def registry():
    names = tomllib.loads((ROOT / ".github/registry.toml").read_text())["published"]
    if len(set(names)) != len(names) or set(names) - CATALOG.keys():
        raise ValueError("Unknown or repeated registry entry")
    return set(names)


def registry_badges(name, published):
    if name not in published:
        return "Unreleased"
    link = f"https://crates.io/crates/{name}"
    return (
        f"[![{name} on crates.io]({SHIELDS}/crates/v/{name})]({link}) "
        f"[![{name} downloads]({SHIELDS}/crates/d/{name})]({link}) "
        f"[![{name} docs.rs]({SHIELDS}/docsrs/{name})](https://docs.rs/{name}/)"
    )


def header(name, version, minimum, published, *, root=False):
    license_url = "./LICENSE" if root else "https://spdx.org/licenses/AGPL-3.0-only.html"
    badges = [
        f"[![Workspace CI on main]({CI}/badge.svg?branch=main)]({CI})",
        f"[![Source {version}]({SHIELDS}/badge/source-{version.replace('-', '--')}-44546a)]({REPO})",
        f"[![Minimum Rust {minimum}]({SHIELDS}/badge/rust-{minimum}-934522?logo=rust)](https://rustup.rs/)",
        f"[![GNU AGPL v3 only]({SHIELDS}/badge/license-AGPL--3.0--only-426750)]({license_url})",
    ]
    if name in published:
        badges.append(registry_badges(name, published))
    elif root:
        # A first release ships its own README. Keep pre-release status on the root page.
        badges.append(
            f"[![No registry release]({SHIELDS}/badge/crates.io-unreleased-666666)]({REPO})"
        )
    return "\n".join(badges)


def table(published):
    rows = ["| Crate | Use it to | Facade features | Registry |", "| --- | --- | --- | --- |"]
    for name, (role, feature) in CATALOG.items():
        rows.append(
            f"| [{name}](crates/{name}) | {role} | {feature} | {registry_badges(name, published)} |"
        )
    return "\n".join(rows)


def replace(text, tag, value):
    start, end = f"<!-- iati:{tag} -->", f"<!-- /iati:{tag} -->"
    if text.count(start) != 1 or text.count(end) != 1 or text.index(start) > text.index(end):
        raise ValueError(f"Expected exactly one {tag} block")
    return text.partition(start)[0] + start + "\n" + value + "\n" + end + text.partition(end)[2]


LICENSE = "AGPL-3.0-only"
NOTICES = "THIRD-PARTY-NOTICES.md"
NOTICE_HASHES = {
    "LICENSE": "0d96a4ff68ad6d4b6f1f30f713b18d5184912ba8dd389f86aa7710db079abcb0",
    NOTICES: "bcc4f4f577d29817f6114a0bec1a4cd20d7d2bc725536b8434e18ee91a3462ee",
}
# Preserve both complete texts, independently of updates to the surrounding notices.
HISTORICAL_TEXTS = (
    "b7a4a28e9ae4f115b049c2f874fc57c0d4333bf533fd46baa75f48a63ed4a783",
    "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
)
LEGAL = Path("docs/legal")
COMMUNITY = (".github/CONTRIBUTING.md", ".github/SECURITY.md")


def canonical_notice(name):
    return ROOT / LEGAL / name if name == NOTICES else ROOT / name


def reject_legacy(folder):
    for name in ("LICENSES", "LICENSE-APACHE", "LICENSE-MIT", "MIT.txt", "Apache-2.0.txt"):
        legacy = folder / name
        if legacy.exists() or legacy.is_symlink():
            raise ValueError(f"{legacy}: standalone legacy licence")


def check_notices(directory):
    reject_legacy(ROOT)
    reject_legacy(directory)
    for name, expected in NOTICE_HASHES.items():
        for path in (canonical_notice(name), directory / name):
            if path.is_symlink() or path.parent.is_symlink() or path.resolve() != path.absolute():
                raise ValueError("Unexpected link to license or notice")
            if not path.is_file() or hashlib.sha256(path.read_bytes()).hexdigest() != expected:
                raise ValueError(f"{path}: license or attribution text differs")


def check_structure(root):
    required = [LEGAL / name for name in ("CLA.md", "CLA-FAQ.md", "LICENSING.md", NOTICES)]
    for rel in [*required, *map(Path, COMMUNITY)]:
        path = root / rel
        obsolete = root / rel.name
        if not path.is_file() or path.resolve() != root.resolve() / rel:
            raise ValueError(f"Missing or redirected policy document: {rel}")
        if obsolete.exists() or obsolete.is_symlink():
            raise ValueError(f"Unexpected root copy of {rel.name}")
    reject_legacy(root)
    reject_legacy(root / LEGAL)
    notice = (root / LEGAL / NOTICES).read_bytes()
    texts = re.findall(rb"^```text\n(.*?)^```$", notice, re.M | re.S)
    if tuple(hashlib.sha256(t).hexdigest() for t in texts) != HISTORICAL_TEXTS:
        raise ValueError("Check the complete embedded historical grants")


def check_licensing(root):
    from assurance import CLA_SHA256

    manifest = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]
    if manifest.get("license") != LICENSE or "license-file" in manifest:
        raise ValueError("Unexpected workspace license")
    for filename, expected in (
        ("CLA.md", CLA_SHA256),
        ("LICENSING.md", "d1925250f904b8f094eab5065d0581106f3004f3d9d514c245f95f57772262b3"),
    ):
        path = root / LEGAL / filename
        if (
            not path.is_file()
            or path.is_symlink()
            or hashlib.sha256(path.read_bytes()).hexdigest() != expected
        ):
            raise ValueError("Review changed contributor or vendor terms")
    check_structure(root)
    for page in [
        root / "README.md",
        root / "analytics/README.md",
        root / "standards/README.md",
        *(root / page for page in COMMUNITY),
        root / LEGAL / "CLA-FAQ.md",
        root / "AGENTS.md",
        root / "CLAUDE.md",
        root / "docs/release-readiness.md",
        *(root / "crates" / n / "README.md" for n in CATALOG),
    ]:
        text = page.read_text()
        if re.search(
            r"MIT OR Apache[- ]2\.0|private migration rehearsal|inactive CLA|"
            r"AGPL-3\.0-or-later|no additional commercial licen[cs]e",
            text,
            re.I,
        ):
            raise ValueError(f"Review stale licensing guidance in {page}")
    for name in CATALOG:
        pkg = root / "crates" / name
        package = tomllib.loads((pkg / "Cargo.toml").read_text())["package"]
        if package.get("license") != {"workspace": True} or "license-file" in package:
            raise ValueError(f"{name}: inherit the workspace license")
        for path in pkg.rglob("*.rs"):
            with path.open() as src:
                first = src.readline().strip()
            if first != f"// SPDX-License-Identifier: {LICENSE}" and not (
                first.startswith("// Generated") and f"Eligible generator code is {LICENSE}." in first
            ):
                raise ValueError(f"Review project header in {path}")


def validate(packages):
    check_licensing(ROOT)
    delta = CATALOG.keys() ^ packages.keys()
    if delta:
        raise ValueError(f"Reconcile publishable packages with CATALOG: {sorted(delta)}")
    for name, p in packages.items():
        if Path(p["manifest_path"]).resolve() != ROOT / "crates" / name / "Cargo.toml":
            raise ValueError(f"{name}: unexpected workspace layout")
        required = ["description", "rust_version", "license", "repository", "readme"]
        missing = [key for key in required if not p.get(key)]
        if missing:
            raise ValueError(f"{name}: missing Cargo metadata {missing}")
        if p["repository"].rstrip("/") != REPO or p["license"] != LICENSE:
            raise ValueError(f"{name}: check upstream URL and project license")
        if Path(p["readme"]) != Path("README.md"):
            raise ValueError(f"{name}: use the crate README")
        if (
            not re.fullmatch(r"\d+\.\d+\.\d+", p["version"])
            or p["version"] != packages["iati-crates"]["version"]
        ):
            raise ValueError(f"{name}: review coordinated release version")
        if p["edition"] != "2024" or p["rust_version"] not in {"1.95", "1.95.0"}:
            raise ValueError(f"{name}: review edition, MSRV, badges and CI together")
        if p["metadata"].get("docs", {}).get("rs", {}).get("all-features") is not True:
            raise ValueError(f"{name}: docs.rs should expose the complete API")
        if not 1 <= len(p["keywords"]) <= 5 or not all(
            re.fullmatch(r"[a-z][a-z0-9_-]{0,19}", k) for k in p["keywords"]
        ):
            raise ValueError(f"{name}: invalid keywords")
        # Reviewed subset of the public crates.io categories.
        allowed = {
            "api-bindings",
            "compression",
            "data-structures",
            "database",
            "encoding",
            "finance",
            "internationalization",
            "mathematics",
            "parser-implementations",
            "parsing",
        }
        if not 1 <= len(p["categories"]) <= 5 or set(p["categories"]) - allowed:
            raise ValueError(f"{name}: review crate categories")
        check_notices(Path(p["manifest_path"]).parent)
    release_plan(packages)


def render(packages, published, write=False):
    validate(packages)
    pending = {}
    for name in [None, *CATALOG]:
        p = packages[name or "iati-crates"]
        path = (ROOT / "crates" / name if name else ROOT) / "README.md"
        if path.resolve() != path:
            raise ValueError(f"Refusing redirected README {path}")
        original = path.read_text(encoding="utf-8")
        badges = header(p["name"], p["version"], p["rust_version"], published, root=name is None)
        new = replace(original, "badges", badges)
        if not name:
            new = replace(new, "catalog", table(published))
        if new != original:
            pending[path] = new
    if pending and not write:
        files = ", ".join(str(path.relative_to(ROOT)) for path in pending)
        raise ValueError(f"Stale sections in {files}. Run python3 -B scripts/workspace.py render")
    for path, new in pending.items():
        path.write_text(new, encoding="utf-8")
    print(f"Reviewed {1 + len(packages)} README files, updated {len(pending)}")


def release_plan(packages):
    edges = {}
    for name, p in sorted(packages.items()):
        deps = set()
        if p["publish"] is not None and "crates-io" not in p["publish"]:
            raise ValueError(f"{name}: check publication target")
        for d in p["dependencies"]:
            if d["kind"] == "dev" and d["req"] == "*" and d.get("path"):
                continue  # Unversioned path-only dev dependencies are removed by Cargo.
            other = d["name"]
            if d.get("path") and other not in packages:
                raise ValueError(f"{name}: check unpublished path dependency {other}")
            if other not in packages:
                continue
            # Cargo normalises a plain three-part version to a caret range.
            # Require the coordinated lower bound even on target-specific edges.
            if (
                d.get("registry")
                or d.get("source")
                or not d.get("path")
                or d["req"] != "^" + packages[other]["version"]
            ):
                raise ValueError(f"{name}: check sibling requirement for {other}")
            if (
                d.get("path")
                and Path(d["path"]).resolve()
                != Path(packages[other]["manifest_path"]).parent.resolve()
            ):
                raise ValueError(f"{name}: check path for {other}")
            deps.add(other)
        edges[name] = sorted(deps)
    order = list(graphlib.TopologicalSorter(edges).static_order())
    return [(name, f"{name}-v{packages[name]['version']}", edges[name]) for name in order]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("check", "render", "plan"))
    args = parser.parse_args()
    packages = metadata()
    validate(packages)
    if args.command == "plan":
        print(
            "Candidate order only. Check registry ownership, version constraints and package contents separately."
        )
        for n, (name, tag, deps) in enumerate(release_plan(packages), 1):
            print(f"{n:>2}  {tag:<35}  after {', '.join(deps) or 'no siblings'}")
    else:
        render(packages, registry(), write=args.command == "render")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as err:
        sys.exit(f"Workspace check failed: {err}")
