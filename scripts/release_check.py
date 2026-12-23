"""Read-only checks for candidate package archives or public crates.io metadata."""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import re
import sys
import tarfile
import time
import tomllib
from pathlib import Path, PurePosixPath
from urllib.error import HTTPError
from urllib.request import Request, urlopen

import workspace as w

OWNER = (343850, "codywallace")  # crates.io user ID, distinct from GitHub's ID.
DENY = {".git", ".cargo", ".ssh", "local-docs", "credentials", "credentials.toml", "target"}
TOKEN = re.compile(
    rb"(?<![A-Za-z0-9_])(?:cio[A-Za-z0-9_-]{30,}|gh[pousr]_[A-Za-z0-9_]{30,}|"
    rb"github_pat_[A-Za-z0-9_]{30,}|-----BEGIN (?:[A-Z0-9]+ )?PRIVATE KEY-----)"
)
MAX_EXPANDED = 128 * 1024 * 1024


def source_files(manifest):
    """Only distributable source areas and named provenance files belong in a crate."""
    base = Path(manifest).parent
    allowed = {
        "src": {".rs", ".in"},
        "tests": {".rs", ".md", ".xml", ".json"},
        "examples": {".rs"},
        "data": {".json"},
        "tools": {".py"},
        "samples": {".xml", ".json"},
    }
    top = {
        "README.md",
        "build.rs",
        *w.NOTICE_HASHES,
        "COVERAGE.md",
        "RULES.md",
        "checksums.json",
        "sources.json",
        "rules-lock.json",
        "schema-lock.json",
        "schema-paths.tsv",
    }
    files = {key: base / key for key in top if (base / key).is_file()}
    if Path(manifest).is_file():
        files["Cargo.toml.orig"] = Path(manifest)
    for directory, suffixes in allowed.items():
        for file in (base / directory).rglob("*"):
            if file.is_file() and file.suffix in suffixes:
                if any(
                    part.startswith(".") or part in DENY for part in file.relative_to(base).parts
                ):
                    raise ValueError("Private source path")
                if file.is_symlink() or not file.resolve().is_relative_to(base.resolve()):
                    raise ValueError("Unexpected redirected source file")
                files[file.relative_to(base).as_posix()] = file
    return files


def check_manifest(data, pkg):
    manifest = tomllib.loads(data.decode("utf-8"))
    m = manifest["package"]
    keys = {
        "name": "name",
        "version": "version",
        "license": "license",
        "repository": "repository",
        "description": "description",
        "rust_version": "rust-version",
        "edition": "edition",
        "categories": "categories",
        "keywords": "keywords",
        "metadata": "metadata",
        "readme": "readme",
    }
    if "license-file" in m or m.get("license") != w.LICENSE:
        raise ValueError("Unexpected packaged license choice")
    if any(pkg[key] != m.get(field) for key, field in keys.items() if key in pkg):
        raise ValueError("Packaged identity, license or metadata differs")
    for table in [manifest, *manifest.get("target", {}).values()]:
        for kind in ("dependencies", "build-dependencies", "dev-dependencies"):
            for alias, spec in table.get(kind, {}).items():
                if "path" in spec or "git" in spec or "registry" in spec or not spec.get("version"):
                    raise ValueError("Non-registry dependency in normalized manifest")
                if (
                    spec.get("package", alias) in w.CATALOG
                    and spec["version"].removeprefix("^") != pkg["version"]
                ):
                    raise ValueError("Incorrect packaged sibling version")


def review_archive(folder, pkg):
    name, version = pkg["name"], pkg["version"]
    root = f"{name}-{version}"
    archive = folder / (root + ".crate")
    if archive.is_symlink() or not archive.is_file():
        raise ValueError(f"{name}: missing or redirected package")
    if pkg["license"] != w.LICENSE:
        raise ValueError("Unexpected candidate license")
    if name in w.CATALOG:
        w.check_notices(Path(pkg["manifest_path"]).parent)
    sources = source_files(pkg["manifest_path"])
    seen = set()
    total = 0
    # Read through the gzip trailer too. tarfile can otherwise accept a truncated CRC.
    with gzip.open(archive, "rb") as stream:
        expanded = 0
        while chunk := stream.read(1 << 20):
            expanded += len(chunk)
            if expanded > MAX_EXPANDED:
                raise ValueError("Archive exceeds expanded size limit")
    with tarfile.open(archive, "r:gz") as tar:
        for item in tar:
            parts = PurePosixPath(item.name).parts
            if (
                not item.isfile()
                or len(parts) < 2
                or parts[0] != root
                or ".." in parts
                or ":" in item.name
                or "\\" in item.name
                or item.name != "/".join(parts)
            ):
                raise ValueError(f"{name}: unexpected archive entry")
            rel = "/".join(parts[1:])
            if rel.casefold() in seen or any(
                p.lower() in DENY or p.lower() == "licenses" or p.lower().startswith(".env")
                for p in parts[1:]
            ):
                raise ValueError(f"{name}: duplicate or private archive entry")
            seen.add(rel.casefold())
            total += item.size
            if total > MAX_EXPANDED or len(seen) > 50000:
                raise ValueError(f"{name}: review archive size limits")
            with tar.extractfile(item) as f:
                data = f.read()
            if TOKEN.search(data):
                raise ValueError(f"{name}: possible credential in package, inspect privately")
            if re.search(
                rb"(?<![\w./-])(?:/Users/[^/\s]+/|/home/[^/\s]+/|/private/tmp/|[A-Za-z]:\\Users\\)",
                data,
            ):
                raise ValueError(f"{name}: local path in package")
            if rel in w.NOTICE_HASHES and hashlib.sha256(data).hexdigest() != w.NOTICE_HASHES[rel]:
                raise ValueError(f"{name}: packaged notice differs")
            if rel == "Cargo.toml":
                check_manifest(data, pkg)
            elif rel in sources:
                if data != sources[rel].read_bytes():
                    raise ValueError(
                        f"{name}: packaged {rel.removesuffix('.md')} differs from source"
                    )
            elif rel == "Cargo.lock":
                tomllib.loads(data.decode("utf-8"))
            elif rel == ".cargo_vcs_info.json":
                if json.loads(data)["path_in_vcs"] != f"crates/{name}":
                    raise ValueError(f"{name}: unexpected VCS path")
            else:
                raise ValueError(f"{name}: unexpected package file")
    expected = sources.keys() | {
        "Cargo.toml",
        "README.md",
        *w.NOTICE_HASHES,
        "src/lib.rs",
    }
    if "Cargo.toml.orig" in sources:
        expected.add("Cargo.lock")
    if {k.casefold() for k in expected} - seen:
        raise ValueError(f"{name}: missing package files")
    with archive.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def public_json(path, *, allow_missing=False):
    req = Request(
        "https://crates.io/api/v1/crates/" + path,
        headers={"User-Agent": f"IATI-Crates-Release-Review/1.0 ({w.REPO})"},
    )
    try:
        with urlopen(req, timeout=20) as response:
            if response.status != 200:
                raise ValueError("Unexpected registry status")
            return json.loads(response.read(4 * 1024 * 1024))
    except HTTPError as exc:
        if allow_missing and exc.code == 404:
            return None
        raise
    finally:
        time.sleep(1.1)


def registry_status(pkg, published, fetch=public_json):
    name, version = pkg["name"], pkg["version"]
    record = fetch(name, allow_missing=True)
    if record is None:
        if name in published:
            raise ValueError(f"{name}: expected a registry listing")
        if fetch(name.replace("-", "_"), allow_missing=True) is not None:
            raise ValueError(f"{name}: check underscore spelling for a name conflict")
        return "No listing found. Confirm first-release rights separately."
    crate = record["crate"]
    if crate["name"] != name or (crate.get("repository") or "").rstrip("/") != w.REPO:
        raise ValueError(f"{name}: check registry name or repository")
    users = fetch(name + "/owners")["users"]
    if not any((u["id"], u["login"]) == OWNER and u.get("kind") == "user" for u in users):
        raise ValueError(f"{name}: expected maintainer absent")
    if len(users) != 1:
        raise ValueError(f"{name}: review additional owners")
    if any(v["num"].split("+")[0] == version for v in record["versions"]):
        raise ValueError(f"{name}: version {version} already exists, including any yanked releases")
    if any(
        tuple(map(int, v["num"].split("-")[0].split("+")[0].split(".")))
        > tuple(map(int, version.split(".")))
        for v in record["versions"]
    ):
        raise ValueError(f"{name}: higher release found")
    if name not in published:
        raise ValueError(f"{name}: review the registry badge list after confirming the release")
    return f"Listed under expected maintainer. Latest version {crate['max_version']}."


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="mode", required=True)
    sub.add_parser(
        "archives", help="Inspect fresh .crate files without extracting them"
    ).add_argument("folder", type=Path)
    sub.add_parser(
        "registry", help="Use public GET requests without a token to check all planned new versions"
    )
    args = parser.parse_args()
    packages = w.metadata()
    w.validate(packages)
    published = w.registry()
    for name, tag, _ in w.release_plan(packages):
        pkg = packages[name]
        result = (
            registry_status(pkg, published)
            if args.mode == "registry"
            else "sha256=" + review_archive(args.folder, pkg)
        )
        print(f"{tag}  {result}", flush=True)
    print("Review only. No publication, tag creation or permission change took place.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, TypeError, tarfile.TarError) as exc:
        # Never echo arbitrary response content, filenames from inside a package or secrets.
        if type(exc) is ValueError:
            sys.exit(f"Review failed: {exc}")
        sys.exit(
            f"Review incomplete ({type(exc).__name__}). Inspect the input or service privately."
        )
