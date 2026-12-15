"""Five release runs of complete records. Compare whole-file and single-record scaling."""

import argparse
import json
import statistics
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

root = Path(__file__).resolve().parents[1]
sample = (root / "crates/iati-crates/tests/data/full-activity.xml").read_text()
prefix, sep, rest = sample.partition("  <iati-activity ")
item = sep + rest.split("</iati-activities>")[0]
tx = item[item.index("    <transaction ") : item.index("    <result ")]

cli = argparse.ArgumentParser(description=__doc__)
cli.add_argument(
    "--limits",
    action="store_true",
    help="exercise the 64 MiB and 1.5 million node boundaries",
)
options = cli.parse_args()


def boundary(base, program):
    # Fill a declared wildcard with foreign nodes, then use bounded comments
    # to reach the byte limit independently of the node and text limits.
    count = sum(1 for _ in ET.fromstring(sample)[0].iter())
    for case, extra, over in [("exact", 0, 0), ("node", 1, 0), ("byte", 0, 1)]:
        activity = item.strip().encode()
        start, end = activity.split(b"</x:local>")
        copies = 1_500_000 - count + extra
        fill = (64 << 20) + over - len(activity) - copies * len(b"<x:m/>")
        with (base / "input.xml").open("wb") as out:
            out.write(prefix.encode())
            out.write(start)
            out.write(b"<x:m/>" * copies)
            while fill > 0:
                n = min(1 << 20, fill)
                out.write(b"<!--" + b" " * (n - 7) + b"-->" if n >= 7 else b" " * n)
                fill -= n
            out.write(b"</x:local>" + end)
            assert out.tell() == len(prefix.encode()) + (64 << 20) + over
            out.write(b"</iati-activities>")
        completed = subprocess.check_output(
            [
                sys.executable,
                "-c",
                """
import resource, subprocess, sys
subprocess.run(sys.argv[1:],check=True)
print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
""",
                program,
                case,
            ],
            text=True,
            cwd=base,
        ).splitlines()
        rss = int(completed[-1]) / (1024**2 if sys.platform == "darwin" else 1024)
        print(completed[0], round(rss, 2), "MiB", flush=True)


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    (base / "src").mkdir()
    # Retain the workspace versions while Cargo prunes this disposable lockfile.
    shutil.copyfile(root / "Cargo.lock", base / "Cargo.lock")
    (base / "Cargo.toml").write_text(f"""[package]
name = "iati-stream-benchmark"
version = "0.0.0"
edition = "2024"
[dependencies]
iati-schema = {{path={json.dumps(str(root / "crates/iati-schema"))}}}
""")
    (base / "src/main.rs").write_text("""
use std::{io::BufReader,fs::File,time::Instant};
fn main() {
    if let Some(case)=std::env::args().nth(1) {
        let now=Instant::now();
        let f=BufReader::with_capacity(65536,File::open("input.xml").unwrap());
        let mut seen=0;
        let result=iati_schema::visit(f,Default::default(),|_,_| {seen+=1; Ok(())});
        match case.as_str() {
            "exact" => assert_eq!(result.unwrap().records,1),
            "node" => assert!(result.unwrap_err().message.contains("node limit")),
            "byte" => assert!(result.unwrap_err().message.contains("byte limit")),
            _ => unreachable!()
        }
        assert_eq!(seen,usize::from(case=="exact"));
        println!("{} delivered {} in {} us",case,seen,now.elapsed().as_micros());
        return;
    }
    for _ in 0..5 {
        let f=BufReader::with_capacity(65536,File::open("input.xml").unwrap());
        let now=Instant::now();
        let mut transactions=0;
        let h=iati_schema::visit(f,Default::default(),|_,n|{
            transactions+=n.named("transaction").count();Ok(())
        }).unwrap();
        println!("{} {} {}",h.records,transactions,now.elapsed().as_micros());
    }
}
""")
    subprocess.run(
        ["cargo", "build", "--release", "--offline", "--target-dir", base / "target"],
        cwd=base,
        check=True,
    )
    for n, t in [(10000, 1), (100000, 1), (1, 50000)]:
        with (base / "input.xml").open("w") as f:
            f.write(prefix)
            activity = item.replace(tx, tx * t)
            for _ in range(n):
                f.write(activity)
            f.write("</iati-activities>")
        result = subprocess.check_output(
            [
                sys.executable,
                "-c",
                """
import subprocess,resource
subprocess.run(["target/release/iati-stream-benchmark"],check=True)
print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
""",
            ],
            cwd=base,
            text=True,
        ).splitlines()
        times = []
        for line in result[:-1]:
            a, b, c = map(int, line.split())
            assert (a, b) == (n, 2 * n * t)
            times.append(c)
        assert len(times) == 5
        peak = int(result[-1]) / (1024**2 if sys.platform == "darwin" else 1024)
        print(
            n,
            "records",
            2 * n * t,
            "transactions",
            statistics.median(times),
            "us",
            round(peak, 2),
            "MiB",
            flush=True,
        )
        if n == 10000:
            start = peak
        if n == 100000 and peak > start + 16:
            raise AssertionError("Retained data grows with record count")
    if options.limits:
        boundary(base, base / "target/release/iati-stream-benchmark")
