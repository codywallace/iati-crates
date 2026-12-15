"""Check the JSON Lines viewer, issue cardinality and separate money grain."""

import hashlib
import json
import sqlite3
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "crates/iati-validator"


def require(ok):
    if not ok:
        raise SystemExit("Viewer or cardinality mismatch")


def run():
    p = subprocess.run(
        [
            "cargo",
            "build",
            "--locked",
            "--offline",
            "--example",
            "inspect",
            "--message-format=json",
        ],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        check=True,
    )
    exe = next(
        o["executable"]
        for line in p.stdout.splitlines()
        if (o := json.loads(line)).get("executable")
        and o["target"]["name"] == "inspect"
    )
    source = (ROOT / "tests/data/published.json").read_bytes()

    def view(*args):
        output = subprocess.run(
            [exe, *args], input=source, capture_output=True, check=True
        )
        rows = [json.loads(line) for line in output.stdout.splitlines()]
        require(
            rows[0]["kind"] == "document"
            and all(
                r["report_sha256"] == hashlib.sha256(source).hexdigest() for r in rows
            )
        )
        return rows

    summary = view()
    require(
        len(summary) == 1 and summary[0]["status"] == "Error" and summary[0]["valid"]
    )
    full = view("--messages")
    require(len(full) == 4 and full[:1] == summary)
    for severity in ["warning", "error", "advisory"]:
        filtered = view("--messages", "--severity", severity)
        require(
            len(filtered) == 2
            and filtered[0] == summary[0]
            and filtered[1]["issue"]["severity"] == severity
        )
    hits = view("--messages", "--identifier", "XM-DEMO-01")
    require(len(hits) == 3 and hits[1]["scope"] == "file")
    just_one = view(
        "--messages",
        "--identifier",
        "XM-DEMO-01",
        "--record-only",
        "--category",
        "financial",
        "--rule",
        "9.90.1",
    )
    require(just_one == [summary[0], full[2]] and just_one[1]["ordinal"] == 2)
    require(len(view("--messages", "--identifier", "XM-DEMO-03", "--record-only")) == 1)
    compact = json.loads(source)
    del compact["report"]["errors"]
    require(
        subprocess.run(
            [exe, "--messages"],
            input=json.dumps(compact).encode(),
            check=False,
            capture_output=True,
        ).returncode
        != 0
    )
    # One signed flow per source occurrence. Two contexts on one rule must not double the flow.
    db = sqlite3.connect(":memory:")
    db.executescript("""
    CREATE TABLE flow(report TEXT, seq INT, identifier TEXT, cents INT, PRIMARY KEY(report,seq));
    CREATE TABLE message(report TEXT, seq INT, identifier TEXT, severity TEXT, PRIMARY KEY(report,seq));
    CREATE TABLE context(report TEXT, seq INT, ordinal INT, PRIMARY KEY(report,seq,ordinal));
    """)
    sha = summary[0]["report_sha256"]
    db.executemany(
        "INSERT INTO flow VALUES (?,?,?,?)",
        [
            (sha, 1, "XM-DEMO-01", 10000),
            (sha, 2, "XM-DEMO-01", -2000),
            (sha, 3, "XM-DEMO-02", 5000),
        ],
    )
    for _ in range(2):
        for item in full[1:]:
            i = item["ordinal"]
            db.execute(
                "INSERT OR IGNORE INTO message VALUES (?,?,?,?)",
                (sha, i, item["identifier"], item["issue"]["severity"]),
            )
            for j, _ in enumerate(item["issue"]["context"], 1):
                db.execute("INSERT OR IGNORE INTO context VALUES (?,?,?)", (sha, i, j))
    require(db.execute("SELECT COUNT(*) FROM message").fetchone() == (3,))
    require(db.execute("SELECT COUNT(*) FROM context").fetchone() == (4,))
    total = db.execute("SELECT SUM(cents) FROM flow").fetchone()[0]
    scoped = db.execute("""SELECT SUM(cents) FROM flow f WHERE EXISTS
      (SELECT 1 FROM message m WHERE m.report=f.report AND m.identifier=f.identifier AND m.severity='error')""").fetchone()[
        0
    ]
    require(total == 13000 and scoped == 8000)
    db.close()
    print(
        "Summary, message filters, original ordinals, scope and missing-detail checks passed."
    )
    print(
        "SQLite synthetic replay twice. Three messages, four contexts, three flows. Total 13000 cents. Error-linked subset 8000 cents."
    )


if __name__ == "__main__":
    run()
