# SPDX-License-Identifier: AGPL-3.0-only
"""Compare two local copies of the three IATI Validator Rule Tracker CSVs.

Each argument is a directory containing all three files from one revision.
Compare local message metadata without a network request. Only --capture fetches
a public archive. Neither command executes rules or revises historical decisions.
Exit 0 = identical inputs, 1 = review required, 2 = invalid or incomplete input.
"""

import argparse
import datetime
import re
import tempfile
import tarfile
from urllib.request import build_opener, HTTPRedirectHandler

from collections import Counter, defaultdict
import csv
from hashlib import sha256
from io import StringIO
import json
from pathlib import Path

COMMON = ("id", "category", "severity", "version", "message")
SCHEMAS = {
    "application.csv": COMMON + ("where defined",),
    "codelists.csv": COMMON + ("xpath", "codelist"),
    "rulesets.csv": COMMON + ("xpath", "rule type", "sub rule type", "guidance"),
}
LIMIT = 8 * 1024 * 1024
SOURCE = "https://github.com/IATI/validator-rule-tracker"
PARSER = 1


class Direct(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def describe(folder, revision, retrieved):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("Supply an immutable commit")
    rows, files = snapshot(folder)
    return {
        "repository": SOURCE,
        "revision": revision,
        "retrieved_utc": retrieved,
        "parser": PARSER,
        "sha256": files,
        "rows": row_counts(rows),
    }


def row_counts(rows):
    counts = Counter()
    for (family, version, rule), values in rows.items():
        if not rule.strip() or not version.strip():
            raise ValueError("Missing rule identity")
        counts[family, version] += sum(values.values())
    return {name: {v: n for (f, v), n in sorted(counts.items()) if f == name} for name in SCHEMAS}


def capture(folder, revision):
    """Download once, parse all members and create a new private snapshot only."""
    if not re.fullmatch(r"[0-9a-f]{40}", revision) or folder.exists() or folder.is_symlink():
        raise ValueError("Use a full commit and a new private directory")
    url = "https://codeload.github.com/IATI/validator-rule-tracker/tar.gz/" + revision
    with tempfile.TemporaryDirectory(dir=folder.parent) as work:
        tmp = Path(work)
        with build_opener(Direct).open(url, timeout=40) as response:
            data = response.read(LIMIT + 1)
        if len(data) > LIMIT:
            raise ValueError("Oversized archive")
        retrieved = datetime.datetime.now(datetime.UTC).isoformat()
        archive = tmp / "source.tar.gz"
        archive.write_bytes(data)
        prefix = "validator-rule-tracker-" + revision + "/"
        with tarfile.open(archive, mode="r|gz") as tar:
            for index, entry in enumerate(tar):
                if index >= 1000 or entry.offset_data + entry.size > LIMIT * 4:
                    raise ValueError("Archive bounds exceeded")
                if not entry.name.startswith(prefix):
                    if entry.isdir() and entry.name == prefix[:-1]:
                        continue
                    raise ValueError("Incorrect revision root")
                name = entry.name[len(prefix) :]
                if name in SCHEMAS or name in {"README.md", "LICENSE", "LICENSE.md", "NOTICE"}:
                    if not entry.isfile() or entry.size > LIMIT:
                        raise ValueError("Expected a small regular input")
                    with (tmp / name).open("xb") as out:
                        out.write(tar.extractfile(entry).read())
        receipt = describe(tmp, revision, retrieved)
        receipt["archive_sha256"] = sha256(data).hexdigest()
        (tmp / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
        # Reserve the destination only after every required input passes.
        folder.mkdir(mode=0o700)
        for member in sorted(tmp.iterdir(), key=lambda p: p.name == "receipt.json"):
            member.rename(folder / member.name)
        return receipt


def snapshot(folder):
    result, hashes = defaultdict(Counter), {}
    for name, fields in SCHEMAS.items():
        path = folder / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Expected a local regular file for {name}")
        with path.open("rb") as f:
            data = f.read(LIMIT + 1)
        if len(data) > LIMIT:
            raise ValueError(f"Inspect unexpected size of {name}")
        hashes[name] = sha256(data).hexdigest()
        reader = csv.reader(StringIO(data.decode("utf-8-sig"), newline=""), strict=True)
        # The published headings include whitespace before "sub rule type"
        # and after "guidance" and "codelist". Preserve data cells as supplied.
        header = [name.strip(" \t") for name in next(reader, [])]
        if sorted(header) != sorted(fields):
            raise ValueError(f"Review changed or duplicate headers in {name}")
        count = 0
        for row in reader:
            if not row:
                continue
            if len(row) != len(header):
                raise ValueError(f"Wrong field count at {name} line {reader.line_num}")
            values = dict(zip(header, row))
            # Keep literal version tokens and IDs, including leading zeroes.
            # A family/version/ID can have multiple distinct messages and paths.
            key = (name, values["version"], values["id"])
            result[key][tuple(values[k] for k in fields)] += 1
            count += 1
        if not count:
            raise ValueError(f"Review empty input for {name}")
    receipt = folder / "receipt.json"
    if receipt.exists() or receipt.is_symlink():
        if receipt.is_symlink() or not receipt.is_file() or receipt.stat().st_size > 65536:
            raise ValueError("Unsafe tracker receipt")
        meta = json.loads(receipt.read_bytes())
        if (
            not isinstance(meta, dict)
            or meta.get("sha256") != hashes
            or meta.get("repository") != SOURCE
            or type(meta.get("parser")) is not int
            or meta["parser"] != PARSER
            or meta.get("rows") != row_counts(result)
            or not isinstance(meta.get("retrieved_utc"), str)
            or datetime.datetime.fromisoformat(meta["retrieved_utc"]).utcoffset() != datetime.timedelta(0)
            or not re.fullmatch("[a-f0-9]{40}", str(meta.get("revision", "")))
        ):
            raise ValueError("Tracker receipt mismatch")
        if "archive_sha256" in meta:
            archive = folder / "source.tar.gz"
            if (
                archive.is_symlink()
                or not archive.is_file()
                or archive.stat().st_size > LIMIT
                or sha256(archive.read_bytes()).hexdigest() != meta["archive_sha256"]
            ):
                raise ValueError("Unexpected private archive")
    return result, hashes


def compare(before, after):
    a, hashes_a = snapshot(before)
    b, hashes_b = snapshot(after)
    changes, repeated = [], []
    for key in sorted(set(a) | set(b)):
        name, version, rule = key
        left, right = a[key], b[key]
        old_count, new_count = sum(left.values()), sum(right.values())
        item = {
            "file": name,
            "version": version,
            "id": rule,
            "old_rows": old_count,
            "new_rows": new_count,
        }
        if max(old_count, new_count) > 1:
            # Preserve reported multiplicities, including known repeated rows.
            repeated.append({**item, "old_distinct": len(left), "new_distinct": len(right)})
        if not version.strip() or not rule.strip():
            item["kind"] = "incomplete_identity"
        elif left == right:
            continue
        elif any(n > 1 for n in (*left.values(), *right.values())):
            item["kind"] = "duplicate_rows"
        elif not left:
            item["kind"] = "added"
        elif not right:
            item["kind"] = "removed"
        elif old_count == new_count == 1:
            old, new = next(iter(left)), next(iter(right))
            item["kind"] = "changed"
            item["fields"] = [k for k, x, y in zip(SCHEMAS[name], old, new) if x != y]
            if "severity" in item["fields"]:
                item["severity"] = [old[2], new[2]]
        else:
            item["kind"] = "multiple_matches"
        item["lost_rows"] = sum((left - right).values())
        item["gained_rows"] = sum((right - left).values())
        for label, delta in (("lost", left - right), ("gained", right - left)):
            item[label] = [
                {"row": dict(zip(SCHEMAS[name], row)), "count": count}
                for row, count in sorted(delta.items())
            ]
        changes.append(item)
    return {
        "before_sha256": hashes_a,
        "after_sha256": hashes_b,
        "raw_changed": sorted(k for k in hashes_a if hashes_a[k] != hashes_b[k]),
        "repeated_keys": repeated,
        "review": changes,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", metavar="COMMIT", help="Anonymous GET into a new private directory")
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path, nargs="?")
    args = parser.parse_args()
    try:
        if args.capture and args.after is None:
            print(json.dumps(capture(args.before, args.capture), indent=2))
            return 0
        if args.capture or not args.after:
            parser.error("Use --capture COMMIT NEW_DIRECTORY or BEFORE AFTER")
        report = compare(args.before, args.after)
    except (OSError, ValueError, csv.Error, tarfile.TarError) as e:
        parser.error(str(e))
    print(json.dumps(report, indent=2, sort_keys=True, ensure_ascii=True))
    return int(bool(report["review"] or report["raw_changed"]))


if __name__ == "__main__":
    raise SystemExit(main())
