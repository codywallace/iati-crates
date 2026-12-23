"""Compare what two versions of the libraries made of the same publications.

    python3 -B benchmarks/versions/compare.py OLD.tsv NEW.tsv

Each file is the output of the `versions` program. The run fails when a publication that
both versions read has different counts or totals, or when the newer version refuses a
publication the older one read. Publications that only the newer version reads are
counted, because a release may read more.
"""

import sys


def load(path):
    rows = {}
    with open(path, encoding="utf-8", errors="replace") as source:
        for line in source:
            name, *rest = line.rstrip("\n").split("\t")
            if name in rows:
                raise SystemExit(f"{path}: {name!r} is listed twice")
            rows[name] = rest
    return rows


def main(old_path, new_path):
    old, new = load(old_path), load(new_path)
    if old.keys() != new.keys():
        raise SystemExit("The two runs list different publications")
    both = same = refused = gained = lost = 0
    transactions = gained_activities = gained_transactions = 0
    different = []
    for name in sorted(old):
        before, after = old[name], new[name]
        if before[0] == "refused" and after[0] == "refused":
            refused += 1
        elif before[0] == "refused":
            gained += 1
            gained_activities += int(after[1])
            gained_transactions += int(after[2])
        elif after[0] == "refused":
            lost += 1
            different.append(name)
        else:
            both += 1
            if before == after:
                same += 1
                transactions += int(before[2])
            else:
                different.append(name)
    print(f"{len(old)} publications")
    print(f"{refused} refused by both versions")
    print(f"{both} read by both versions")
    print(f"{same} of those identical in counts, strict totals and lenient totals")
    print(f"{transactions} transactions in the identical publications")
    print(f"{gained} read only by the newer version")
    print(f"{gained_activities} activities and {gained_transactions} transactions in those")
    print(f"{lost} read only by the older version")
    for name in different[:20]:
        print("differs:", name.encode("unicode_escape").decode(), old[name], new[name])
    if different:
        raise SystemExit(f"{len(different)} publications differ")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    main(sys.argv[1], sys.argv[2])
