# SPDX-License-Identifier: AGPL-3.0-only
"""Offline tests for the IATI monitor. All repository and PR operations are simulated."""

from copy import deepcopy
import base64
import io
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import iati_upstream as m

BOT = {"login": m.BOT, "type": "Bot", "id": m.BOT_ID}
BASE_SHA = "a" * 40
BLOB = "b" * 40
NEXT = "c" * 40
SAMPLES = {
    "IATI-Schemas": ["iati-activities-schema.xsd", "iati-organisations-schema.xsd", "iati-common.xsd"],
    "IATI-Codelists": ["xml/Currency.xml", "mapping.xml", "codelist.xsd"],
    "IATI-Rulesets": ["rulesets/standard.json"],
    "IATI-Validator-Codelists": ["codelist_rules.json", "rule_mapping.xml"],
    "IATI-Codelists-NonEmbedded": ["xml/Region.xml"],
    "validator-rule-tracker": ["application.csv", "rulesets.csv", "codelists.csv"],
    "js-validator-api": ["services/validationService.js", "advisory-definitions/check.json"],
}


for repo in m.FIXED:
    if repo not in SAMPLES:
        SAMPLES[repo] = sorted(m.PINS[repo + "@" + m.FIXED[repo]][1])


def sample():
    entries = {}
    for repo, files in SAMPLES.items():
        for branch in m.VERSIONS if repo in m.VERSIONED else [m.FIXED[repo]]:
            entries[repo + "@" + branch] = {"commit": BASE_SHA, "files": dict.fromkeys(files, BLOB)}
    return m.validate({"format": 1, "sources": entries})


def changed(base):
    new = deepcopy(base)
    record = new["sources"]["IATI-Schemas@version-2.03"]
    record["commit"] = NEXT
    record["files"]["iati-organisations-schema.xsd"] = NEXT
    return new


class SourceTests(unittest.TestCase):
    def public(self, path):
        repo = path.split("/")[3]
        if "/branches?" in path:
            branches = m.VERSIONS if repo in m.VERSIONED else [m.FIXED[repo]]
            return [{"name": name, "commit": {"sha": BASE_SHA}} for name in branches]
        if "/git/commits/" in path:
            return {"sha": BASE_SHA, "tree": {"sha": BLOB}}
        if "/git/trees/" in path:
            return {
                "sha": BLOB,
                "truncated": False,
                "tree": [
                    {"type": "blob", "sha": BLOB, "path": p} for p in [*SAMPLES[repo], "ignored-note.md"]
                ],
            }
        self.fail(path)

    def test_required_inputs(self):
        with patch.object(m, "api", self.public):
            self.assertEqual(m.collect(), sample())
            self.assertEqual(len(sample()["sources"]), 22)

    def test_new_branch_and_no_prerelease(self):
        def query(path):
            rows = self.public(path)
            if "/IATI-Schemas/branches?" in path:
                rows.extend(
                    {"name": v, "commit": {"sha": BASE_SHA}}
                    for v in ("version-2.04", "version-2.04-rc", "version-1.03")
                )
            return rows

        with patch.object(m, "api", query):
            self.assertEqual(m.changes(sample(), m.collect()), [("IATI-Schemas@version-2.04", 3, 0, 0)])

    def test_no_partial_data(self):
        for bad in ("incomplete", "missing", "wrong", "empty"):

            def query(path):
                data = self.public(path)
                if "/branches?" in path and bad == "missing":
                    return data[:-1]
                if "/trees/" in path:
                    if bad == "incomplete":
                        data["truncated"] = True
                    if bad == "wrong":
                        data["sha"] = NEXT
                    if bad == "empty":
                        data["tree"] = []
                return data

            with self.subTest(bad=bad), patch.object(m, "api", query), self.assertRaises(ValueError):
                m.collect()

    def test_branch_pagination(self):
        with patch.object(m, "api", side_effect=[list(range(100)), [100]]):
            self.assertEqual(list(m.pages("list")), list(range(101)))

    def test_no_change_from_docs(self):
        first = sample()
        latest = sample()
        for entry in latest["sources"].values():
            entry["commit"] = NEXT
        self.assertEqual(m.reconcile(first, latest), first)
        self.assertFalse(m.changes(first, latest))

    def test_update_each_source(self):
        for key, entry in sample()["sources"].items():
            for path in entry["files"]:
                after = sample()
                after["sources"][key]["files"][path] = NEXT
                self.assertEqual(m.changes(sample(), after), [(key, 0, 1, 0)])

    def test_deletion_and_addition(self):
        after = sample()
        files = after["sources"]["IATI-Schemas@version-2.03"]["files"]
        files["new.xsd"] = files.pop("iati-common.xsd")
        self.assertEqual(m.changes(sample(), after), [("IATI-Schemas@version-2.03", 1, 0, 1)])

    def test_transfer_and_key_validation(self):
        self.assertEqual(m.unpack(m.pack(sample())), sample())
        with self.assertRaises(ValueError):
            m.unpack("")
        for path in ("../x.xsd", "/x.xsd", "x\nx.xsd", "ignored.md"):
            doc = sample()
            doc["sources"]["IATI-Schemas@version-2.03"]["files"][path] = BLOB
            with self.assertRaises(ValueError):
                m.validate(doc)

    def test_no_untrusted_content_in_summary(self):
        new = sample()
        new["sources"]["IATI-Schemas@version-2.03"]["files"]["@name$().xsd"] = NEXT
        self.assertNotIn("@name", m.report(sample(), new))

    def test_write_endpoint_boundary(self):
        blocked = [
            ("POST", "/repos/IATI/IATI-Schemas/git/trees", {}),
            ("PATCH", f"/repos/{m.PROJECT}/git/refs/heads/main", {"force": False}),
            ("POST", f"/repos/{m.PROJECT}/git/refs", {"ref": "refs/tags/v1"}),
            ("POST", f"/repos/{m.PROJECT}/pulls/2/reviews", {}),
            ("PUT", f"/repos/{m.PROJECT}/pulls/2/merge", {}),
            (
                "PATCH",
                f"/repos/{m.PROJECT}/git/refs/heads/automation/iati-upstream-" + "f" * 16,
                {"force": True},
            ),
        ]
        with (
            patch.dict(os.environ, {"GH_TOKEN": "dummy"}, clear=True),
            patch.object(m, "build_opener") as client,
        ):
            for method, path, body in blocked:
                with self.assertRaises(ValueError):
                    m.api(path, method, body)
            client.assert_not_called()

    def test_pin_coverage(self):
        import validator_sources

        self.assertEqual(m.PINS["js-validator-api@develop"][0], validator_sources.VALIDATOR)
        self.assertEqual(m.PINS["xpath@master"][0], validator_sources.XPATH)
        for key, (commit, paths) in m.PINS.items():
            repo, ref = key.split("@")
            self.assertTrue(m.valid_ref(repo, ref))
            self.assertTrue(paths)
            self.assertTrue(all(m.wanted(repo, p) for p in paths))
            self.assertEqual(m.oid(commit), commit)
        for name in ("application.csv", "codelists.csv", "rulesets.csv"):
            self.assertTrue(m.wanted("validator-rule-tracker", name))
        # Generator sub-locks cannot silently diverge.
        source = m.read_json((m.ROOT / "standards/sources.json").read_bytes())
        for name in ("iati-schema/rules-lock", "iati-codelists/sources"):
            for key, item in m.read_json((m.ROOT / "crates" / (name + ".json")).read_bytes()).items():
                self.assertEqual(source[key], item)
        for key, item in m.read_json(
            (m.ROOT / "crates/iati-schema/schema-lock.json").read_bytes()
        ).items():
            locked = source["IATI-Schemas-" + key]
            self.assertEqual(locked["commit"], item["commit"])
            self.assertEqual(locked["sha256"], item["sha256"])

    def test_reject_non_inventory_payloads(self):
        for route, method, payload in [
            (
                "git/trees",
                "POST",
                {
                    "base_tree": BLOB,
                    "tree": [
                        {
                            "mode": "100644",
                            "type": "blob",
                            "path": "standards/sources.json",
                            "content": "{}",
                        }
                    ],
                },
            ),
            ("pulls/4", "PATCH", {"base": "other", "body": m.MARKER}),
            ("pulls/4/requested_reviewers", "POST", {"reviewers": ["other"]}),
        ]:
            with self.assertRaises(ValueError):
                m.check_write(route, method, payload)
        with self.assertRaises(ValueError):
            m.read_json('{"format":1,"format":1}')
        with self.assertRaises(ValueError):
            m.validate(sample() | {"format": True})

    def test_scan_without_write_opt_in(self):
        with tempfile.TemporaryDirectory() as tmp:
            summary, output = Path(tmp) / "summary", Path(tmp) / "output"
            env = {"GITHUB_STEP_SUMMARY": str(summary), "GITHUB_OUTPUT": str(output)}
            with (
                patch.dict(os.environ, env, clear=True),
                patch.object(sys, "argv", ["watch", "scan"]),
                patch.object(m, "reviewed", return_value=sample()),
                patch.object(m, "api", self.public),
                patch.object(m, "publish") as publish,
                patch.object(sys, "stdout", io.StringIO()),
            ):
                m.main()
            publish.assert_not_called()
            self.assertIn("No watched changes", summary.read_text())
            self.assertEqual(m.unpack(output.read_text().strip().removeprefix("candidate=")), sample())

    def test_write_principal_and_exact_workflow(self):
        env = dict(
            GITHUB_REPOSITORY=m.PROJECT,
            GITHUB_REPOSITORY_ID=str(m.PROJECT_ID),
            GITHUB_REF="refs/heads/main",
            GITHUB_ACTIONS="true",
            GITHUB_ACTOR_ID=str(m.OWNER_ID),
            GITHUB_TRIGGERING_ACTOR=m.OWNER,
            GITHUB_EVENT_NAME="schedule",
            GH_TOKEN="dummy",
            GITHUB_SHA=BASE_SHA,
            GITHUB_WORKFLOW_SHA=BASE_SHA,
            IATI_CANDIDATE=m.pack(sample()),
            IATI_ALLOW_PR="true",
            IATI_UPSTREAM_PROPOSALS="1",
            GITHUB_WORKFLOW_REF=m.PROJECT + "/.github/workflows/iati-upstream.yml@refs/heads/main",
        )
        invalid = dict(
            GITHUB_REPOSITORY="fork/copy",
            GITHUB_REPOSITORY_ID="123",
            GITHUB_REF="refs/tags/x",
            GITHUB_TRIGGERING_ACTOR="another",
            GITHUB_ACTOR_ID="123",
            GITHUB_EVENT_NAME="pull_request",
            GITHUB_WORKFLOW_REF="other",
            GITHUB_WORKFLOW_SHA=NEXT,
            IATI_ALLOW_PR="false",
        )
        with (
            patch.object(sys, "argv", ["watch", "publish"]),
            patch.object(m, "reviewed", return_value=sample()),
            patch.object(m, "publish", return_value="offline") as publish,
            patch("builtins.print"),
        ):
            for key, value in invalid.items():
                with (
                    patch.dict(os.environ, env | {key: value}, clear=True),
                    self.assertRaises(ValueError),
                ):
                    m.main()
            for event in ("schedule", "workflow_dispatch"):
                enabled = env | {"GITHUB_EVENT_NAME": event}
                for opt_in in (None, "", "0", "true", "01"):
                    disabled = enabled.copy()
                    if opt_in is None:
                        del disabled["IATI_UPSTREAM_PROPOSALS"]
                    else:
                        disabled["IATI_UPSTREAM_PROPOSALS"] = opt_in
                    with (
                        self.subTest(event=event, opt_in=opt_in),
                        patch.dict(os.environ, disabled, clear=True),
                        self.assertRaises(ValueError),
                    ):
                        m.main()
                if event == "workflow_dispatch":
                    preview = enabled | {"IATI_ALLOW_PR": "false"}
                    with patch.dict(os.environ, preview, clear=True), self.assertRaises(ValueError):
                        m.main()
                publish.assert_not_called()
                with patch.dict(os.environ, enabled, clear=True):
                    m.main()
                publish.assert_called_once_with(sample(), sample(), BASE_SHA)
                publish.reset_mock()

    def test_publish_denied_outside_main(self):
        with (
            patch.object(sys, "argv", ["watch", "publish"]),
            patch.dict(
                os.environ, {"GITHUB_REPOSITORY": m.PROJECT, "GITHUB_REF": "refs/heads/other"}, clear=True
            ),
            patch.object(m, "reviewed", return_value=sample()),
            patch.object(m, "api") as fake,
        ):
            with self.assertRaises(ValueError):
                m.main()
            fake.assert_not_called()


class Server:
    """Only allow the intended REST operations. Fail on any unrelated write."""

    def __init__(self):
        self.refs = {"main": BASE_SHA}
        self.prs = []
        self.commits = {}
        self.manifest = {}
        self.writes = []
        self.reviewers = []
        self.ut = unittest.TestCase()
        self.other_files = []
        self.approved = []
        self.move_during_write = False

    def __call__(self, path, method="GET", body=None, **kw):
        root = "/repos/" + m.PROJECT + "/"
        self.ut.assertTrue(path.startswith(root))
        route = path.removeprefix(root)
        if method != "GET":
            self.writes.append((method, route))
        if route.startswith("git/ref/heads/"):
            name = route.removeprefix("git/ref/heads/")
            if name not in self.refs:
                return None
            return {"ref": "refs/heads/" + name, "object": {"sha": self.refs[name]}}
        if route == "git/commits/" + BASE_SHA:
            return {"sha": BASE_SHA, "tree": {"sha": BLOB}}
        if route.startswith("pulls?"):
            return deepcopy(self.prs)
        if route.startswith("compare/"):
            return {"files": [{"filename": m.WATCH, "status": "modified"}] + self.other_files}
        if route.startswith("contents/"):
            tip = route.split("?ref=")[1]
            return {
                "type": "file",
                "encoding": "base64",
                "content": base64.b64encode(self.manifest[tip]).decode(),
            }
        if route.startswith("commits/"):
            return self.commits[route.split("/")[1]]
        if (method, route) == ("POST", "git/trees"):
            self.ut.assertEqual(body["base_tree"], BLOB)
            (item,) = body["tree"]
            self.ut.assertEqual((item["path"], item["mode"], item["type"]), (m.WATCH, "100644", "blob"))
            self.data = item["content"].encode()
            return {"sha": NEXT}
        if (method, route) == ("POST", "git/commits"):
            tip = f"{len(self.commits) + 1:040x}"
            self.ut.assertEqual(body["tree"], NEXT)
            self.ut.assertIn(BASE_SHA, body["parents"])
            self.manifest[tip] = self.data
            self.commits[tip] = {
                "author": BOT.copy(),
                "committer": BOT.copy(),
                "commit": body | {"verification": {"verified": True}},
                "sha": tip,
                "parents": [{"sha": x} for x in body["parents"]],
            }
            if self.move_during_write:
                self.refs["main"] = NEXT
            return {"sha": tip}
        if route == "git/refs" or route.startswith("git/refs/heads/"):
            if route == "git/refs":
                self.ut.assertEqual(method, "POST")
                name = body["ref"].removeprefix("refs/heads/")
                self.ut.assertNotIn(name, self.refs)
            else:
                name = route.removeprefix("git/refs/heads/")
                self.ut.assertEqual(method, "PATCH")
                self.ut.assertIs(body["force"], False)
                self.ut.assertIn(self.refs[name], self.commits[body["sha"]]["commit"]["parents"])
            self.ut.assertTrue(name.startswith("automation/iati-upstream-"))
            self.refs[name] = body["sha"]
            for pr in self.prs:
                if pr["state"] == "open":
                    pr["head"]["sha"] = body["sha"]
            return {}
        if (method, route) == ("POST", "pulls"):
            self.ut.assertEqual(body["base"], "main")
            pr = {
                "number": len(self.prs) + 1,
                "base": {"ref": "main", "repo": {"id": m.PROJECT_ID}},
                "user": BOT.copy(),
                "body": body["body"],
                "state": "open",
                "head": {
                    "repo": {"full_name": m.PROJECT, "id": m.PROJECT_ID},
                    "ref": body["head"],
                    "sha": self.refs[body["head"]],
                },
            }
            self.prs.insert(0, pr)
            return deepcopy(pr)
        if route.endswith("/requested_reviewers"):
            if method == "POST":
                self.ut.assertEqual(body, {"reviewers": [m.OWNER]})
                self.reviewers = [{"login": m.OWNER, "id": m.OWNER_ID}]
            return {"users": self.reviewers}
        if "/reviews?" in route:
            return self.approved
        if route.startswith("pulls/"):
            pr = next(p for p in self.prs if str(p["number"]) == route.split("/")[1])
            if method == "PATCH":
                self.ut.assertIn(set(body), ({"body"}, {"state", "body"}))
                pr.update(body)
            return deepcopy(pr)
        raise AssertionError((method, path))


class ProposalTests(unittest.TestCase):
    def setUp(self):
        self.server = Server()
        mock = patch.object(m, "api", self.server)
        mock.start()
        self.addCleanup(mock.stop)
        self.base = sample()
        self.next = changed(self.base)

    def propose(self, value):
        return m.publish(self.base, value, BASE_SHA)

    def test_initial_baseline_requests_owner(self):
        self.base = {"format": 1, "sources": {}}
        self.assertIn("Opened", self.propose(sample()))
        self.assertIn("Initial inventory", self.server.prs[0]["body"])
        self.assertEqual(self.server.reviewers, [{"login": "codywallace", "id": m.OWNER_ID}])
        self.assertEqual(self.server.refs["main"], BASE_SHA)

    def test_no_change_no_writes(self):
        self.assertEqual(self.propose(sample()), "Unchanged")
        self.assertFalse(self.server.writes)

    def test_generated_baseline_on_disk(self):
        # After review, canonical bytes are mandatory and a no-op cannot write.
        with tempfile.TemporaryDirectory() as tmp, patch.object(m, "ROOT", Path(tmp)):
            path = Path(tmp) / m.WATCH
            path.parent.mkdir()
            path.write_bytes(m.encode(self.base))
            original = path.read_bytes()
            self.assertEqual(m.reviewed(), self.base)
            with self.assertRaises(ValueError):
                m.publish(self.base, {"format": 1, "sources": {}}, BASE_SHA)
            self.assertFalse(self.server.writes)
            self.assertEqual(path.read_bytes(), original)
            path.write_bytes(original + b" ")
            with self.assertRaises(ValueError):
                m.reviewed()

    def test_rolling_pr(self):
        self.propose(self.next)
        self.server.writes.clear()
        same = deepcopy(self.next)
        same["sources"]["IATI-Schemas@version-2.03"]["commit"] = "e" * 40
        self.assertIn("Already pending", self.propose(same))
        self.assertFalse(self.server.writes)
        after = deepcopy(self.next)
        after["sources"]["IATI-Schemas@version-2.03"]["files"]["other.xsd"] = NEXT
        after["sources"]["IATI-Schemas@version-2.03"]["commit"] = "d" * 40
        self.assertIn("Refreshed", self.propose(after))
        self.assertEqual(len(self.server.prs), 1)
        self.assertEqual(len(self.server.commits), 2)

    def test_reverted(self):
        self.propose(self.next)
        self.assertIn("Closed obsolete", self.propose(self.base))
        self.assertEqual(self.server.prs[0]["state"], "closed")

    def test_reappearance_after_upstream_reversion(self):
        self.propose(self.next)
        self.propose(self.base)
        self.assertIn("Opened", self.propose(self.next))
        self.assertEqual(sum(p["state"] == "open" for p in self.server.prs), 1)

    def test_pending_request_not_duplicated(self):
        self.propose(self.next)
        after = deepcopy(self.next)
        after["sources"]["IATI-Schemas@version-2.03"]["files"]["other.xsd"] = NEXT
        after["sources"]["IATI-Schemas@version-2.03"]["commit"] = "d" * 40
        self.server.writes.clear()
        self.propose(after)
        self.assertNotIn(("POST", "pulls/1/requested_reviewers"), self.server.writes)

    def test_owner_declined(self):
        self.propose(self.next)
        self.server.prs[0]["state"] = "closed"
        self.server.writes.clear()
        self.assertIn("previously closed", self.propose(self.next))
        self.assertFalse(self.server.writes)

    def test_recover_request_interrupted(self):
        self.propose(self.next)
        self.server.reviewers.clear()
        self.server.writes.clear()
        self.propose(self.next)
        self.assertEqual(self.server.writes, [("POST", "pulls/1/requested_reviewers")])

    def test_current_owner_review_not_re_requested(self):
        self.propose(self.next)
        self.server.reviewers.clear()
        self.server.approved = [
            {
                "user": {"login": m.OWNER, "id": m.OWNER_ID},
                "state": "APPROVED",
                "commit_id": self.server.prs[0]["head"]["sha"],
            }
        ]
        self.server.writes.clear()
        self.propose(self.next)
        self.assertFalse(self.server.writes)

    def test_stale_review_and_forged_principal(self):
        self.propose(self.next)
        self.server.reviewers.clear()
        self.server.approved = [
            {"user": {"login": m.OWNER, "id": m.OWNER_ID}, "state": "APPROVED", "commit_id": BASE_SHA}
        ]
        self.server.writes.clear()
        self.propose(self.next)
        self.assertEqual(self.server.writes, [("POST", "pulls/1/requested_reviewers")])
        self.server.writes.clear()
        pr = self.server.prs[0]
        tip = pr["head"]["sha"]
        for obj, key, bad in [
            (pr["user"], "id", 100),
            (pr["head"]["repo"], "id", 100),
            (self.server.commits[tip]["commit"]["verification"], "verified", False),
        ]:
            with patch.dict(obj, {key: bad}), self.assertRaises(ValueError):
                self.propose(self.next)
        self.assertFalse(self.server.writes)

    def test_unexpected_human_change(self):
        self.propose(self.next)
        self.server.writes.clear()
        self.server.other_files = [{"filename": "README.md", "status": "modified"}]
        with self.assertRaises(ValueError):
            self.propose(self.base)
        self.server.other_files.clear()
        self.server.commits[self.server.prs[0]["head"]["sha"]]["author"]["login"] = "human"
        with self.assertRaises(ValueError):
            self.propose(self.base)
        self.assertFalse(self.server.writes)

    def test_unexpected_pr_author(self):
        self.propose(self.next)
        self.server.prs[0]["user"]["login"] = "unrelated"
        self.server.writes.clear()
        with self.assertRaises(ValueError):
            self.propose(self.next)
        self.assertFalse(self.server.writes)

    def test_race_before_reference(self):
        self.server.move_during_write = True
        with self.assertRaises(ValueError):
            self.propose(self.next)
        self.assertEqual(list(self.server.refs), ["main"])
        self.assertFalse(self.server.prs)

    def test_wrong_default_head(self):
        self.server.refs["main"] = NEXT
        with self.assertRaises(ValueError):
            self.propose(self.next)
        self.assertFalse(self.server.writes)


class TransportTests(unittest.TestCase):
    def test_transport_contract(self):
        server = Server()

        class OfflineOpener:
            def open(self, request, timeout):
                path = request.full_url.removeprefix("https://api.github.com")
                payload = json.loads(request.data) if request.data else None
                result = server(path, request.get_method(), payload)
                if result is None:
                    raise m.HTTPError(request.full_url, 404, "Missing", {}, None)
                return io.BytesIO(json.dumps(result).encode())

        base = sample()
        first = changed(base)
        second = deepcopy(first)
        second["sources"]["validator-rule-tracker@main"].update(commit=NEXT, files={"rulesets.csv": NEXT})
        with (
            patch.dict(os.environ, {"GH_TOKEN": "test"}, clear=True),
            patch.object(m, "build_opener", return_value=OfflineOpener()),
        ):
            for candidate, expected in [
                (first, "Opened"),
                (first, "Already pending"),
                (second, "Refreshed"),
                (base, "Closed obsolete"),
                (second, "Opened"),
            ]:
                self.assertIn(expected, m.publish(base, candidate, BASE_SHA))
            with self.assertRaises(ValueError):
                m.api(f"/repos/{m.PROJECT}/../pulls")


if __name__ == "__main__":
    unittest.main()
