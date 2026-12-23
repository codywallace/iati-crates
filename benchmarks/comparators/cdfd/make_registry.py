#!/usr/bin/env python
"""Lay out local IATI XML files the way iatikit's downloader would have left them.

CDFD never takes a file list: ``iatiflattener.FlattenIATIData`` walks

    <iatikitcache_dir>/data/<publisher>/<package>.xml      (default <cwd>/__iatikitcache__/registry)

so "process a local directory" == "build that directory tree". This script does it with symlinks
(or copies with --copy) and writes nothing else.

    make_registry.py --xml-dir DIR --registry OUT [--publisher NAME] [--copy]

* DIR flat (only *.xml)            -> OUT/data/<NAME>/<file>.xml        (NAME defaults to "local")
* DIR with one level of sub-dirs   -> OUT/data/<subdir>/<file>.xml      (sub-dir name = publisher)

Notes that matter for equivalence with a production run:
* the publisher directory name is only used for ordering, logging and the hard-coded
  EXCLUDED_PUBLISHERS=["aiddata"] skip (iatiflattener/__init__.py:20,194); it is NOT the reporting-org.
* files are processed publisher by publisher, sorted by name, and only names ending ".xml" are read.
"""
import argparse
import os
import shutil
import sys


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--xml-dir", required=True)
    ap.add_argument("--registry", required=True, help="output root; data/<publisher>/ is created inside")
    ap.add_argument("--publisher", default="local")
    ap.add_argument("--copy", action="store_true", help="copy instead of symlink")
    args = ap.parse_args(argv)

    src = os.path.abspath(args.xml_dir)
    out = os.path.abspath(args.registry)
    data = os.path.join(out, "data")
    if os.path.exists(data):
        sys.exit("refusing to overwrite existing %s" % data)

    plan = []  # (publisher, src file)
    for name in sorted(os.listdir(src)):
        path = os.path.join(src, name)
        if os.path.isdir(path):
            for sub in sorted(os.listdir(path)):
                if sub.endswith(".xml"):
                    plan.append((name, os.path.join(path, sub)))
        elif name.endswith(".xml"):
            plan.append((args.publisher, path))

    for publisher, path in plan:
        dest_dir = os.path.join(data, publisher)
        os.makedirs(dest_dir, exist_ok=True)
        dest = os.path.join(dest_dir, os.path.basename(path))
        if args.copy:
            shutil.copyfile(path, dest)
        else:
            os.symlink(path, dest)
    total = sum(os.path.getsize(p) for _, p in plan)
    print("registry=%s publishers=%d files=%d bytes=%d" % (
        out, len(set(p for p, _ in plan)), len(plan), total))


if __name__ == "__main__":
    main()
