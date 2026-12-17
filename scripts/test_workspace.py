"""Local regression tests for the repository checks. No credentials or network required."""

import graphlib
import json
import tempfile
import unittest
from pathlib import Path

import readme_check
import workspace as w


def package(name):
    return {
        "publish": None,
        "version": "0.2.0",
        "name": name,
        "dependencies": [],
        "manifest_path": str(w.ROOT / "crates" / name / "Cargo.toml"),
    }


def dep(name, kind=None, req="^0.2.0"):
    return {
        "name": name,
        "kind": kind,
        "req": req,
        "path": str(w.ROOT / "crates" / name),
        "optional": True,
    }


class WorkspaceTests(unittest.TestCase):
    def test_keep_user_prose_and_idempotent(self):
        page = "before\n<!-- iati:badges -->\nold\n<!-- /iati:badges -->\nafter\n"
        new = w.replace(page, "badges", "fresh")
        self.assertEqual(new, page.replace("old", "fresh"))
        self.assertEqual(new, w.replace(new, "badges", "fresh"))

    def test_broken_markers(self):
        for body in [
            "",
            "<!-- /iati:x --><!-- iati:x -->",
            "<!-- iati:x -->" * 2 + "<!-- /iati:x -->",
        ]:
            with self.assertRaises(ValueError):
                w.replace(body, "x", "text")

    def test_registry_badges(self):
        name = "iati-fx"
        first = w.header(name, "0.2.0", "1.95", set())
        self.assertNotIn("crates.io/crates/", first)
        self.assertNotIn("unreleased", first)
        self.assertIn("No registry release", w.header(name, "0.2.0", "1.95", set(), root=True))
        self.assertIn("/crates/d/iati-fx", w.header(name, "0.2.0", "1.95", {name}))
        self.assertIn("0.2.0--rc.1", w.header(name, "0.2.0-rc.1", "1.95", set()))

    def test_order_includes_optional_renamed_and_build_dependencies(self):
        p = {s: package(s) for s in ["app", "types", "model"]}
        p["app"]["dependencies"] = [dict(dep("model"), rename="m")]
        p["model"]["dependencies"] = [dep("types", "build")]
        p["types"]["dependencies"] = [dep("app", "dev", "*")]
        self.assertEqual(
            [v[1] for v in w.release_plan(p)], ["types-v0.2.0", "model-v0.2.0", "app-v0.2.0"]
        )
        p["types"]["dependencies"] = [dep("app", "dev")]
        with self.assertRaises(graphlib.CycleError):
            w.release_plan(p)

    def test_block_unresolved_and_unversioned_edges(self):
        p = {s: package(s) for s in ["app", "types"]}
        for d in [
            dep("types", req="*"),
            dep("types", req="^0.1.1"),
            dep("types", req="^0.2.1"),
            dict(dep("types"), registry="other"),
            dep("absent"),
            dict(dep("types"), path="/wrong"),
        ]:
            p["app"]["dependencies"] = [d]
            with self.assertRaises(ValueError):
                w.release_plan(p)
        p["app"]["publish"] = ["elsewhere"]
        p["app"]["dependencies"] = []
        with self.assertRaises(ValueError):
            w.release_plan(p)

    def test_readme_example_integrity(self):
        original = (w.ROOT / "README.md").read_text()
        with tempfile.TemporaryDirectory() as directory:
            page = Path(directory) / "README.md"
            for broken in [
                original.replace("iati = {", "alias = {"),
                original.replace("<!-- iati:example -->", ""),
                original.replace("```rust", "```text"),
            ]:
                page.write_text(broken)
                with self.assertRaises(ValueError):
                    readme_check.example(page, "iati-crates", True)

    def policies(self):
        directory = w.ROOT / ".github/rulesets"
        return {p.name: json.loads(p.read_text()) for p in directory.rglob("*.json")}

    def check_separation(self, policies):
        # Validate the entire set, not just the first matching file or rule.
        main, review, lock, creation = (
            "01-main.json",
            "02-review.json",
            "03-tag-integrity.json",
            "04-tag-creation.json",
        )
        self.assertEqual(set(policies), {main, review, lock, creation})
        for path, policy in policies.items():
            branch = path in (main, review)
            self.assertEqual(policy["enforcement"], "active")
            self.assertEqual(policy["target"], "branch" if branch else "tag")
            refs = ["refs/heads/main"] if branch else ["refs/tags/iati-*-v*", "refs/tags/v*"]
            self.assertEqual(policy["conditions"], {"ref_name": {"include": refs, "exclude": []}})
            mode = {review: "pull_request", creation: "always"}.get(path)
            self.assertEqual(
                policy["bypass_actors"],
                []
                if not mode
                else [{"actor_id": 115330226, "actor_type": "User", "bypass_mode": mode}],
            )
            kinds = {
                main: ["deletion", "non_fast_forward", "pull_request", "required_status_checks"],
                review: ["pull_request"],
                lock: ["deletion", "update", "non_fast_forward"],
                creation: ["creation"],
            }
            self.assertCountEqual([r["type"] for r in policy["rules"]], kinds[path])
            for rule in policy["rules"]:
                if rule["type"] == "pull_request":
                    self.assertEqual(
                        rule["parameters"],
                        {
                            "dismiss_stale_reviews_on_push": path == review,
                            "require_code_owner_review": path == review,
                            "required_approving_review_count": int(path == review),
                            "require_last_push_approval": False,
                            "required_review_thread_resolution": True,
                        },
                    )
                elif rule["type"] == "required_status_checks":
                    self.assertEqual(
                        rule["parameters"],
                        {
                            "required_status_checks": [
                                {"context": "IATI required", "integration_id": 15368}
                            ],
                            "strict_required_status_checks_policy": True,
                            "do_not_enforce_on_create": False,
                        },
                    )
                else:
                    self.assertEqual(set(rule), {"type"})

    def test_owner_can_merge_after_ci_without_a_second_reviewer(self):
        self.check_separation(self.policies())

    def test_deadlock_and_bypass_mutations(self):
        # Independently change one setting at a time. Any accepted mutation fails the gate.
        owner = {"actor_id": 115330226, "actor_type": "User", "bypass_mode": "pull_request"}
        attacks = {
            "removed exception": lambda a, b, c, d: b["bypass_actors"].clear(),
            "role": lambda a, b, c, d: b["bypass_actors"][0].update(actor_type="RepositoryRole"),
            "second account": lambda a, b, c, d: b["bypass_actors"].append(dict(owner, actor_id=1)),
            "wrong account": lambda a, b, c, d: b["bypass_actors"][0].update(actor_id=1),
            "direct pushes": lambda a, b, c, d: b["bypass_actors"][0].update(bypass_mode="always"),
            "CI bypass": lambda a, b, c, d: a["bypass_actors"].append(owner),
            "force pushes": lambda a, b, c, d: a["rules"].remove({"type": "non_fast_forward"}),
            "main deletion": lambda a, b, c, d: a["rules"].remove({"type": "deletion"}),
            "tag update": lambda a, b, c, d: c["bypass_actors"].append(
                dict(owner, bypass_mode="always")
            ),
            "tag creation": lambda a, b, c, d: d["bypass_actors"].append(dict(owner, actor_id=2)),
            "duplicate PR rule": lambda a, b, c, d: a["rules"].extend(b["rules"]),
            "empty status list": lambda a, b, c, d: a["rules"][3]["parameters"][
                "required_status_checks"
            ].clear(),
            "different CI app": lambda a, b, c, d: a["rules"][3]["parameters"][
                "required_status_checks"
            ][0].update(integration_id=1),
            "overlapping requirements": lambda a, b, c, d: a["rules"][2]["parameters"].update(
                required_approving_review_count=1
            ),
            "last push review": lambda a, b, c, d: a["rules"][2]["parameters"].update(
                require_last_push_approval=True
            ),
            "team review": lambda a, b, c, d: a["rules"][2]["parameters"].update(
                required_reviewers=[{}]
            ),
            "stale approval": lambda a, b, c, d: b["rules"][0]["parameters"].update(
                dismiss_stale_reviews_on_push=False
            ),
            "missing owner review": lambda a, b, c, d: b["rules"][0]["parameters"].update(
                require_code_owner_review=False
            ),
            "threads": lambda a, b, c, d: a["rules"][2]["parameters"].update(
                required_review_thread_resolution=False
            ),
        }
        for description, change in attacks.items():
            policies = self.policies()
            change(*(policies[k] for k in sorted(policies)))
            with self.subTest(change=description), self.assertRaises(AssertionError):
                self.check_separation(policies)
        duplicate = self.policies()
        duplicate["extra.json"] = dict(duplicate["02-review.json"], bypass_actors=[])
        with self.assertRaises(AssertionError):
            self.check_separation(duplicate)

    def test_required_aggregate(self):
        workflows = w.ROOT / ".github/workflows"
        text = (workflows / "ci.yml").read_text()
        self.assertEqual(
            sum(
                p.read_text().count("name: IATI required\n")
                for p in workflows.iterdir()
                if p.suffix in {".yml", ".yaml"}
            ),
            1,
        )
        for term in (
            "pull_request_target:",
            "secrets.",
            "id-token: write",
            "contents: write",
            "cargo publish",
            "continue-on-error:",
            "paths-ignore:",
            "paths:",
        ):
            self.assertNotIn(term, text)
        self.assertEqual(text.count("actions/checkout@"), text.count("persist-credentials: false"))
        self.assertIn("bash scripts/examples.sh", (w.ROOT / "scripts/dev.sh").read_text())
        for term in (
            "bash scripts/dev.sh full",
            "bash scripts/dev.sh nextest",
            "scripts/standards.py",
            "scripts/rules.py",
            "scripts/validator_audit.py",
            "scripts/memory.py",
            "scripts/validation_memory.py",
            "scripts/gateway_fixtures.py",
            "needs: [workspace, evidence]",
            "if: ${{ always() }}",
            "RUST_RESULT: ${{ needs.workspace.result }}",
            "EVIDENCE_RESULT: ${{ needs.evidence.result }}",
            'test "$RUST_RESULT" = success && test "$EVIDENCE_RESULT" = success',
        ):
            self.assertIn(term, text)
        codeowners = (w.ROOT / ".github/CODEOWNERS").read_text()
        self.assertEqual(
            [s.strip() for s in codeowners.splitlines() if s.strip() and not s.startswith("#")],
            ["* @codywallace"],
        )


if __name__ == "__main__":
    unittest.main()
