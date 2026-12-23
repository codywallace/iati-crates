#!/usr/bin/env python
"""One-off download of the IATI *standard* reference files (XSD schemas, codelists, codelist mappings).

This calls the same function IATI Tables calls in its first stage (`iati_tables.extract.download_standard`
-> `iatikit.download.standard()`), but from a dedicated cache directory so the result can be reused by
every benchmark run. It never touches `iatikit.download.data()` (the multi-gigabyte registry dump).

Usage:
    "$IT_PY" -I -B benchmarks/comparators/iati-tables/fetch_standard.py --cache-dir "$IT_CACHE"

Result: <cache-dir>/__iatikitcache__/standard/{schemas,codelists,codelist_mappings}/...
"""
import argparse
import logging
import os
import sys
import time


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cache-dir", required=True, help="directory that will contain __iatikitcache__/standard")
    parser.add_argument("--force", action="store_true", help="download even if the standard cache already exists")
    args = parser.parse_args()

    cache_dir = os.path.abspath(args.cache_dir)
    os.makedirs(cache_dir, exist_ok=True)
    # iatikit resolves "__iatikitcache__/standard" relative to the current directory at call time.
    os.chdir(cache_dir)

    logging.basicConfig(level=logging.INFO, format="%(asctime)s:%(levelname)s:%(name)s:%(message)s")

    target = os.path.join(cache_dir, "__iatikitcache__", "standard")
    if os.path.isdir(os.path.join(target, "schemas", "203")) and not args.force:
        print(f"standard cache already present at {target} (use --force to refresh)")
        return 0

    import iatikit  # imported after chdir: iatikit reads ./iatikit.ini at import time

    started = time.perf_counter()
    iatikit.download.standard()
    elapsed = time.perf_counter() - started

    files = sum(len(names) for _, _, names in os.walk(target))
    size = sum(
        os.path.getsize(os.path.join(root, name)) for root, _, names in os.walk(target) for name in names
    )
    print(f"downloaded IATI standard into {target}: {files} files, {size} bytes, {elapsed:.1f}s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
