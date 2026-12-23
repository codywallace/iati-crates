"""CI mutations and synthetic job evidence. Uses the same pinned parser as check_config."""
from copy import deepcopy
from dataclasses import asdict, replace
from itertools import product
import subprocess
import unittest
import json
import jsonschema
import yaml

import check_config

from assurance import CHECKS, binding, digest, eligible, verify_ci
from check_config import ROOT, WORKFLOW, Unique, check_ci, check_command, check_monitor
from test_assurance import AGREEMENT, E, OWNER, R, grant

DOC = yaml.load((ROOT / "workflows/ci.yml").read_bytes(), Loader=Unique)


class Workflow(unittest.TestCase):
    def test_private_shape(self):
        schema = json.loads((ROOT.parent / "docs/contributor-evidence.schema.json").read_text())
        example = {k: "fixture" for k in schema["required"]}
        for key in ("project", "licensor", "version", "agreement"):
            example[key] = schema["properties"][key]["const"]
        example.update(
            account=1, corrections=[], state="verified", capacity="individual", prior=[], authority=[]
        )
        for k in ["contributor_signed", "owner_signed", "effective_at", "retention_review"]:
            example[k] = "2000-01-01T00:00:00Z"
        validator = jsonschema.Draft202012Validator(schema, format_checker=jsonschema.FormatChecker())
        validator.validate(example)
        for key in ("owner_signature", "contributor_signature", "contacts", "effective_at"):
            self.assertFalse(validator.is_valid({k: v for k, v in example.items() if k != key}))
        for bad in [
            {"version": "0.2"},
            {"prior": [{}]},
            {"capacity": "entity"},
            {"contact": "private"},
            {"agreement": "other"},
        ]:
            self.assertFalse(validator.is_valid(example | bad))

    def test_monitor(self):
        doc = yaml.load((ROOT / "workflows/iati-upstream.yml").read_bytes(), Loader=Unique)
        check_monitor(doc)
        self.assertEqual(doc["on"]["schedule"], [{"cron": "17 11 * * *"}])
        self.assertIs(doc["on"]["workflow_dispatch"]["inputs"]["open_pr"]["default"], False)
        self.assertEqual(doc["jobs"]["propose"]["needs"], "inspect")
        self.assertNotIn("IATI_UPSTREAM_PROPOSALS", doc["jobs"]["inspect"]["if"])
        propose = doc["jobs"]["propose"]
        self.assertTrue(propose["if"].startswith("vars.IATI_UPSTREAM_PROPOSALS == '1' &&"))
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.open_pr", propose["if"])
        self.assertEqual(
            propose["steps"][-1]["env"]["IATI_UPSTREAM_PROPOSALS"],
            "${{ vars.IATI_UPSTREAM_PROPOSALS }}",
        )
        for mutate in [
            lambda d: d["on"].update(pull_request_target={}),
            lambda d: d["on"].update(pull_request={}),
            lambda d: d["permissions"].update(contents="write"),
            lambda d: d["jobs"]["inspect"]["permissions"].update(contents="write"),
            lambda d: d["jobs"]["propose"].update({"if": "always()"}),
            lambda d: d["jobs"]["propose"]["steps"][0]["with"].update(ref="main"),
            lambda d: d["jobs"]["propose"]["steps"][0]["with"].update({"persist-credentials": True}),
            lambda d: d["jobs"]["inspect"]["steps"][-1]["env"].update(GH_TOKEN="secret"),
            lambda d: d["jobs"]["propose"]["steps"][-1].update(run="other"),
        ]:
            altered = deepcopy(doc)
            mutate(altered)
            with self.assertRaises(ValueError):
                check_monitor(altered)

    def test_command(self):
        doc = yaml.load((ROOT / "workflows/cli.yml").read_bytes(), Loader=Unique)
        check_command(doc)
        jobs = doc["jobs"]
        self.assertEqual(set(jobs), {"test", "build", "wheels", "install", "attest", "public"})
        self.assertNotIn("IATI required", [job["name"] for job in jobs.values()])
        # Every target is built on a machine that can run it, and installed on one that did not build it.
        built = {leg["target"]: leg["os"] for leg in jobs["build"]["strategy"]["matrix"]["include"]}
        self.assertEqual(set(built.values()), set(jobs["install"]["strategy"]["matrix"]["os"]))
        self.assertEqual(len(built), 5)
        self.assertEqual(jobs["build"]["env"]["IATI_BUILD_COMMIT"], "${{ github.sha }}")
        self.assertIn("windows-2025", jobs["test"]["strategy"]["matrix"]["os"])
        # A release tag is read from the environment and checked before it is used.
        timing = jobs["public"]["steps"][-2]["run"]
        self.assertEqual(jobs["public"]["env"]["RELEASE"], "${{ inputs.release }}")
        self.assertNotIn("inputs.", timing)
        self.assertIn(r'[[ "$RELEASE" =~ ^iati-cli-v[0-9]+\.[0-9]+\.[0-9]+$ ]]', timing)
        def repinned(altered):
            # With the digest recomputed, only the stated rules stand in the way.
            saved, check_config.COMMAND_WORKFLOW = check_config.COMMAND_WORKFLOW, digest(altered)
            try:
                check_command(altered)
            finally:
                check_config.COMMAND_WORKFLOW = saved

        repinned(deepcopy(doc))
        rules = [
            lambda d: d["on"].update(pull_request_target={}),
            lambda d: d["on"].update(release={"types": ["published"]}),
            lambda d: d["permissions"].update(contents="write"),
            lambda d: d["jobs"]["build"].update(permissions={"contents": "write"}),
            lambda d: d["jobs"]["wheels"].update(permissions={"id-token": "write"}),
            lambda d: d["jobs"]["attest"]["permissions"].update(contents="write"),
            lambda d: d["jobs"]["attest"]["permissions"].update(packages="write"),
            lambda d: d["jobs"]["attest"].update({"if": "always()"}),
            lambda d: d["jobs"]["attest"].update({"if": d["jobs"]["attest"]["if"] + " || true"}),
            lambda d: d["jobs"]["attest"].update(needs=["install"]),
            lambda d: d["jobs"]["attest"]["steps"].insert(0, {"run": "make release"}),
            lambda d: d["jobs"]["attest"]["steps"].pop(),
            lambda d: d["jobs"]["install"].update(needs="build"),
            lambda d: d["jobs"]["wheels"].update(needs="test"),
            lambda d: d["jobs"]["build"]["steps"][0]["with"].update({"persist-credentials": True}),
            lambda d: d["jobs"]["build"]["steps"][0].update(uses="actions/checkout@v7"),
            lambda d: d["jobs"]["build"]["steps"][-1].update(uses="softprops/action-gh-release@" + "a" * 40),
            lambda d: d["jobs"]["build"]["steps"][3].update({"continue-on-error": True}),
            lambda d: d["jobs"]["build"]["steps"][3].update(env={"CARGO_REGISTRY_TOKEN": "${{ secrets.CRATES }}"}),
            lambda d: d["jobs"]["wheels"]["steps"][-1].update(env={"GH_TOKEN": "${{ github.token }}"}),
            lambda d: d["jobs"]["test"].update(name="IATI required"),
            lambda d: d["jobs"].update(required=deepcopy(d["jobs"]["test"])),
            lambda d: d["jobs"]["test"].update(environment="release"),
            *(
                lambda d, term=term: d["jobs"]["attest"].update(
                    {"if": d["jobs"]["attest"]["if"].replace(term, "true")}
                )
                for term in check_config.PROVENANCE
            ),
        ]
        for index, mutate in enumerate(rules):
            altered = deepcopy(doc)
            mutate(altered)
            with self.subTest(rule=index), self.assertRaises(ValueError):
                repinned(altered)
        # Anything else, such as a weakened step, differs from the reviewed digest.
        for mutate in [
            lambda d: d["jobs"]["test"]["steps"][-1].update(run="true"),
            lambda d: d["jobs"]["build"]["steps"][4].update(run="true"),
            lambda d: d["jobs"]["install"]["steps"].pop(),
            lambda d: d["jobs"]["build"]["strategy"]["matrix"]["include"].pop(),
        ]:
            altered = deepcopy(doc)
            mutate(altered)
            with self.assertRaises(ValueError):
                check_command(altered)

    def test_gate(self):
        check_ci(DOC)
        command = DOC["jobs"]["required"]["steps"][0]["run"]
        for a, b in product(["success", "failure", "cancelled", "skipped"], repeat=2):
            result = subprocess.run(["/bin/bash", "-ec", command],
                                    env={"RUST_RESULT": a, "EVIDENCE_RESULT": b})
            self.assertEqual(result.returncode == 0, a == b == "success")

    def test_mutations(self):
        for job in DOC["jobs"]:
            for i in range(len(DOC["jobs"][job]["steps"])):
                for change in ({"if": False}, {"if": "false"}, {"if": "success()"},
                               {"continue-on-error": True}, {"run": "true"}, None):
                    with self.subTest(job=job, index=i, mutation=change), self.assertRaises(ValueError):
                        doc = deepcopy(DOC)
                        steps = doc["jobs"][job]["steps"]
                        if change:
                            steps[i].update(change)
                        else:
                            del steps[i]
                        check_ci(doc)
        for event in DOC["on"]:
            doc = deepcopy(DOC)
            del doc["on"][event]
            with self.assertRaises(ValueError):
                check_ci(doc)
        for compiler in ("stable", "1.95.0"):
            doc = deepcopy(DOC)
            doc["jobs"]["workspace"]["strategy"]["matrix"]["rust"].remove(compiler)
            with self.assertRaises(ValueError):
                check_ci(doc)
        doc = deepcopy(DOC)
        doc["jobs"]["another"] = deepcopy(doc["jobs"]["required"])
        with self.assertRaises(ValueError):
            check_ci(doc)
        with self.assertRaises(ValueError):
            yaml.load("job: 1\njob: 2", Loader=Unique)

    def test_independent_result(self):
        # Reconstruct the expected observations separately from the evaluator.
        jobs = []
        for name, key, limit in [("Rust 1.95.0", "workspace", 4), ("Rust stable", "workspace", 6),
                                 ("Repository and IATI controls", "evidence", 7),
                                 ("IATI required", "required", 1)]:
            steps = DOC["jobs"][key]["steps"][:limit]
            self.assertEqual(len(steps), limit)
            jobs.append(dict(name=name, conclusion="success",
                             steps=[[s["name"], digest(s), "success"] for s in steps]))
        jobs.sort(key=lambda j: j["name"])
        revision = replace(R, workflow=WORKFLOW)
        run = (123, 2)
        data = dict(revision=asdict(revision), run=list(run), source=15368, complete=True,
                    conclusion="success", jobs=jobs)
        self.assertTrue(verify_ci(revision, DOC, run, data))
        approved = replace(E, owner_approval=(OWNER, digest(asdict(revision))))
        options = dict(repository=R.repo, policy=R.policy, owner=OWNER, agreement=AGREEMENT, project="demo",
                       workflow=DOC, run=run, observations=data, sources=dict.fromkeys(CHECKS, 321))
        def allowed(rev, evidence, **changes):
            status = [dict(context=c, app=321, binding=binding(rev, evidence), conclusion="success")
                      for c in CHECKS]
            return eligible(rev, evidence, receipts=status, **(options | changes))
        self.assertTrue(allowed(revision, approved))
        self.assertFalse(allowed(revision, E))  # Stale review even with recomputed green receipts.
        self.assertFalse(allowed(revision, approved, run=()))
        self.assertFalse(allowed(revision, approved, observations=None))
        self.assertFalse(allowed(revision, approved, policy=digest("new policy")))
        self.assertFalse(allowed(revision, approved, repository=999))
        self.assertFalse(allowed(revision, replace(approved, available=False)))
        self.assertFalse(allowed(revision, replace(approved, grants=(grant(101, disputed=True),))))
        patch = replace(E.patches[0], authors=(OWNER,))
        own = replace(E, proposer=OWNER, patches=(patch,), grants=(grant(OWNER),), owner_approval=None)
        sole = replace(revision, content=digest([asdict(patch)]))
        own_run = data | dict(revision=asdict(sole))
        self.assertTrue(allowed(sole, own, observations=own_run))
        self.assertFalse(allowed(sole, own, observations=own_run | dict(conclusion="failure")))
        self.assertFalse(allowed(sole, replace(own, resolved=False), observations=own_run))
        self.assertFalse(allowed(sole, replace(own, current=False), observations=own_run))
        self.assertFalse(allowed(sole, replace(own, grants=()), observations=own_run))
        group = replace(revision, tested="3"*40, event="merge_group", group=digest([revision.head]))
        self.assertFalse(verify_ci(group, DOC, run, data))
        self.assertTrue(verify_ci(group, DOC, run, data | dict(revision=asdict(group))))
        for f in [dict(source=900), dict(conclusion="neutral"), dict(complete=False),
                  dict(jobs=jobs[1:]), dict(jobs=jobs + jobs[:1]), dict(run=[123, 1])]:
            self.assertFalse(verify_ci(revision, DOC, run, data | f))
        for key, value in (("tested", "f"*40), ("policy", "9"*64), ("workflow", "a"*64),
                           ("repo", 11), ("pr", 22), ("event", "push"), ("head", "a"*40),
                           ("base", "a"*40), ("content", "f"*64)):
            self.assertFalse(verify_ci(replace(revision, **{key: value}), DOC, run, data))
        for i, job in enumerate(jobs):
            bad = deepcopy(data)
            bad["jobs"][i]["conclusion"] = "skipped"
            self.assertFalse(verify_ci(revision, DOC, run, bad))
            for j in range(len(job["steps"])):
                for column, change in [(1, digest("true")), (2, "skipped"), (2, "neutral")]:
                    bad = deepcopy(data)
                    bad["jobs"][i]["steps"][j][column] = change
                    self.assertFalse(verify_ci(revision, DOC, run, bad))


if __name__ == "__main__":
    unittest.main()
