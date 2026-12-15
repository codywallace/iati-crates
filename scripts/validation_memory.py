"""Fresh processes for peak RSS, one report revision, no network."""

import json
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path


def run(*args, **kwargs):
    return subprocess.check_output(args, text=True, **kwargs)


target = (
    Path(
        json.loads(
            run("cargo", "metadata", "--locked", "--format-version", "1", "--no-deps")
        )["target_directory"]
    )
    / "release/examples"
)
for package, example in [
    ("iati-schema", "inspect_xml"),
    ("iati-validator", "measure_reports"),
]:
    features = ["--features", "legacy"] if package == "iati-schema" else []
    run(
        "cargo",
        "build",
        "--locked",
        "--release",
        "-p",
        package,
        "--example",
        example,
        *features,
    )
driver = """
import subprocess,time,resource,sys
start=time.perf_counter()
p=subprocess.check_output(sys.argv[1:],stdin=sys.stdin.buffer,text=True)
print(int(1e6*(time.perf_counter()-start)), resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
print(p)
"""


def mb(n):
    return round(int(n) / (1048576 if sys.platform == "darwin" else 1024), 2)


for hits in (1000, 100000):
    lines = (
        run(sys.executable, "-c", driver, target / "measure_reports", str(hits))
        .strip()
        .splitlines()
    )
    assert len(lines) == 6
    print(
        "report",
        hits,
        "hits",
        statistics.median(int(row.split()[0]) for row in lines[1:]),
        "us",
        mb(lines[0].split()[1]),
        "MiB",
        lines[1].split()[-1],
        "response bytes",
    )
source = (
    Path(__file__).resolve().parents[1]
    / "crates/iati-crates/tests/data/full-activity.xml"
).read_bytes()
pos = source.index(b"<iati-activity ")
end = source.index(b"</iati-activities>")
for n in (10000, 100000):
    with tempfile.TemporaryFile() as f:
        f.write(source[:pos])
        for i in range(n):
            f.write(source[pos:end] if i % 100 else b"<iati-activity/>")
        f.write(source[end:])
        times = []
        rss = []
        for _ in range(5):
            f.seek(0)
            timing, result = (
                run(sys.executable, "-c", driver, target / "inspect_xml", stdin=f)
                .strip()
                .splitlines()
            )
            elapsed, peak = timing.split()
            assert result.split()[0] == ("N" + "Y" * 99) * (n // 100)
            times.append(int(elapsed))
            rss.append(mb(peak))
        print(
            "inspection", n, "records", statistics.median(times), "us", max(rss), "MiB"
        )
