"""Time named commands in rotating order and record wall time, CPU time and peak memory.

    python3 -B benchmarks/measure.py --runs 5 --out results.json \
        NAME='command to time' [NAME.reset='untimed command before each run'] \
        [--server postgres=PID] ...

Each round runs every command once and starts one place later than the round
before, so no tool always runs first or last. Untimed warm-up rounds come first.

For each run the report holds:

  wall_s         elapsed time of the command
  cpu_s          user and system CPU of the command and every child it waited for
  peak_rss       largest resident size of any single process of the command
  tree_rss       largest sampled sum over all of its processes at one moment.
                 Missing when the command ended before the first sample.
  servers        for each --server, CPU used and the largest sampled resident
                 sum of that process and its children while the command ran

Sampling starts 0.2 s into a command, so a faster command is never disturbed.
Shared memory is counted once per process, so a sum over a database server's
processes overstates it. Server CPU misses a child that starts and exits
between two samples.
"""

import argparse
import collections
import json
import os
import platform
import statistics
import subprocess
import sys
import threading
import time

INTERVAL = 0.2


def seconds(text):
    """Parse the cumulative CPU time printed by ps, such as 1:02.50 or 3-01:02:03."""
    days, _, clock = text.rpartition("-")
    total = 0.0
    for part in clock.split(":"):
        total = total * 60 + float(part)
    return total + 86400 * int(days or 0)


def processes():
    listing = subprocess.run(
        ["ps", "-A", "-o", "pid=,ppid=,rss=,time="], capture_output=True, text=True
    ).stdout
    table = {}
    for line in listing.splitlines():
        parts = line.split()
        if len(parts) == 4:
            table[int(parts[0])] = (int(parts[1]), int(parts[2]) * 1024, seconds(parts[3]))
    return table


def family(table, root):
    children = collections.defaultdict(list)
    for pid, (parent, _, _) in table.items():
        children[parent].append(pid)
    found, queue = [], [root]
    while queue:
        pid = queue.pop()
        if pid in table:
            found.append(pid)
        queue.extend(children.get(pid, []))
    return found


class Watch:
    """Follows one process and its children across samples."""

    def __init__(self, root):
        self.root, self.peak, self.first, self.last = root, None, {}, {}

    def see(self, table, opening=False):
        members = family(table, self.root)
        if members:
            self.peak = max(self.peak or 0, sum(table[pid][1] for pid in members))
        for pid in members:
            # A process that already ran before the command keeps its earlier CPU out of the count.
            self.first.setdefault(pid, table[pid][2] if opening else 0.0)
            self.last[pid] = table[pid][2]

    def cpu(self):
        return sum(self.last[pid] - self.first[pid] for pid in self.last)


def run(command, log, servers):
    watches = {name: Watch(pid) for name, pid in servers.items()}
    table = processes()
    for watch in watches.values():
        watch.see(table, opening=True)
    done = threading.Event()
    start = time.perf_counter()
    with open(log, "wb") as output:
        child = subprocess.Popen(["bash", "-c", command], stdout=output, stderr=subprocess.STDOUT)
    own = Watch(child.pid)

    def sample():
        while not done.wait(INTERVAL):
            table = processes()
            own.see(table)
            for watch in watches.values():
                watch.see(table)

    sampler = threading.Thread(target=sample, daemon=True)
    sampler.start()
    _, status, usage = os.wait4(child.pid, 0)
    wall = time.perf_counter() - start
    done.set()
    sampler.join()
    child.returncode = os.waitstatus_to_exitcode(status)
    table = processes()
    for watch in watches.values():
        watch.see(table)
    return {
        "exit": child.returncode,
        "wall_s": round(wall, 4),
        "cpu_s": round(usage.ru_utime + usage.ru_stime, 4),
        "peak_rss": usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024),
        "tree_rss": own.peak,
        "servers": {
            name: {"cpu_s": round(watch.cpu(), 2), "tree_rss": watch.peak}
            for name, watch in watches.items()
        },
    }


def middle(runs, key):
    values = [key(r) for r in runs if key(r) is not None]
    return statistics.median(values) if values else None


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--warmup", type=int, default=1)
    parser.add_argument("--out", required=True)
    parser.add_argument("--logs", default=None, help="directory for command output")
    parser.add_argument("--accept", default="0", help="comma separated exit codes that count as success")
    parser.add_argument("--server", action="append", default=[], metavar="NAME=PID")
    parser.add_argument("--note", action="append", default=[], metavar="KEY=VALUE")
    parser.add_argument("commands", nargs="+")
    args = parser.parse_args()
    accept = {int(code) for code in args.accept.split(",")}
    servers = {name: int(pid) for name, _, pid in (s.partition("=") for s in args.server)}
    timed, resets = {}, {}
    for item in args.commands:
        name, _, command = item.partition("=")
        (resets if name.endswith(".reset") else timed)[name.removesuffix(".reset")] = command
    logs = args.logs or os.path.dirname(os.path.abspath(args.out))
    os.makedirs(logs, exist_ok=True)
    names = list(timed)
    results = {name: [] for name in names}
    load_before = os.getloadavg()
    for round_number in range(args.warmup + args.runs):
        first = round_number % len(names)
        for name in names[first:] + names[:first]:
            if name in resets:
                subprocess.check_call(["bash", "-c", resets[name]], stdout=subprocess.DEVNULL)
            outcome = run(timed[name], os.path.join(logs, f"{name}.log"), servers)
            if outcome["exit"] not in accept:
                sys.exit(f"{name} exited with {outcome['exit']}. See {logs}/{name}.log")
            if round_number >= args.warmup:
                results[name].append(outcome)
                print(f"{name} run {len(results[name])}: {outcome['wall_s']} s", flush=True)
    summary = {}
    for name, runs in results.items():
        walls = [r["wall_s"] for r in runs]
        summary[name] = {
            "command": timed[name],
            "wall_median_s": statistics.median(walls),
            "wall_min_s": min(walls),
            "wall_max_s": max(walls),
            "cpu_median_s": middle(runs, lambda r: r["cpu_s"]),
            "peak_rss_median": middle(runs, lambda r: r["peak_rss"]),
            "tree_rss_median": middle(runs, lambda r: r["tree_rss"]),
            "servers": {
                server: {
                    "cpu_median_s": middle(runs, lambda r: r["servers"][server]["cpu_s"]),
                    "tree_rss_median": middle(runs, lambda r: r["servers"][server]["tree_rss"]),
                }
                for server in servers
            },
            "runs": runs,
        }
    report = {
        "environment": {
            "platform": platform.platform(),
            "machine": platform.machine(),
            "cpus": os.cpu_count(),
            "python": platform.python_version(),
            "load_average_before": load_before,
            "load_average_after": os.getloadavg(),
            **dict(note.split("=", 1) for note in args.note),
        },
        "warmup_rounds": args.warmup,
        "measured_rounds": args.runs,
        "results": summary,
    }
    with open(args.out, "w") as out:
        json.dump(report, out, indent=1)
        out.write("\n")
    for name, row in summary.items():
        memory = max(row["peak_rss_median"] or 0, row["tree_rss_median"] or 0) / 1e6
        print(
            f"{name}: median {row['wall_median_s']} s, range {row['wall_min_s']} to "
            f"{row['wall_max_s']} s, CPU {row['cpu_median_s']} s, peak {memory:.0f} MB"
        )


if __name__ == "__main__":
    main()
