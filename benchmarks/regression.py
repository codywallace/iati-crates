"""Fail when the command needs clearly more processor time or memory than a recorded baseline.

    python3 -B benchmarks/regression.py [--binary target/dist/iati] [--baseline FILE]
                                        [--runs 5] [--tolerance 1.5] [--update]

The script writes the deterministic 100,000 transaction corpus to a temporary
directory, checks the command's totals against the generator's own answers and
then runs each workload on one thread. It keeps the smallest processor time of
the runs, which is the run other programs disturbed least, and the median peak
memory. Elapsed time is not compared, because it follows whatever else the
machine is doing.

--update records this machine's figures as the baseline. Without it, a workload
that needs more than TOLERANCE times the recorded processor time, or more than
1.3 times the recorded memory, fails with exit status 1. Processor time is only
enforced on the processor that recorded the baseline, and memory only on the
same operating system and architecture. Elsewhere the figures are printed.
"""

import argparse
import json
import os
import platform
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
MEMORY_TOLERANCE = 1.3
# Each workload starts from an empty destination, so it never measures a replay.
WORKLOADS = {
    "totals": ["totals", "{corpus}", "--jobs", "1", "--format", "csv"],
    "totals by recipient": ["totals", "{corpus}", "--jobs", "1", "--by", "recipient", "--format", "csv"],
    "totals in US dollars": [
        "totals", "{corpus}", "--jobs", "1", "--to", "USD", "--rates", "{rates}", "--format", "csv",
    ],
    "export": ["export", "{corpus}", "--out", "{out}", "--jobs", "1", "--quiet"],
    "export with full model": ["export", "{corpus}", "--out", "{out}", "--jobs", "1", "--full", "--quiet"],
}


def machine():
    name = platform.processor() or platform.machine()
    if sys.platform == "darwin":
        found = subprocess.run(
            ["sysctl", "-n", "machdep.cpu.brand_string"], capture_output=True, text=True
        ).stdout.strip()
        name = found or name
    return {
        "platform": platform.platform(),
        "system": platform.system(),
        "architecture": platform.machine(),
        "processor": name,
        "cpus": os.cpu_count(),
    }


def measure(command):
    """Processor seconds and peak resident bytes of one run."""
    child = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    errors = child.stderr.read()
    _, status, usage = os.wait4(child.pid, 0)
    if status:
        sys.exit(f"{' '.join(command)} failed\n{errors.decode(errors='replace')[-2000:]}")
    peak = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    return usage.ru_utime + usage.ru_stime, peak


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--binary", type=Path, default=HERE.parent / "target/dist/iati")
    parser.add_argument("--baseline", type=Path, default=HERE / "baseline.json")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--tolerance", type=float, default=1.5)
    parser.add_argument("--update", action="store_true")
    args = parser.parse_args()
    if not args.binary.exists():
        sys.exit(f"Build {args.binary} first: cargo build --locked --profile dist -p iati-cli")
    if not args.update and not args.baseline.exists():
        sys.exit(f"{args.baseline} is missing. Record one with --update")

    measured = {}
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        corpus = scratch / "corpus"
        subprocess.run(
            [sys.executable, "-B", str(HERE / "synthetic.py"), str(corpus)],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        # A fast wrong answer is not a result. Check the totals before timing anything.
        totals = scratch / "totals.csv"
        with open(totals, "wb") as sink:
            subprocess.run(
                [str(args.binary), "totals", str(corpus), "--format", "csv"],
                check=True,
                stdout=sink,
                stderr=subprocess.DEVNULL,
            )
        subprocess.run(
            [sys.executable, "-B", str(HERE / "check_totals.py"), str(corpus / "expected.json"), str(totals)],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        places = {"corpus": str(corpus), "rates": str(scratch / "corpus-rates.json")}
        for name, template in WORKLOADS.items():
            runs = []
            for number in range(args.runs + 1):
                places["out"] = str(scratch / f"out-{len(measured)}-{number}")
                command = [str(args.binary)] + [part.format(**places) for part in template]
                runs.append(measure(command))
            runs = runs[1:]  # The first run warms the file cache.
            measured[name] = {
                "cpu_s": round(min(cpu for cpu, _ in runs), 4),
                "peak_rss": int(statistics.median(peak for _, peak in runs)),
            }

    here = machine()
    version = subprocess.run([str(args.binary), "--version"], capture_output=True, text=True).stdout.strip()
    if args.update:
        report = {
            "machine": here,
            "command": version,
            "corpus": "synthetic.py defaults: 20 files, 5,000 activities, 100,000 transactions",
            "method": f"one thread, smallest processor time and median peak memory of {args.runs} runs",
            "workloads": measured,
        }
        args.baseline.write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8")
        print(f"Recorded {args.baseline}")
    recorded = json.loads(args.baseline.read_text(encoding="utf-8"))
    then = recorded["machine"]
    # An operating system update changes the platform text and is not another machine.
    alike = all(then.get(key) == here[key] for key in ("system", "architecture"))
    same = alike and all(then.get(key) == here[key] for key in ("processor", "cpus"))
    if not alike:
        print("The baseline is from another kind of machine. Nothing is enforced.")
    elif not same:
        print("The baseline is from another processor. Processor time is shown and memory is enforced.")
    failures = []
    print(f"{'workload':24} {'processor s':>12} {'baseline':>9} {'ratio':>6} {'peak MB':>8} {'baseline':>9} {'ratio':>6}")
    for name, now in measured.items():
        before = recorded["workloads"].get(name)
        if before is None:
            print(f"{name:24} {now['cpu_s']:12.3f} {'new':>9} {'':>6} {now['peak_rss'] / 1e6:8.1f} {'new':>9}")
            continue
        cpu, memory = now["cpu_s"] / before["cpu_s"], now["peak_rss"] / before["peak_rss"]
        print(
            f"{name:24} {now['cpu_s']:12.3f} {before['cpu_s']:9.3f} {cpu:6.2f} "
            f"{now['peak_rss'] / 1e6:8.1f} {before['peak_rss'] / 1e6:9.1f} {memory:6.2f}"
        )
        if same and cpu > args.tolerance:
            failures.append(f"{name}: {cpu:.2f} times the recorded processor time")
        if alike and memory > MEMORY_TOLERANCE:
            failures.append(f"{name}: {memory:.2f} times the recorded memory")
    for line in failures:
        print(line, file=sys.stderr)
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
