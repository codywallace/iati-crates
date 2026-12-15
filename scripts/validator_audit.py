"""Compare pinned public fixtures to Rust, without keys or storing report contents."""

import argparse
import hashlib
import json
import subprocess
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WEB = "validator-web/cypress/fixtures/"
GATEWAY = "apim-iati-gateway/service/apim-iati-dev-apis.template.json"


def check(value, message):
    if not value:
        raise SystemExit(message)


def load(base, path):
    data = (base / path).read_bytes()
    check(
        hashlib.sha256(data).hexdigest() == LOCK["files"][path],
        "Source digest mismatch for " + path,
    )
    return json.loads(data)


def compare(binary, label, data, expected):
    inp = json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode()
    proc = subprocess.run(
        [binary], input=inp, check=False, capture_output=True, timeout=30
    )
    check(proc.returncode == 0, "Rust rejected fixture " + label)
    result = json.loads(proc.stdout)
    check(result["fields_equal"], "JSON fields changed in " + label)
    report = data["report"]
    groups = report.get("errors")
    findings = [
        (g["identifier"], issue)
        for g in groups or []
        for c in g["errors"]
        for issue in c["errors"]
    ]
    count = Counter(i["severity"] for _, i in findings)
    keys = ["critical", "error", "warning", "advisory"]
    tally = [count[k] for k in keys] + [
        sum(n for k, n in count.items() if k not in keys)
    ]
    check(tally == result["counts"], "Issue totals differ")
    check(
        sum(len(i["context"]) for _, i in findings) == result["contexts"],
        "Context totals differ",
    )
    check(sum(k == "file" for k, _ in findings) == result["file"], "File scope differs")
    check(
        result["groups"] == (None if groups is None else len(groups)),
        "Group count differs",
    )
    check(
        result["valid"] == data["valid"] and result["status"] == expected,
        "Status differs",
    )
    if expected != "Indeterminate":
        summary = report["summary"]
        if groups is not None:
            check(
                tally[:4] == [summary.get(k, 0) for k in keys],
                "Service summary differs",
            )
        check(
            (summary["critical"] == 0) == report["valid"] == data["valid"],
            "Validity differs",
        )
        check(result["integrity"] == "Consistent", "Rust flagged a conflict")
    print(label, json.dumps(result, sort_keys=True))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("sources", type=Path, help="directory with pinned IATI checkouts")
    p.add_argument(
        "--fetch",
        action="store_true",
        help="Fetch missing public inputs into a separate directory",
    )
    args = p.parse_args()
    for path in LOCK["files"]:
        candidate = args.sources / path
        if not candidate.is_file() and args.fetch:
            repo, rel = path.split("/", 1)
            rev = LOCK["repositories"][repo]
            url = (
                "https://raw.githubusercontent.com/IATI/" + repo + "/" + rev + "/" + rel
            )
            payload = subprocess.run(
                [
                    "curl",
                    "-q",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--proto",
                    "=https",
                    "--max-time",
                    "45",
                    "--max-filesize",
                    "25000000",
                    url,
                ],
                stdout=subprocess.PIPE,
                check=True,
            ).stdout
            check(
                hashlib.sha256(payload).hexdigest() == LOCK["files"][path],
                "Remote input mismatch for " + path,
            )
            candidate.parent.mkdir(exist_ok=True, parents=True)
            with candidate.open("xb") as f:
                f.write(payload)
        load_bytes = candidate.read_bytes()
        check(
            hashlib.sha256(load_bytes).hexdigest() == LOCK["files"][path],
            "Input mismatch for " + path,
        )
    for collection in ["activity", "budget", "transaction"]:
        from xml.etree import ElementTree as ET

        xml = (
            args.sources
            / "datastore-solr-configs/configsets"
            / collection
            / "conf/managed-schema"
        )
        fields = {f.get("name"): f for f in ET.parse(xml).iter("field")}
        for key in [
            "iati_activities_document_id",
            "iati_activities_document_hash",
            "iati_identifier",
            "id",
            "dataset_version",
        ]:
            field = fields[key]
            check(
                field.get("stored") == "true" and field.get("multiValued") == "false",
                "Check field " + key,
            )
        check(
            fields["recipient_country_code"].get("indexed") == "true",
            "Missing country filter",
        )
    print(
        "Three Datastore collection schemas have five stored scalar fields and an indexed country."
    )
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--offline",
        "--example",
        "validator_audit",
        "--message-format=json",
    ]
    build = subprocess.run(
        cmd, cwd=ROOT / "crates/iati-validator", stdout=subprocess.PIPE, check=True
    )
    binary = next(
        obj["executable"]
        for line in build.stdout.splitlines()
        if (obj := json.loads(line)).get("executable")
        and obj["target"]["name"] == "validator_audit"
    )
    compare(
        binary, "ares", load(args.sources, WEB + "validationReport01ares.json"), "Error"
    )
    compare(
        binary,
        "more-than-ten",
        load(args.sources, WEB + "validationReport02moreThan10Activities.json"),
        "Error",
    )
    full = load(args.sources, WEB + "publicData/reports-fifty-eight.json")[0]
    compare(binary, "fifty-eight", full, "Advisory")
    compact = load(args.sources, WEB + "publicData/documents-fifty-eight.json")[0]
    check(
        compact["id"] == full["registry_id"]
        and compact["hash"] == full["registry_hash"],
        "Public document identity mismatch",
    )
    compare(
        binary,
        "fifty-eight-summary-projection",
        {**full, "report": compact["report"]},
        "Advisory",
    )
    resource = next(
        r
        for r in load(args.sources, GATEWAY)["resources"]
        if r["name"].endswith("/iati-validator-v2;rev=3/get-pub-get-report')]")
        and r["type"].endswith("/operations")
    )
    op = resource["properties"]
    check(op["urlTemplate"] == "/report" and op["method"] == "GET", "GET path changed")
    check(
        {p["name"] for p in op["request"]["queryParameters"]}
        == {"id", "name", "url", "hash", "showerrors"},
        "Query parameters changed",
    )
    default = next(r for r in op["responses"] if r["statusCode"] == 200)[
        "representations"
    ][0]["examples"]["default"]["value"]
    compare(binary, "gateway-default-placeholder", default, "Indeterminate")
    print("All pinned checks passed.")


if __name__ == "__main__":
    LOCK = json.loads((ROOT / "standards/validator-sources.json").read_text())
    main()
