"""A bounded, opt-in live check of three IATI Datastore collections. No third-party packages.

Run from the repository root with --live. The program reads only the requested
credential from a literal .env assignment or process environment. No shell eval,
redirect following, URL credentials, raw response files or secret-bearing logs.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

NAMES = (
    "IATI_DATASTORE_API_KEY",
    "IATI_DATASTORE_KEY",
    "IATI_API_KEY",
    "IATI_DATASTORE_SUBSCRIPTION_KEY",
    "DATASTORE_API_KEY",
    "DATASTORE_SUBSCRIPTION_KEY",
    "IATI_SUBSCRIPTION_KEY",
)


class CheckError(Exception):
    pass


def check(condition, message):
    if not condition:
        raise CheckError(message)


def key_value(name, env_path=Path(".env")):
    if name:
        check(
            re.fullmatch("[A-Za-z_][A-Za-z_0-9]*", name),
            "Expected the environment variable name only.",
        )
    candidates = (name,) if name else NAMES
    matches = {}
    if env_path.is_file():
        for line in env_path.read_text(encoding="utf-8-sig").splitlines():
            m = re.fullmatch(r"\s*(?:export\s+)?([A-Za-z_]\w*)\s*=\s*(.*)", line)
            if not m or m[1] not in candidates:
                continue
            k, raw = m.groups()
            check(k not in matches, "Duplicate credential assignment.")
            value = re.fullmatch(
                r"""(?:"([^"]*)"|'([^']*)'|([^\s#]+))\s*(?:#.*)?""", raw
            )
            check(value, "Use a literal credential assignment without shell syntax.")
            matches[k] = next(s for s in value.groups() if s is not None)
    for k in candidates:
        val = os.getenv(k)
        if val:
            check(
                k not in matches or matches[k] == val,
                "Different file and process credentials found. Resolve locally.",
            )
            matches[k] = val
    check(
        len(matches) == 1,
        "Select one local credential with --key-name VARIABLE_NAME. Never supply the credential as an argument.",
    )
    secret = next(iter(matches.values()))
    check(
        secret.isascii()
        and secret.isprintable()
        and secret.strip() == secret
        and secret
        and not any(c in secret for c in " \t`$"),
        "Empty or invalid credential syntax.",
    )
    return secret


def run():
    parser = argparse.ArgumentParser()
    parser.add_argument("--live", required=True, action="store_true")
    parser.add_argument("--key-name")
    args = parser.parse_args()
    build = subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "iati-json",
            "--all-features",
            "--test",
            "gateway",
            "--no-run",
            "--message-format=json",
        ],
        check=True,
        stdout=subprocess.PIPE,
        env={k: v for k, v in os.environ.items() if k not in (*NAMES, args.key_name)},
    )
    [binary] = [
        o["executable"]
        for o in map(json.loads, build.stdout.splitlines())
        if o.get("executable")
    ]
    # Only the compiled live test needs the local credential.
    secret = key_value(args.key_name)
    status = subprocess.run(
        [binary, "--ignored", "--exact", "authenticated"],
        env={"IATI_DATASTORE_API_KEY": secret},
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
    )
    # Never forward any child output. A renamed or filtered test is a failure.
    check(
        status.returncode == 0 and b"test result: ok. 1 passed;" in status.stdout,
        "The authenticated integration test failed.",
    )
    print("Authenticated activity, transaction and budget checks passed.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(run())
    except (CheckError, ValueError, OSError, subprocess.SubprocessError):
        sys.exit("Live Datastore verification could not run")
