"""Explicit GET-only cross-service check using a pinned local Bulk Data Service ZIP."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import zipfile
from pathlib import Path

from datastore import NAMES, CheckError, check, key_value


def run():
    parser = argparse.ArgumentParser()
    parser.add_argument("--live", action="store_true", required=True)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--key-name")
    args = parser.parse_args()
    check(args.archive.is_file(), "Expected a trusted local archive")
    # Independent BDS digest check for these three small UTF-8 controls.
    with zipfile.ZipFile(args.archive) as z:
        index = "iati-data/datasets-full.json"
        check(z.getinfo(index).file_size <= 128 << 20, "Index limit")
        members = {d["id"]: d for d in json.loads(z.read(index))["datasets"]}
        for doc in (
            "6aa73716-4b4e-4eff-a7e6-c1ce769fcb43",
            "eec2f0d3-7224-9340-c7ca-697d00ea899f",
            "142e0105-f2b6-4b9b-bf74-397088797fd3",
        ):
            d = members[doc]
            path = f"iati-data/datasets/{d['reporting_org_short_name']}/{d['short_name']}.xml"
            check(z.getinfo(path).file_size <= 2 << 20, "Fixture limit")
            clean = re.sub(
                r'generated-datetime="[^"]+"', "", z.read(path).decode("utf-8")
            )
            check(
                hashlib.sha1(clean.encode()).hexdigest()
                == d["last_known_good_dataset"]["hash_excluding_generated_timestamp"],
                "Revision mismatch",
            )
    build = subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "iati-crates",
            "--no-default-features",
            "--features",
            "bulk,datastore,schema,validator-http",
            "--test",
            "live_reports",
            "--no-run",
            "--message-format=json",
        ],
        check=True,
        stdout=subprocess.PIPE,
        env={k: v for k, v in os.environ.items() if k not in (*NAMES, args.key_name)},
    )
    [test] = [
        o["executable"]
        for o in map(json.loads, build.stdout.splitlines())
        if o.get("executable")
    ]
    key = key_value(args.key_name).encode()
    result = subprocess.run(
        [test, "--ignored", "--exact", "gateway_reports", "--nocapture"],
        input=key,
        check=False,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        env={"SOURCE_ARCHIVE": str(args.archive.resolve())},
        timeout=240,
    )
    for line in result.stdout.splitlines():
        if key not in line and re.fullmatch(
            rb"verified (?:bulk [0-2] records \d+ included \d+|datastore [01] matched \d+|requests \d+ hits \d+)",
            line,
        ):
            print(line.decode())
    if result.returncode:
        loc = re.search(
            rb"crates/iati-crates/tests/live_reports.rs:(\d+):", result.stdout
        )
        if loc:
            print("Failed assertion at live_reports.rs line", int(loc[1]))
        for variant in [
            b"Unauthorized",
            b"Forbidden",
            b"Throttled",
            b"NotFound",
            b"SourceMismatch",
            b"Unresolved",
            b"Envelope",
            b"Malformed",
            b"Pending",
        ]:
            if variant in result.stdout and variant not in key:
                print("Observed failure class", variant.decode())
    check(
        result.returncode == 0 and b"test result: ok. 1 passed;" in result.stdout,
        "Live verification failed",
    )
    print("Existing reports and provenance checks passed.")


if __name__ == "__main__":
    try:
        run()
    except (
        CheckError,
        ValueError,
        KeyError,
        zipfile.BadZipFile,
        subprocess.SubprocessError,
        OSError,
    ):
        sys.exit(
            "Live report verification failed. No response body or child diagnostic forwarded."
        )
