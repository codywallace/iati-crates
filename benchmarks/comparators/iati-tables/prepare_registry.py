#!/usr/bin/env python
"""Lay out local IATI XML files the way IATI Tables / iatikit expect a downloaded registry to look.

IATI Tables has no "input directory" option. Its loader iterates `iatikit.data().datasets`, which globs

    <cwd>/__iatikitcache__/registry/data/<publisher>/<dataset>.xml
    <cwd>/__iatikitcache__/registry/metadata/<publisher>/<dataset>.json     (optional)
    <cwd>/__iatikitcache__/registry/metadata.json                           (required: {"updated_at": ...})

and its downloader (`iati_tables.extract.download_registry(refresh=False)`) is a no-op when
`<cwd>/__iatikitcache__/registry/` already exists. So pre-populating that layout in a working directory
makes the unmodified pipeline process local files, with no network access to the registry dump.

This script only needs the Python standard library and never parses XML (it sniffs the root element
name with a regular expression in order to write the registry-style `filetype` metadata).

Usage:
    python -I prepare_registry.py --workdir runs/smoke \
        --standard-cache cache/__iatikitcache__/standard \
        --input local=fixtures/original [--input seed=src/tests/fixtures/test_prefix ...]

Each --input is PREFIX=PATH. PATH may be a file or a directory (searched recursively for *.xml).
PREFIX becomes the `prefix` column in every output table (the registry publisher id in production);
the file name without ".xml" becomes the `dataset` column. With --input PATH (no PREFIX=) the name of the
directory that directly contains each file is used as its prefix.
"""
import argparse
import datetime
import json
import os
import re
import shutil
import sys

ROOT_RE = re.compile(rb"<\s*(iati-activities|iati-organisations)[\s/>]")
SAFE_RE = re.compile(r"[^A-Za-z0-9._-]+")


def sniff_filetype(path: str) -> "str | None":
    """Return 'activity' / 'organisation' from the root element name, or None if not recognisable."""
    with open(path, "rb") as handle:
        head = handle.read(1 << 20)
    match = ROOT_RE.search(head)
    if not match:
        return None
    return "activity" if match.group(1) == b"iati-activities" else "organisation"


def collect(spec: str) -> "list[tuple[str, str]]":
    """Return [(prefix, absolute xml path)] for one --input argument."""
    prefix = None
    path = spec
    if "=" in spec and not os.path.exists(spec):
        prefix, path = spec.split("=", 1)
    path = os.path.abspath(path)
    found = []
    if os.path.isfile(path):
        found.append(path)
    elif os.path.isdir(path):
        for root, dirs, names in os.walk(path):
            dirs.sort()
            for name in sorted(names):
                if name.lower().endswith(".xml") and not name.startswith("."):
                    found.append(os.path.join(root, name))
    else:
        raise SystemExit(f"input not found: {path}")
    out = []
    for item in found:
        item_prefix = prefix or os.path.basename(os.path.dirname(item)) or "local"
        out.append((SAFE_RE.sub("_", item_prefix), item))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--workdir", required=True, help="run directory; IATI Tables must later be run with this as cwd")
    parser.add_argument("--input", action="append", required=True, metavar="[PREFIX=]PATH")
    parser.add_argument(
        "--standard-cache",
        help="existing .../__iatikitcache__/standard directory to link into the workdir (from fetch_standard.py)",
    )
    parser.add_argument("--link", choices=["copy", "symlink"], default="copy", help="how to place XML files (default copy)")
    parser.add_argument("--no-metadata", action="store_true", help="do not write per-dataset registry metadata JSON")
    parser.add_argument(
        "--default-filetype",
        choices=["activity", "organisation"],
        default="activity",
        help="filetype recorded for files whose root element is not recognisable (default activity)",
    )
    parser.add_argument(
        "--dedupe-names",
        action="store_true",
        help="rename colliding dataset names to <prefix>--<name> instead of failing "
        "(iatikit keys datasets by file name only, so duplicates would silently shadow each other)",
    )
    parser.add_argument("--updated-at", help="UTC timestamp for registry/metadata.json (default: now), e.g. 2026-01-01T00:00:00Z")
    parser.add_argument("--force", action="store_true", help="replace an existing __iatikitcache__/registry in the workdir")
    args = parser.parse_args()

    workdir = os.path.abspath(args.workdir)
    cache = os.path.join(workdir, "__iatikitcache__")
    registry = os.path.join(cache, "registry")
    if os.path.exists(registry):
        if not args.force:
            raise SystemExit(f"{registry} already exists (use --force to replace it)")
        shutil.rmtree(registry)
    os.makedirs(os.path.join(registry, "data"))
    os.makedirs(os.path.join(registry, "metadata"))

    items = []
    for spec in args.input:
        items.extend(collect(spec))
    if not items:
        raise SystemExit("no .xml files found")

    seen = {}
    manifest = []
    for prefix, source in items:
        name = os.path.splitext(os.path.basename(source))[0]
        if name in seen:
            if not args.dedupe_names:
                raise SystemExit(
                    f"duplicate dataset name {name!r}: {seen[name]} and {source}. iatikit identifies datasets by file "
                    "name alone, so one would silently replace the other. Rename one or pass --dedupe-names."
                )
            name = f"{prefix}--{name}"
            if name in seen:
                raise SystemExit(f"duplicate dataset name {name!r} even after --dedupe-names")
        seen[name] = source

        data_dir = os.path.join(registry, "data", prefix)
        os.makedirs(data_dir, exist_ok=True)
        target = os.path.join(data_dir, name + ".xml")
        if args.link == "symlink":
            os.symlink(source, target)
        else:
            shutil.copyfile(source, target)

        sniffed = sniff_filetype(source)
        filetype = sniffed or args.default_filetype
        if not args.no_metadata:
            meta_dir = os.path.join(registry, "metadata", prefix)
            os.makedirs(meta_dir, exist_ok=True)
            # Same shape iatikit reads from a CKAN package record: extras is a list of {key, value}.
            with open(os.path.join(meta_dir, name + ".json"), "w") as handle:
                json.dump({"name": name, "extras": [{"key": "filetype", "value": filetype}]}, handle)
        manifest.append(
            {
                "prefix": prefix,
                "dataset": name,
                "source": source,
                "bytes": os.path.getsize(source),
                "filetype": filetype,
                "filetype_sniffed": sniffed is not None,
            }
        )

    updated_at = args.updated_at or datetime.datetime.utcnow().strftime("%Y-%m-%dT%H:%M:%SZ")
    datetime.datetime.strptime(updated_at, "%Y-%m-%dT%H:%M:%SZ")  # the exact format iatikit parses
    with open(os.path.join(registry, "metadata.json"), "w") as handle:
        json.dump({"created_at": updated_at, "updated_at": updated_at}, handle)

    if args.standard_cache:
        standard_source = os.path.abspath(args.standard_cache)
        if not os.path.isdir(os.path.join(standard_source, "schemas", "203")):
            raise SystemExit(f"{standard_source} does not look like an iatikit standard cache (no schemas/203)")
        standard_target = os.path.join(cache, "standard")
        if os.path.islink(standard_target):
            os.unlink(standard_target)
        if not os.path.exists(standard_target):
            os.symlink(standard_source, standard_target)

    with open(os.path.join(workdir, "input-manifest.json"), "w") as handle:
        json.dump(manifest, handle, indent=1)

    total = sum(item["bytes"] for item in manifest)
    by_type = {}
    for item in manifest:
        by_type[item["filetype"]] = by_type.get(item["filetype"], 0) + 1
    print(f"prepared {len(manifest)} datasets ({total} bytes; {by_type}) under {registry}")
    print(f"manifest: {os.path.join(workdir, 'input-manifest.json')}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
