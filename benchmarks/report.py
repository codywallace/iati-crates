"""Print the Markdown table for one results file written by measure.py.

    python benchmarks/report.py RESULTS.json --transactions 100000 [--save DIR]

Elapsed time is the median with its range. Processor seconds add the command's
own processes to the servers it used, sampled while it ran. Memory is the peak
of the largest single process, then the sampled total of the command's process
tree, then the servers. A server shares pages between its processes, so its
total overstates what it holds.

--save DIR copies results.json, validation.txt and sizes.txt from the run into DIR
for publication. The checkout, the benchmark home and the home directory are
replaced by $REPO, $IATI_BENCH_HOME and ~, so no local path is published.
"""

import argparse
import json
import os
from pathlib import Path

# Which servers do part of each command's work. Idle servers are left out of its cost.
USES = {
    "crates-postgres": ("postgres",),
    "iati-tables": ("postgres",),
    "iati-cloud-index": ("solr", "mongo"),
    "iati-cloud-refresh": ("solr", "mongo"),
}


def megabytes(count):
    return "" if not count else f"{count / 1e6:,.0f}"


def save(run, destination):
    """Copy a run's small text results with local paths replaced."""
    repo = str(Path(__file__).resolve().parent.parent)
    home = os.environ.get("IATI_BENCH_HOME")
    places = [(repo, "$REPO"), (str(Path.home()), "~")]
    if home:
        # A temporary directory can have two spellings. Replace both, longest first.
        spellings = {home.rstrip("/"), str(Path(home).resolve())}
        places = [(place, "$IATI_BENCH_HOME") for place in spellings] + places
    places.sort(key=lambda pair: -len(pair[0]))
    destination.mkdir(parents=True, exist_ok=True)
    for name in ("results.json", "validation.txt", "sizes.txt"):
        source = run / name
        if not source.exists():
            continue
        text = source.read_text(encoding="utf-8")
        for place, label in places:
            text = text.replace(place, label)
        (destination / name).write_text(text, encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("results")
    parser.add_argument("--transactions", type=int, required=True)
    parser.add_argument("--save", type=Path)
    args = parser.parse_args()
    if args.save:
        save(Path(args.results).resolve().parent, args.save)
    with open(args.results, encoding="utf-8") as source:
        found = json.load(source)
    env = found["environment"]
    print(
        f"{env['corpus']}. {found['measured_rounds']} measured rounds after {found['warmup_rounds']}"
        f" warm-up, {env['platform']}, {env['cpus']} processors. Load average"
        f" {env['load_average_before'][0]:.1f} before and {env['load_average_after'][0]:.1f} after."
    )
    print()
    print(
        "| Command | Median s | Range s | Processor s | Processor s per million"
        " | Peak process MB | Process tree MB | Servers MB |"
    )
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for name, run in found["results"].items():
        servers = {s: run["servers"][s] for s in USES.get(name, ()) if s in run.get("servers", {})}
        cpu = run["cpu_median_s"] + sum(s["cpu_median_s"] for s in servers.values())
        shared = sum(s["tree_rss_median"] or 0 for s in servers.values())
        print(
            f"| `{name}` | {run['wall_median_s']:.3f} | {run['wall_min_s']:.3f} to {run['wall_max_s']:.3f}"
            f" | {cpu:.2f} | {cpu * 1e6 / args.transactions:.1f} | {megabytes(run['peak_rss_median'])}"
            f" | {megabytes(run['tree_rss_median'])} | {megabytes(shared)} |"
        )


if __name__ == "__main__":
    main()
