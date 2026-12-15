"""Generate a fixed stream and record five release runs in a fresh process per size."""

from pathlib import Path
import subprocess, json, sys, statistics, tempfile

root = Path(
    json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]
        )
    )["target_directory"]
)
subprocess.run(
    [
        "cargo",
        "build",
        "--locked",
        "--release",
        "--examples",
        "-p",
        "iati-xml",
        "-p",
        "iati-json",
    ],
    check=True,
)
with tempfile.TemporaryDirectory() as tmp:
    rss = {}
    for count in [10000, 100000]:
        for name in ["measure", "measure_json"]:
            path = Path(tmp) / name
            with path.open("w") as f:
                if name == "measure":
                    f.write('<iati-activities version="2.03">')
                    for k in range(count):
                        f.write(
                            f'<iati-activity default-currency="USD"><iati-identifier>ACT-{k:06}</iati-identifier><transaction><transaction-type code="3"/><transaction-date iso-date="2024-02-29"/><value value-date="2024-02-29">15.00</value></transaction></iati-activity>'
                        )
                    f.write("</iati-activities>")
                else:
                    f.write("[")
                    for k in range(count):
                        if k:
                            f.write(",")
                        f.write(
                            '{"iati_identifier":"ACT-%06d","default_currency":"USD","transactions":[{"type_code":"3","date":"2024-02-29","value":{"amount":"15.00","value_date":"2024-02-29"}}]}'
                            % k
                        )
                    f.write("]")
            for mode in ["stream", "collect"] if name == "measure" else ["stream"]:
                code = """import subprocess,resource,sys
output=subprocess.check_output(sys.argv[1:],text=True)
print(output,end='')
print(resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
"""
                output = subprocess.check_output(
                    [
                        sys.executable,
                        "-c",
                        code,
                        root / "release/examples" / name,
                        path,
                        mode,
                    ],
                    text=True,
                )
                lines = output.splitlines()
                values = [
                    int(line.split()[1])
                    for line in lines[:-1]
                    if int(line.split()[0]) == count
                ]
                assert len(values) == 5
                peak = int(lines[-1]) / (1024**2 if sys.platform == "darwin" else 1024)
                print(
                    name,
                    mode,
                    count,
                    statistics.median(values),
                    "us",
                    round(peak, 2),
                    "MiB",
                )
                if mode == "stream":
                    if count == 10000:
                        rss[name] = peak
                    elif peak - rss[name] > 16:
                        raise RuntimeError("Streaming memory regression")
