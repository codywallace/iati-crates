"""Join the two local reports by a SHA-256 of the member name."""

import json
from pathlib import Path
import sys
from collections import Counter


def main():
    if len(sys.argv) != 4:
        raise SystemExit(
            "usage: agree.py MIRROR_INVENTORY RUST_REPORT XSD_LARGE_REPORT"
        )
    import hashlib

    audit = json.loads(Path(sys.argv[1]).read_text())[0]
    entries = {
        hashlib.sha256(row["member"].encode()).hexdigest(): row
        for row in audit["outcomes"]
        if row["status"] == "Verified" and row["version"] in ("2.01", "2.02", "2.03")
    }
    rust = json.loads(Path(sys.argv[2]).read_text())
    xsd = json.loads(Path(sys.argv[3]).read_text())
    if set(rust) != set(entries) or set(xsd) != {
        k for k, row in entries.items() if row["bytes"] > 1 << 20
    }:
        raise ValueError("Incomplete outcomes or mismatched inputs")
    counts = Counter()
    bad = []
    for k, (version, status) in xsd.items():
        v, verdict = rust[k]
        ok = status == "accepted"
        passed = verdict == "accepted"
        counts[version, ok, passed] += 1
        if version != v or v != entries[k]["version"] or ok != passed:
            bad.append(k)
        if verdict == "limit":
            print("Reader limit", k, version, "independent result", status)
    for k, n in sorted(counts.items()):
        print(k, n)
    print("Large documents", len(xsd), "differences", len(bad))
    if bad:
        raise ValueError("Unresolved member hashes " + str(bad[:12]))


if __name__ == "__main__":
    main()
