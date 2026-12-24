"""Render small README sections and plan release order without using registry credentials.

`check`, `render` and `plan` read local files only. `refresh` is the one command that
contacts crates.io, and it runs only when a maintainer asks for it.
"""

from __future__ import annotations

import argparse
import collections
import datetime
import hashlib
import graphlib
import json
import os
import re
import subprocess
import sys
import tomllib
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPO = "https://github.com/codywallace/iati-crates"
CI = f"{REPO}/actions/workflows/ci.yml"
SHIELDS = "https://img.shields.io"
REGISTRY = ROOT / ".github/registry.toml"
REGISTRY_API = "https://crates.io/api/v1/crates"
MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
# Descriptions and features refer to the facade. The last entry is the command.
CATALOG = {
    "iati-crates": (
        "Access all ten specialist crates through one API",
        "Defaults to `xml` and `transform`",
    ),
    "iati-types": ("Share activity, transaction and money types", "Always included"),
    "iati-xml": ("Stream financial fields from XML", "`xml` · default"),
    "iati-transform": ("Sum transactions by currency", "`transform` · default"),
    "iati-fx": ("Convert amounts using historical exchange rates", "`fx`, `imf`"),
    "iati-schema": (
        "Read full activities and organisations",
        "`schema`, `legacy`, `validation`, `full-json`",
    ),
    "iati-codelists": ("Resolve codes, labels and vocabularies", "`codelists`"),
    "iati-json": ("Read JSON and query the Datastore", "`json`, `full-json`, `datastore`"),
    "iati-bulk": ("Verify archives and sync publications", "`bulk`"),
    "iati-validator": (
        "Read Validator reports and filter records by severity",
        "`validator`, `validator-http`, `validator-submit`",
    ),
    "iati-arrow": (
        "Export Arrow tables and Parquet files",
        "`arrow`, `parquet`, `analytics`, `quality`",
    ),
    "iati-cli": (
        "Answer questions and export Parquet from a terminal",
        "Installs the `iati` command",
    ),
}
# Packages that install a program. Their guides show commands in place of a Rust program.
COMMANDS = {"iati-cli"}
# One dated registry observation: the released version and all-version downloads per package.
Snapshot = collections.namedtuple("Snapshot", "version date downloads")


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


def registry(path=REGISTRY):
    names = tomllib.loads(Path(path).read_text(encoding="utf-8"))["published"]
    if len(set(names)) != len(names) or set(names) - CATALOG.keys():
        raise ValueError("Unknown or repeated registry entry")
    return set(names)


def snapshot(path=REGISTRY):
    """Return the recorded registry observation, or None before the first one. Reads no network."""
    conf = tomllib.loads(Path(path).read_text(encoding="utf-8"))
    seen = conf.get("snapshot")
    if seen is None:
        return None
    version, day, downloads = seen.get("version"), seen.get("date"), seen.get("downloads")
    if not isinstance(version, str) or not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Registry snapshot needs one released version")
    if type(day) is not datetime.date:
        raise ValueError("Registry snapshot needs a calendar date")
    # TOML rejects a repeated key, so each package can be counted only once.
    if not isinstance(downloads, dict) or downloads.keys() != set(conf["published"]):
        raise ValueError(
            "Registry snapshot must count every published package exactly once. "
            "After changing the list, run python3 -B scripts/workspace.py refresh"
        )
    if any(type(count) is not int or count < 0 for count in downloads.values()):
        raise ValueError("Registry snapshot downloads must be whole numbers")
    return Snapshot(version, day, dict(sorted(downloads.items())))


def registry_badges(name, published):
    if name not in published:
        return "Unreleased"
    link = f"https://crates.io/crates/{name}"
    return (
        f"[![{name} on crates.io]({SHIELDS}/crates/v/{name})]({link}) "
        f"[![{name} downloads]({SHIELDS}/crates/d/{name})]({link}) "
        f"[![{name} docs.rs]({SHIELDS}/docsrs/{name})](https://docs.rs/{name}/)"
    )


def shield(label, message, colour):
    """Address a static badge. The badge service reads a single hyphen as a separator."""

    def part(text):
        return urllib.parse.quote(text.replace("-", "--").replace("_", "__"), safe="")

    return f"{SHIELDS}/badge/{part(label)}-{part(message)}-{colour}"


def combined_downloads(observed):
    """Badge for the dated total. One installation can fetch several packages."""
    count, total = len(observed.downloads), sum(observed.downloads.values())
    day = f"{observed.date.day} {MONTHS[observed.date.month - 1]} {observed.date.year}"
    crates = "1 crate" if count == 1 else f"{count} crates"
    alt = (
        f"Combined all-time crates.io downloads across {count} published "
        f"{'crate' if count == 1 else 'crates'}, {total:,} on {day}"
    )
    image = shield(f"{crates} · all-time downloads", f"{total:,} · {day}", "087e83")
    return f"[![{alt}]({image})](#choose-a-crate)"


def header(name, version, minimum, published, *, root=False, observed=None):
    license_url = "./LICENSE" if root else "https://spdx.org/licenses/AGPL-3.0-only.html"
    badges = [
        f"[![Workspace CI on main]({CI}/badge.svg?branch=main)]({CI})",
        f"[![Source {version}]({SHIELDS}/badge/source-{version.replace('-', '--')}-44546a)]({REPO})",
        f"[![Minimum Rust {minimum}]({SHIELDS}/badge/rust-{minimum}-934522?logo=rust)](https://rustup.rs/)",
        f"[![GNU AGPL v3 only]({SHIELDS}/badge/license-AGPL--3.0--only-426750)]({license_url})",
    ]
    if root:
        badges.append(
            f"[![Tested with nextest]({SHIELDS}/badge/tested%20with-nextest-007EC6)](https://nexte.st/)"
        )
    if name in published and root:
        # The root page shows the dated total for every package in place of one package's count.
        link = f"https://crates.io/crates/{name}"
        badges[-1] += "<br>"
        badges.append(f"[![{name} on crates.io]({SHIELDS}/crates/v/{name})]({link})")
        badges.append(f"[![{name} docs.rs]({SHIELDS}/docsrs/{name})](https://docs.rs/{name}/)")
        if observed:
            badges.append(combined_downloads(observed))
    elif name in published:
        badges.append(registry_badges(name, published))
    elif root:
        # A first release ships its own README. Keep pre-release status on the root page.
        badges.append(
            f"[![No registry release]({SHIELDS}/badge/crates.io-unreleased-666666)]({REPO})"
        )
    return "\n".join(badges)


def table(published, observed=None):
    """Two columns stay readable on a narrow screen. Links name the last version seen released."""
    rows = ["| Crate | Purpose and features |", "| :--- | :--- |"]
    pin = f"/{observed.version}" if observed else ""
    for name, (role, feature) in CATALOG.items():
        guide = f"[Guide](crates/{name})"
        if name in published:
            library = f"{name.replace('-', '_')}/" if observed else ""
            title = f"**[{name}](https://crates.io/crates/{name}{pin})**"
            links = f"{guide}&nbsp;·&nbsp;[API&nbsp;docs](https://docs.rs/{name}{pin}/{library})"
        else:
            title = f"**[{name}](crates/{name})**"
            links = f"{guide}&nbsp;·&nbsp;Unreleased"
        rows.append(f"| {title}<br>{links} | {role}<br>{feature} |")
    return "\n".join(rows)


def install(published, observed):
    """Registry dependency for the root page. It never names a version the registry lacks."""
    if "iati-crates" not in published or not observed:
        return "The wrapper has no registry release yet. Use the local checkout below."
    return (
        "```toml\n[dependencies]\n"
        f'iati = {{ package = "iati-crates", version = "{observed.version}" }}\n```'
    )


def tally(names, response):
    """Sum all-version downloads once per exact package ID and agree on one released version."""
    found = {}
    for crate in response.get("crates", []):
        name = crate.get("id")
        if name not in names:
            continue  # A search can return look-alike names. Count exact IDs only.
        if name in found:
            raise ValueError(f"the registry listed {name} twice")
        count = crate.get("downloads")
        if type(count) is not int or count < 0:
            raise ValueError(f"the registry gave no download count for {name}")
        found[name] = (count, crate.get("max_stable_version"))
    missing = sorted(set(names) - found.keys())
    if missing:
        raise ValueError(f"the registry omitted {', '.join(missing)}")
    versions = {version for _, version in found.values()}
    version = next(iter(versions))
    if len(versions) != 1 or not re.fullmatch(r"\d+\.\d+\.\d+", version or ""):
        raise ValueError("the published packages do not share one stable version")
    return Snapshot(version, None, {name: found[name][0] for name in sorted(found)})


def fetch_registry(names):
    """One anonymous read of public package metadata. Sends no credentials."""
    if len(names) > 100:
        raise ValueError("more packages than one registry page holds")
    query = urllib.parse.urlencode([("ids[]", name) for name in names] + [("per_page", "100")])
    # crates.io asks automated clients to identify themselves. Set your own contact if you prefer.
    agent = os.environ.get("IATI_REGISTRY_USER_AGENT", "iati-crates-readme-refresh")
    request = urllib.request.Request(
        f"{REGISTRY_API}?{query}", headers={"Accept": "application/json", "User-Agent": agent}
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def refresh(path=REGISTRY, *, today=None, fetch=fetch_registry):
    """Record a new dated total. Any failure leaves the previous dated total in place."""
    path = Path(path)
    text = path.read_text(encoding="utf-8")
    names = registry(path)
    # A first release joins the list before any snapshot counts it. That earlier total
    # describes another list, so it is replaced and cannot be kept. Any other fault in
    # the file is still refused before the network is read.
    recorded = tomllib.loads(text).get("snapshot")
    counted = recorded.get("downloads") if isinstance(recorded, dict) else None
    stale = isinstance(counted, dict) and counted.keys() != names
    old = None if stale else snapshot(path)
    try:
        seen = tally(names, fetch(sorted(names)))
    except (OSError, ValueError, KeyError, AttributeError) as err:
        if stale:
            kept = "The recorded snapshot counts a different list and is left as it was"
        elif old:
            kept = f"Kept {sum(old.downloads.values()):,} from {old.date.isoformat()}"
        else:
            kept = "No earlier snapshot exists"
        raise ValueError(f"Registry refresh failed: {err}. {kept}") from err
    day = today or datetime.datetime.now(datetime.timezone.utc).date()
    lines = [
        text.split("\n[snapshot]", 1)[0].rstrip("\n"),
        "",
        "[snapshot]",
        f'version = "{seen.version}"',
        f"date = {day.isoformat()}",
        "",
        "[snapshot.downloads]",
        *(f"{name} = {count}" for name, count in seen.downloads.items()),
    ]
    staged = path.with_name(path.name + ".part")
    staged.write_text("\n".join(lines) + "\n", encoding="utf-8")
    try:
        if registry(staged) != names or snapshot(staged) != seen._replace(date=day):
            raise ValueError("Registry refresh failed: the new snapshot did not read back")
        os.replace(staged, path)
    finally:
        staged.unlink(missing_ok=True)
    total = sum(seen.downloads.values())
    print(f"Recorded {total:,} downloads across {len(names)} packages at {seen.version} on {day}")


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
            "command-line-utilities",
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


def render(packages, published, write=False, observed=None):
    validate(packages)
    pending = {}
    for name in [None, *CATALOG]:
        p = packages[name or "iati-crates"]
        path = (ROOT / "crates" / name if name else ROOT) / "README.md"
        if path.resolve() != path:
            raise ValueError(f"Refusing redirected README {path}")
        original = path.read_text(encoding="utf-8")
        badges = header(
            p["name"],
            p["version"],
            p["rust_version"],
            published,
            root=name is None,
            observed=observed,
        )
        new = replace(original, "badges", badges)
        if not name:
            new = replace(new, "catalog", table(published, observed))
            new = replace(new, "install", install(published, observed))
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
    parser.add_argument("command", choices=("check", "render", "plan", "refresh"))
    args = parser.parse_args()
    if args.command == "refresh":
        refresh()
        print("Run python3 -B scripts/workspace.py render to update the README files")
        return
    packages = metadata()
    validate(packages)
    if args.command == "plan":
        print(
            "Candidate order only. Check registry ownership, version constraints and package contents separately."
        )
        for n, (name, tag, deps) in enumerate(release_plan(packages), 1):
            print(f"{n:>2}  {tag:<35}  after {', '.join(deps) or 'no siblings'}")
    else:
        render(packages, registry(), write=args.command == "render", observed=snapshot())


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as err:
        sys.exit(f"Workspace check failed: {err}")
