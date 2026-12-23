"""Validate GitHub files using pinned schemas. Only --fetch requests missing public inputs."""

import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

import jsonschema
import yaml
from assurance import digest, job_plan

ROOT = Path(__file__).resolve().parents[1] / ".github"
RAW = "https://raw.githubusercontent.com/"
GITHUB = "github/rest-api-description/0c949b6ae5e662b4f8bbb697f0a73bb543e400fc/descriptions/api.github.com/api.github.com.json"
STORE = "SchemaStore/schemastore/d3a5e81083376e1595bb4e5f2bc040cc18ba9bac/src/schemas/json/"
PINS = {
    "github": "9d7042f31b6b3a52eb271a15c7ccba0e9422efb2cbd1cc3c0696023c11a90de5",
    "dependabot-2.0": "891027089ecaeaf235ba78fa6ec255542a49465e6cb71ffb92606a2d9edbc1ea",
    "github-issue-config": "899e718f4b8c965413b07ec63d8f089792a10c42409270db560b9a7ec0224a5a",
    "github-issue-forms": "1ec47cf797e35bcd46d406b1766e82d494daa8fdcf226a2d70b3e51b6cfc1f84",
    "github-workflow": "dc7058e3ec7d8bd25530d63120544f2b0b8331c0ca34db0ec0850fe8e8aa5560",
}


def read(args, name):
    filename = name + ".json"
    path = args.directory / filename
    if not path.exists() and args.fetch:
        url = RAW + (GITHUB if name == "github" else STORE + filename)
        data = subprocess.check_output(
            [
                "curl",
                "-qfsS",
                "--proto",
                "=https",
                "--max-time",
                "90",
                "--retry",
                "3",
                "--max-filesize",
                "25000000",
                url,
            ]
        )
        if hashlib.sha256(data).hexdigest() != PINS[name]:
            raise ValueError("Unexpected download for " + name)
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as handle:
            handle.write(data)
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != PINS[name]:
        raise ValueError("Unexpected schema for " + name)
    return json.loads(data)


# A lint baseline, never a trusted result. Independently approve policy changes.
WORKFLOW = "94f7f22003b220e50d331322eb80ed58efd0d36db31b4e64e6ab7ffe47d0deb1"
WATCH_WORKFLOW = "6bb4f726f45b8224d77c8137100053536134bc5af56e14fa7eb361aef795aae2"
COMMAND_WORKFLOW = "a7371aed05ddc6aad81460fab057ee8009620e95913cc6e30b0ca01f350b49ab"
DRIVERS = {
    "dev.sh": "6dd3401fcc0f33b347fcaafa4be9ac01bc6398f366c125bb6726c160a9c46b62",
    "check.sh": "39a432279776e327240c3d451c93ed476ae08ea9815b2e6f5791e420beca19b2",
    "examples.sh": "08a70021185df63599672a20eb2d9c0925fcf856c88e601ab49113dad9c11868",
    "iati_upstream.py": "74ae98de26de01426ddfa72c2197fff790f66f8de6480d0fa5048fc39d45302b",
    "assurance.py": "2e69f60b26a39b2ecc3e667433936541f84b094ca53908efadb3d97b265ead67",
    "compare_tracker.py": "1377e2493d64b7a06834467632e49a045a20b1d0624a9e1046d42531378ab77e",
    "dist.py": "c98b111db3f394a72b7b37e20a7e94ffa8aa17a97734b83be29f199bec3ffc40",
    "onboard.sh": "24e76454154c12d43c98697b26e846545af34a562e30c373ae221eaf33a5bfe5",
}
# The provenance job signs for the repository. It runs for the owner's own request on main.
PROVENANCE = (
    "github.event_name == 'workflow_dispatch'",
    "inputs.attest",
    "github.repository == 'codywallace/iati-crates'",
    "github.repository_id == '1069485870'",
    "github.ref == 'refs/heads/main'",
    "github.actor_id == '115330226'",
    "github.triggering_actor == 'codywallace'",
    "github.workflow_sha == github.sha",
)


class Unique(yaml.SafeLoader):
    def construct_mapping(self, node, deep=False):
        result = super().construct_mapping(node, deep)
        if len(result) != len(node.value):
            raise ValueError("Duplicate mapping key")
        return result


def check_monitor(doc):
    if digest(doc) != WATCH_WORKFLOW:
        raise ValueError("Unreviewed scheduled workflow")
    if set(doc["on"]) != {"schedule", "workflow_dispatch"} or doc["permissions"] != {}:
        raise ValueError("Unexpected workflow privilege boundary")
    jobs = doc["jobs"]
    if jobs["inspect"]["permissions"] != {"contents": "read"} or jobs["propose"]["permissions"] != {
        "contents": "write",
        "pull-requests": "write",
    }:
        raise ValueError("Check monitor permissions")
    for job in jobs.values():
        checkout = job["steps"][0]
        if checkout["with"] != {"ref": "${{ github.sha }}", "persist-credentials": False}:
            raise ValueError("Untrusted checkout")


def check_command(doc):
    """Builds and tests the command. It may attest what it built and can publish nothing."""
    if digest(doc) != COMMAND_WORKFLOW:
        raise ValueError("Unreviewed command workflow")
    if doc["permissions"] != {"contents": "read"} or set(doc["on"]) != {
        "pull_request",
        "push",
        "workflow_dispatch",
    }:
        raise ValueError("Unexpected workflow privilege boundary")
    jobs = doc["jobs"]
    for key, job in jobs.items():
        if key == "required" or job["name"] == "IATI required":
            raise ValueError("Duplicate mandatory check name")
        extra = {"contents": "read", "id-token": "write", "attestations": "write"}
        if job.get("permissions") != (extra if key == "attest" else None):
            raise ValueError("Only the provenance job may hold more than read access")
        if job.get("continue-on-error") or "secrets" in job or "environment" in job:
            raise ValueError("Review command job security")
        for step in job["steps"]:
            action = step.get("uses")
            if step.get("continue-on-error") or (
                action and not re.fullmatch(r"actions/[\w-]+@[0-9a-f]{40}", action)
            ):
                raise ValueError("Optional step or unpinned action")
            if "secrets." in json.dumps(step) or "github.token" in json.dumps(step):
                raise ValueError("The command workflow takes no credential")
            if (
                action
                and action.startswith("actions/checkout@")
                and step["with"]["persist-credentials"] is not False
            ):
                raise ValueError("Checkout must not retain credentials")
    attest = jobs["attest"]
    used = [step.get("uses", "").split("@")[0] for step in attest["steps"]]
    if used != ["actions/download-artifact", "actions/attest-build-provenance"]:
        raise ValueError("The provenance job runs no repository code")
    terms = [term.strip() for term in attest["if"].split("&&")]
    if any(term not in terms for term in PROVENANCE) or "||" in attest["if"]:
        raise ValueError("Provenance is recorded for the owner's request on main only")
    if set(attest["needs"]) != {"test", "install"} or jobs["install"]["needs"] != "wheels":
        raise ValueError("Provenance follows the tests and the install check")
    if jobs["wheels"]["needs"] != "build":
        raise ValueError("Wheels are made from the built executables")


def check_ci(doc):
    if digest(doc) != WORKFLOW:
        raise ValueError("Workflow differs from reviewed steps, conditions, matrix or triggers")
    job_plan(doc)
    jobs = doc["jobs"]
    gate = jobs["required"]
    if doc["permissions"] != {"contents": "read"} or "pull_request_target" in doc["on"]:
        raise ValueError("Unexpected workflow privileges")
    if jobs["workspace"]["strategy"]["matrix"]["rust"] != ["1.95.0", "stable"]:
        raise ValueError("Missing compiler")
    for job in jobs.values():
        if "permissions" in job or job.get("continue-on-error"):
            raise ValueError("Review mandatory job security")
        for step in job["steps"]:
            action = step.get("uses")
            if step.get("continue-on-error") or (
                action and not re.fullmatch(r"actions/[\w-]+@[0-9a-f]{40}", action)
            ):
                raise ValueError("Optional step or unpinned action")
            if (
                action
                and action.startswith("actions/checkout@")
                and step["with"]["persist-credentials"] is not False
            ):
                raise ValueError("Checkout must not retain credentials")
    if (
        gate["name"] != "IATI required"
        or gate["if"] != "${{ always() }}"
        or set(gate["needs"]) != jobs.keys() - {"required"}
    ):
        raise ValueError("Mandatory check must run after every job")
    (step,) = gate["steps"]
    expected = []
    for name in gate["needs"]:
        result = "${{ needs." + name + ".result }}"
        (key,) = [k for k, v in step["env"].items() if v == result]
        expected.append(f'test "${key}" = success')
    if step["run"] != " && ".join(expected):
        raise ValueError("Gate must require success of every job")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--fetch", action="store_true")
    args = parser.parse_args()
    workflows = ROOT / "workflows"
    if sorted(p.name for p in workflows.iterdir() if p.suffix.lower() in {".yaml", ".yml"}) != [
        "ci.yml",
        "cli.yml",
        "iati-upstream.yml",
    ]:
        raise ValueError("Review additional workflows for duplicate check names")
    for name, expected in DRIVERS.items():
        if hashlib.sha256((ROOT.parent / "scripts" / name).read_bytes()).hexdigest() != expected:
            raise ValueError("Review CI driver changes")
    evidence = json.loads((ROOT.parent / "docs/contributor-evidence.schema.json").read_bytes())
    jsonschema.Draft202012Validator.check_schema(evidence)
    api = read(args, "github")
    operation = api["paths"]["/repos/{owner}/{repo}/rulesets"]["post"]
    schema = operation["requestBody"]["content"]["application/json"]["schema"]
    # Resolve internal OpenAPI 3.0 references locally, without fetching remote schemas.
    validator = jsonschema.Draft4Validator(dict(schema, components=api["components"]))
    for path in sorted((ROOT / "rulesets").glob("*.json")):
        validator.validate(json.loads(path.read_bytes()))
        print("Validated", path.name)
    for path in sorted(ROOT.rglob("*.yml")):
        if path.parent.name == "workflows":
            kind = "github-workflow"
        elif path.name == "dependabot.yml":
            kind = "dependabot-2.0"
        else:
            kind = "github-issue-" + ("config" if path.name == "config.yml" else "forms")
        doc = yaml.load(path.read_bytes(), Loader=Unique)
        jsonschema.validate(doc, read(args, kind))
        if path.name == "ci.yml":
            check_ci(doc)
        elif path.name == "cli.yml":
            check_command(doc)
        elif path.name == "iati-upstream.yml":
            check_monitor(doc)
        print("Validated", path.name)


if __name__ == "__main__":
    main()
