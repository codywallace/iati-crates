"""Local regression tests for the repository checks. No credentials or network required."""

import datetime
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

    def test_root_page_shows_one_dated_total_for_every_package(self):
        seen = w.Snapshot("0.2.0", datetime.date(2026, 12, 22), {"iati-fx": 11})
        root = w.header("iati-crates", "0.2.0", "1.95", {"iati-crates"}, root=True, observed=seen)
        self.assertIn(
            "1%20crate%20%C2%B7%20all--time%20downloads-11%20%C2%B7%2022%20Dec%202026-087e83", root
        )
        self.assertIn("across 1 published crate, 11 on 22 Dec 2026", root)
        self.assertNotIn("/crates/d/", root)
        self.assertNotIn("downloads", w.header("iati-crates", "0.2.0", "1.95", {"iati-crates"}, root=True))
        many = seen._replace(downloads={"iati-fx": 11, "iati-types": 6785, "iati-xml": 5898})
        self.assertIn("3 published crates, 12,694 on", w.combined_downloads(many))
        self.assertIn("3%20crates%20%C2%B7", w.combined_downloads(many))

    def test_catalogue_and_install_follow_the_released_version(self):
        seen = w.Snapshot("0.2.0", datetime.date(2026, 12, 22), {"iati-fx": 11})
        rows = w.table({"iati-fx"}, seen)
        self.assertEqual(len(rows.splitlines()), 2 + len(w.CATALOG))
        self.assertIn("**[iati-fx](https://crates.io/crates/iati-fx/0.2.0)**", rows)
        self.assertIn("[API&nbsp;docs](https://docs.rs/iati-fx/0.2.0/iati_fx/)", rows)
        self.assertIn(
            "**[iati-xml](crates/iati-xml)**<br>[Guide](crates/iati-xml)&nbsp;·&nbsp;Unreleased", rows
        )
        self.assertNotIn("0.2.0", w.table({"iati-fx"}))
        self.assertIn("https://docs.rs/iati-fx/)", w.table({"iati-fx"}))
        self.assertIn('version = "0.2.0"', w.install({"iati-crates"}, seen))
        for published, observed in [({"iati-crates"}, None), (set(), seen)]:
            self.assertNotIn("version", w.install(published, observed))

    REGISTRY = (
        "# reviewed list\n"
        'published = ["iati-fx", "iati-types"]\n'
        "\n[snapshot]\n"
        'version = "0.2.0"\n'
        "date = 2026-12-22\n"
        "\n[snapshot.downloads]\n"
        "iati-fx = 11\n"
        "iati-types = 6785\n"
    )

    def test_snapshot_counts_each_published_package_once(self):
        good = self.REGISTRY
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "registry.toml"
            path.write_text(good)
            seen = w.snapshot(path)
            self.assertEqual((seen.version, seen.date), ("0.2.0", datetime.date(2026, 12, 22)))
            self.assertEqual(sum(seen.downloads.values()), 6796)
            for broken in [
                good.replace("iati-types = 6785\n", ""),  # A published package is left out.
                good + "iati-xml = 1\n",  # An unpublished package is counted.
                good + "iati-fx = 1\n",  # A package is counted twice.
                good.replace("= 11", "= -1"),
                good.replace("= 11", "= true"),
                good.replace("= 11", "= 1.5"),
                good.replace("2026-12-22", '"2026-12-22"'),
                good.replace('"0.2.0"', '"0.2"'),
                good.replace("date = 2026-12-22\n", ""),
            ]:
                self.assertNotEqual(broken, good)
                path.write_text(broken)
                with self.assertRaises(ValueError):
                    w.snapshot(path)
            path.write_text('published = ["iati-fx"]\n')
            self.assertIsNone(w.snapshot(path))

    def test_refresh_counts_exact_ids_and_a_failure_keeps_the_dated_total(self):
        crates = [
            {"id": "iati-fx", "downloads": 12, "max_stable_version": "0.2.0"},
            {"id": "iati-types", "downloads": 6800, "max_stable_version": "0.2.0"},
            {"id": "iati-types-extra", "downloads": 999, "max_stable_version": "9.9.9"},
        ]
        asked = []

        def answer(names):
            asked.append(names)
            return {"crates": crates}

        def offline(names):
            raise OSError("offline")

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "registry.toml"
            path.write_text(self.REGISTRY)
            w.refresh(path, today=datetime.date(2027, 1, 5), fetch=answer)
            self.assertEqual(asked, [["iati-fx", "iati-types"]])
            seen = w.snapshot(path)
            self.assertEqual(seen.date, datetime.date(2027, 1, 5))
            self.assertEqual(seen.downloads, {"iati-fx": 12, "iati-types": 6800})
            saved = path.read_text()
            self.assertTrue(saved.startswith(self.REGISTRY.split("\n[snapshot]")[0]))
            # A second refresh with the same answer and date changes nothing.
            w.refresh(path, today=datetime.date(2027, 1, 5), fetch=answer)
            self.assertEqual(path.read_text(), saved)
            failures = [
                offline,
                lambda names: {"crates": crates[:1]},
                lambda names: {"crates": crates[:2] + crates[:1]},
                lambda names: {"crates": [dict(crates[0], max_stable_version="0.3.0"), crates[1]]},
                lambda names: {"crates": [dict(crates[0], max_stable_version=None), crates[1]]},
                lambda names: {"crates": [dict(crates[0], downloads=None), crates[1]]},
                lambda names: {"crates": [dict(crates[0], downloads=True), crates[1]]},
                lambda names: {},
                lambda names: [],
            ]
            for fetch in failures:
                with self.assertRaisesRegex(ValueError, "Kept 6,812 from 2027-01-05"):
                    w.refresh(path, today=datetime.date(2027, 2, 1), fetch=fetch)
                self.assertEqual(path.read_text(), saved)
                self.assertEqual([p.name for p in Path(directory).iterdir()], ["registry.toml"])

    def test_refresh_counts_a_package_added_to_the_list(self):
        # A first release joins the list before any snapshot counts it.
        grown = self.REGISTRY.replace('"iati-types"]', '"iati-types", "iati-cli"]')
        self.assertNotEqual(grown, self.REGISTRY)
        crates = [
            {"id": "iati-cli", "downloads": 3, "max_stable_version": "0.3.0"},
            {"id": "iati-fx", "downloads": 12, "max_stable_version": "0.3.0"},
            {"id": "iati-types", "downloads": 6800, "max_stable_version": "0.3.0"},
        ]

        def offline(names):
            raise OSError("offline")

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "registry.toml"
            path.write_text(grown)
            # The earlier total no longer describes the list, so reading it fails and says what to run.
            with self.assertRaisesRegex(ValueError, "workspace.py refresh"):
                w.snapshot(path)
            # A failed refresh leaves the file alone and does not claim to have kept a total.
            with self.assertRaisesRegex(ValueError, "counts a different list and is left as it was"):
                w.refresh(path, today=datetime.date(2027, 1, 5), fetch=offline)
            self.assertEqual(path.read_text(), grown)
            asked = []

            def answer(names):
                asked.append(names)
                return {"crates": crates}

            w.refresh(path, today=datetime.date(2027, 1, 5), fetch=answer)
            self.assertEqual(asked, [["iati-cli", "iati-fx", "iati-types"]])
            seen = w.snapshot(path)
            self.assertEqual((seen.version, seen.date), ("0.3.0", datetime.date(2027, 1, 5)))
            self.assertEqual(seen.downloads, {"iati-cli": 3, "iati-fx": 12, "iati-types": 6800})
            self.assertEqual([p.name for p in Path(directory).iterdir()], ["registry.toml"])
            # A package taken off the list is no longer counted.
            shrunk = path.read_text().replace('"iati-types", "iati-cli"]', '"iati-types"]')
            self.assertNotEqual(shrunk, path.read_text())
            path.write_text(shrunk)
            w.refresh(path, today=datetime.date(2027, 1, 6), fetch=lambda names: {"crates": crates[1:]})
            self.assertEqual(w.snapshot(path).downloads, {"iati-fx": 12, "iati-types": 6800})
            # A file that is broken in any other way is still refused before the network is read.
            del asked[:]
            path.write_text(self.REGISTRY.replace("= 11", "= -1"))
            with self.assertRaisesRegex(ValueError, "whole numbers"):
                w.refresh(path, today=datetime.date(2027, 1, 7), fetch=answer)
            self.assertEqual(asked, [])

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

    def test_the_command_is_released_with_the_libraries_and_has_no_readme_program(self):
        self.assertEqual(w.COMMANDS, {"iati-cli"})
        self.assertLess(w.COMMANDS, w.CATALOG.keys())
        self.assertEqual(list(w.CATALOG)[-1], "iati-cli")
        # Until its first release is confirmed the root table links to the guide only.
        (row,) = [line for line in w.table(set()).splitlines() if "iati-cli" in line]
        self.assertIn("Unreleased", row)
        self.assertNotIn("crates.io", row)
        seen = w.Snapshot("0.3.0", None, {})
        (row,) = [line for line in w.table({"iati-cli"}, seen).splitlines() if "iati-cli" in line]
        self.assertIn("https://crates.io/crates/iati-cli/0.3.0", row)
        self.assertIn("https://docs.rs/iati-cli/0.3.0/iati_cli/", row)
        # Its guide shows commands, so it is not one of the marked Rust programs.
        source = (w.ROOT / "scripts/readme_check.py").read_text()
        self.assertIn("if name not in w.COMMANDS", source)
        guide = (w.ROOT / "crates/iati-cli/README.md").read_text()
        self.assertNotIn("<!-- iati:example -->", guide)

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
