"""Time the journey from nothing installed to a first correct answer.

    python benchmarks/ttfsq.py WORK_DIR [--journey NAME ...] [--binary PATH] [--out FILE]

WORK_DIR must not exist. Every cache, toolchain and build directory is created
inside it, so nothing installed for an earlier run can shorten a later one.
What the machine already had is listed under "preinstalled" in the result.

Journeys, each timed step by step:

  toolchain  Install Rust with rustup into WORK_DIR. Needs the network.
  command    Build the iati command from this checkout with empty Cargo caches,
             then sample, first answer, first Parquet export and a rerun.
  rust       A new Cargo project using the released crate and the README example.
  binary     The built command copied to an empty directory and run without Cargo.
             This stands in for a downloaded release. No release exists yet, so
             the download itself is not timed.
  analyst    A new Python environment with DuckDB and Polars, then the first
             question asked of the Parquet files in SQL and as a lazy dataframe.

The first answer is checked against the bundled sample's known disbursements.
A wrong answer fails the journey. The network steps download from the Rust and
Python package registries and send no project or personal detail.
"""

import argparse
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import time
import tomllib
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
# Type 3 rows of the bundled sample: period, currency, transactions, amount.
ANSWER = [
    ("2017", "CNY", "2", "350070"),
    ("2017", "GBP", "1", "800"),
    ("2019", "USD", "1", "75"),
    ("2020", "GBP", "2", "200"),
    ("2020", "USD", "3", "460"),
]
SQL = """
SELECT CAST(year(transaction_date) AS VARCHAR), currency, CAST(count(*) AS VARCHAR),
       CAST(CAST(sum(amount) AS BIGINT) AS VARCHAR)
FROM transactions WHERE type_code = '3' GROUP BY ALL ORDER BY ALL
"""
# The command writes the views, so the files of one export are named and none is guessed.
DUCKDB = f"""
import subprocess
import duckdb
views = subprocess.run(["iati", "sql", "iati-data"], check=True, capture_output=True, text=True).stdout
duckdb.sql(views)
for row in duckdb.sql({SQL!r}).fetchall():
    print(','.join(row))
"""
POLARS = """
import subprocess
import polars as pl
listed = subprocess.run(
    ["iati", "files", "iati-data", "transactions"], check=True, capture_output=True, text=True
).stdout.splitlines()
rows = (
    pl.scan_parquet(listed)
    .filter(pl.col("type_code") == "3")
    .group_by(pl.col("transaction_date").dt.year().alias("year"), "currency")
    .agg(pl.len().alias("transactions"), pl.col("amount").sum())
    .sort("year", "currency")
    .collect()
)
for year, currency, count, amount in rows.iter_rows():
    print(f"{year},{currency},{count},{int(amount)}")
"""


class Journey:
    def __init__(self, name, env):
        self.name, self.env, self.steps = name, env, []

    def step(self, label, command, cwd, *, typed=True, expect=None):
        """Run one command. `typed` marks a command the person enters themselves."""
        begin = time.perf_counter()
        done = subprocess.run(command, cwd=cwd, env=self.env, capture_output=True, text=True)
        seconds = time.perf_counter() - begin
        shown = command if isinstance(command, str) else " ".join(map(str, command))
        self.steps.append(
            {"step": label, "seconds": round(seconds, 3), "typed": typed, "command": shown}
        )
        if done.returncode:
            sys.exit(f"{self.name}: {label} failed\n{done.stdout[-2000:]}\n{done.stderr[-2000:]}")
        if expect is not None and not expect(done.stdout):
            sys.exit(f"{self.name}: {label} gave an unexpected answer\n{done.stdout[-2000:]}")
        print(f"{self.name:10} {label:28} {seconds:9.3f} s", flush=True)
        return done.stdout

    def result(self, first_answer):
        labels = [s["step"] for s in self.steps]
        upto = labels.index(first_answer) + 1
        return {
            "steps": self.steps,
            "first_answer_step": first_answer,
            "seconds_to_first_answer": round(sum(s["seconds"] for s in self.steps[:upto]), 3),
            "typed_commands_to_first_answer": sum(s["typed"] for s in self.steps[:upto]),
            "seconds_total": round(sum(s["seconds"] for s in self.steps), 3),
        }


def csv_answer(text):
    rows = [tuple(line.split(",")) for line in text.strip().splitlines()]
    return [row[-4:] for row in rows if row[-4:][0] != "period"] == ANSWER


def clean_env(work, *paths):
    """Only what a fresh login has, plus the directories this run created."""
    return {
        "HOME": str(work / "home"),
        "PATH": os.pathsep.join([*map(str, paths), "/usr/bin", "/bin", "/usr/sbin", "/sbin"]),
        "CARGO_HOME": str(work / "rust/cargo"),
        "RUSTUP_HOME": str(work / "rust/rustup"),
        "CARGO_TARGET_DIR": str(work / "target"),
        "UV_CACHE_DIR": str(work / "uv-cache"),
        "LANG": "en_US.UTF-8",
        "TMPDIR": str(work / "tmp"),
    }


def toolchain(work):
    env = clean_env(work)
    run = Journey("toolchain", env)
    script = work / "rustup-init.sh"
    run.step(
        "download installer",
        ["curl", "--proto", "=https", "--tlsv1.2", "-sSf", "https://sh.rustup.rs", "-o", script],
        work,
    )
    run.step(
        "install Rust",
        ["sh", script, "-y", "--no-modify-path", "--profile", "minimal"],
        work,
    )
    version = run.step("rustc --version", [work / "rust/cargo/bin/rustc", "--version"], work, typed=False)
    found = run.result("install Rust")
    found["rustc"] = version.strip()
    return found


def command(work):
    cargo = work / "rust/cargo/bin"
    if not (cargo / "cargo").exists():
        sys.exit("command: run the toolchain journey first")
    env = clean_env(work, cargo)
    run = Journey("command", env)
    source = work / "checkout"
    # The command is not in a release yet. Copy this checkout without its build output.
    shutil.copytree(
        REPO,
        source,
        ignore=shutil.ignore_patterns("target", ".git", "local-docs", ".env", ".venv", "__pycache__"),
    )
    # One typed command downloads the dependencies it needs and builds in release mode.
    run.step("download and build", ["cargo", "install", "--locked", "--path", "crates/iati-cli"], source)
    desk = work / "desk-command"
    desk.mkdir()
    run.step("sample data", ["iati", "sample", "demo"], desk)
    run.step(
        "first answer",
        ["iati", "totals", "demo", "--type", "3", "--format", "csv"],
        desk,
        expect=csv_answer,
    )
    run.step("first Parquet export", ["iati", "export", "demo", "--out", "iati-data", "--quiet"], desk)
    run.step("rerun export", ["iati", "export", "demo", "--out", "iati-data", "--quiet"], desk)
    run.step("verify", ["iati", "verify", "iati-data"], desk)
    run.step(
        "repeat answer",
        ["iati", "totals", "demo", "--type", "3", "--format", "csv"],
        desk,
        expect=csv_answer,
    )
    # The same build again from the downloaded sources, to separate compiling from downloading.
    again = dict(env, CARGO_TARGET_DIR=str(work / "target-again"))
    begin = time.perf_counter()
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--offline", "--quiet", "-p", "iati-cli"],
        cwd=source,
        env=again,
        check=True,
    )
    found = run.result("first answer")
    found["compile_only_seconds"] = round(time.perf_counter() - begin, 3)
    found["binary_bytes"] = (cargo / "iati").stat().st_size
    found["source_bytes"] = sum(f.stat().st_size for f in source.rglob("*") if f.is_file())
    found["not_timed"] = "Getting the source. The command is not in a release yet."
    return found


def rust(work):
    cargo = work / "rust/cargo/bin"
    if not (cargo / "cargo").exists():
        sys.exit("rust: run the toolchain journey first")
    env = clean_env(work, cargo)
    # A separate registry cache and build directory: nothing from the command journey is reused.
    env["CARGO_HOME"] = str(work / "rust/cargo-registry-consumer")
    env["CARGO_TARGET_DIR"] = str(work / "target-consumer")
    env["RUSTUP_TOOLCHAIN"] = "stable"
    run = Journey("rust", env)
    page = (REPO / "README.md").read_text(encoding="utf-8")
    code = re.search(r"<!-- iati:example -->\n```rust\n(.*?)\n```", page, re.S).group(1)
    version = tomllib.loads((REPO / ".github/registry.toml").read_text())["snapshot"]["version"]
    run.step("cargo new", ["cargo", "new", "--quiet", "first-query"], work)
    project = work / "first-query"
    # Two edits the person makes by hand: one dependency line and the README program.
    with open(project / "Cargo.toml", "a", encoding="utf-8") as manifest:
        manifest.write(f'iati = {{ package = "iati-crates", version = "{version}" }}\n')
    (project / "src/main.rs").write_text(code + "\n", encoding="utf-8")
    shutil.copyfile(REPO / "crates/iati-crates/tests/data/wwf.xml", project / "activities.xml")
    answered = lambda out: "350070" in out and "800" in out  # noqa: E731
    run.step("download dependencies", ["cargo", "fetch"], project, typed=False)
    run.step("first answer", ["cargo", "run", "--quiet", "--offline"], project, expect=answered)
    run.step("repeat answer", ["cargo", "run", "--quiet", "--offline"], project, expect=answered)
    (project / "src/main.rs").write_text(code + "\n// edited\n", encoding="utf-8")
    run.step("answer after an edit", ["cargo", "run", "--quiet", "--offline"], project, expect=answered)
    found = run.result("first answer")
    found["released_version"] = version
    found["hand_edits"] = ["one dependency line in Cargo.toml", "src/main.rs from the README", "activities.xml"]
    return found


def binary(work, built):
    desk = work / "desk-binary"
    (desk / "bin").mkdir(parents=True)
    shutil.copyfile(built, desk / "bin/iati")
    os.chmod(desk / "bin/iati", 0o755)
    env = clean_env(work, desk / "bin")
    run = Journey("binary", env)
    run.step("start", ["iati", "--version"], desk, typed=False)
    run.step("sample data", ["iati", "sample", "demo"], desk)
    run.step(
        "first answer",
        ["iati", "totals", "demo", "--type", "3", "--format", "csv"],
        desk,
        expect=csv_answer,
    )
    run.step("first Parquet export", ["iati", "export", "demo", "--out", "iati-data", "--quiet"], desk)
    run.step("rerun export", ["iati", "export", "demo", "--out", "iati-data", "--quiet"], desk)
    run.step(
        "answer in US dollars",
        ["iati", "totals", "demo", "--type", "3", "--to", "USD", "--rates", "demo/rates.json", "--format", "csv"],
        desk,
    )
    found = run.result("first answer")
    found["binary_bytes"] = Path(built).stat().st_size
    tool = ["otool", "-L"] if sys.platform == "darwin" else ["ldd"]
    listed = subprocess.run([*tool, str(built)], capture_output=True, text=True).stdout
    found["linked_libraries"] = [line.split()[0] for line in listed.splitlines()[1:] if line.strip()]
    found["not_timed"] = "Downloading the executable. No release exists yet."
    return found


def analyst(work):
    desk = work / "desk-binary"
    if not (desk / "iati-data/manifest.json").exists():
        sys.exit("analyst: run the binary journey first")
    uv = shutil.which("uv")
    if not uv:
        sys.exit("analyst: uv is not installed")
    # The command from the binary journey writes the views and lists the files.
    env = clean_env(work, desk / "bin", Path(uv).parent)
    # uv downloads its own Python into the work directory, so none is reused.
    env["UV_PYTHON_INSTALL_DIR"] = str(work / "uv-python")
    run = Journey("analyst", env)
    run.step("install Python", ["uv", "python", "install", "--quiet", "3.12"], desk)
    run.step("create environment", ["uv", "venv", "--quiet", "--python", "3.12", "env"], desk)
    run.step(
        "install DuckDB and Polars",
        ["uv", "pip", "install", "--quiet", "--python", "env/bin/python", "duckdb", "polars"],
        desk,
    )
    (desk / "first.py").write_text(DUCKDB, encoding="utf-8")
    (desk / "frame.py").write_text(POLARS, encoding="utf-8")
    run.step("first answer in SQL", ["env/bin/python", "first.py"], desk, expect=csv_answer)
    run.step("repeat answer in SQL", ["env/bin/python", "first.py"], desk, expect=csv_answer)
    run.step("answer as a dataframe", ["env/bin/python", "frame.py"], desk, expect=csv_answer)
    found = run.result("first answer in SQL")
    listed = subprocess.run(
        ["uv", "pip", "freeze", "--python", "env/bin/python"], cwd=desk, env=env, capture_output=True, text=True
    ).stdout
    found["packages"] = listed.split()
    found["needs"] = "A dataset written by iati export. Its seconds are in the binary journey."
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("work", type=Path)
    parser.add_argument(
        "--journey",
        action="append",
        choices=("toolchain", "command", "rust", "binary", "analyst"),
        help="default: all five in this order",
    )
    parser.add_argument("--binary", type=Path, default=REPO / "target/dist/iati")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=False)
    for name in ("home", "tmp"):
        (work / name).mkdir()
    chosen = args.journey or ["toolchain", "command", "rust", "binary", "analyst"]
    report = {
        "machine": {
            "platform": platform.platform(),
            "cpus": os.cpu_count(),
            "load_average_before": os.getloadavg(),
        },
        "preinstalled": {
            "compiler and linker": subprocess.run(
                ["cc", "--version"], capture_output=True, text=True
            ).stdout.splitlines()[:1],
            "curl": bool(shutil.which("curl")),
            "uv": subprocess.run(["uv", "--version"], capture_output=True, text=True).stdout.strip()
            if shutil.which("uv")
            else None,
        },
        "journeys": {},
    }
    for name in chosen:
        if name == "binary":
            if not args.binary.exists():
                sys.exit(f"binary: build {args.binary} first")
            report["journeys"][name] = binary(work, args.binary)
        else:
            report["journeys"][name] = globals()[name](work)
    report["machine"]["load_average_after"] = os.getloadavg()
    # The result is meant to be shared, so it names no local directory.
    text = json.dumps(report, indent=1) + "\n"
    for place, label in ((str(work), "WORK_DIR"), (str(REPO), "REPO"), (str(Path.home()), "~")):
        text = text.replace(place, label)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    print()
    for name, found in report["journeys"].items():
        print(
            f"{name:10} first answer after {found['seconds_to_first_answer']:8.3f} s"
            f" and {found['typed_commands_to_first_answer']} typed commands"
        )


if __name__ == "__main__":
    main()
