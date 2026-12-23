"""Offline test data for archive and registry preflight."""

import io
import tarfile
import tempfile
import unittest
from pathlib import Path

import links
import release_check as r


class Releases(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.path = Path(d.name)
        self.pkg = {
            "name": "iati-example",
            "version": "0.2.0",
            "license": r.w.LICENSE,
            "manifest_path": str(self.path / "Cargo.toml"),
        }
        self.root = "iati-example-0.2.0"
        self.contents = {
            "README.md": b"Example",
            "src/lib.rs": b"",
            **{k: r.w.canonical_notice(k).read_bytes() for k in r.w.NOTICE_HASHES},
            "Cargo.toml": (f'[package]\nname="iati-example"\nversion="0.2.0"\nlicense="{r.w.LICENSE}"\n').encode(),
        }
        for file, contents in self.contents.items():
            if file != "Cargo.toml":
                (self.path / file).parent.mkdir(parents=True, exist_ok=True)
                (self.path / file).write_bytes(contents)
        self.owners = {"users": [{"kind": "user", "login": r.OWNER[1], "id": r.OWNER[0]}]}
        self.data = {
            "crate": {"name": self.pkg["name"], "repository": r.w.REPO, "max_version": "0.1.0"},
            "versions": [{"num": "0.1.0"}],
        }
        self.published = {self.pkg["name"]}

    def archive(self, extra=None):
        with tarfile.open(self.path / (self.root + ".crate"), "w:gz") as t:
            for key, value in list(self.contents.items()) + (extra or []):
                info = tarfile.TarInfo(f"{self.root}/{key}")
                info.size = len(value)
                t.addfile(info, io.BytesIO(value))
        return r.review_archive(self.path, self.pkg)

    def fetch(self, name, **kwargs):
        return self.owners if name.endswith("/owners") else self.data

    def test_missing_terms_and_redirects(self):
        for filename in r.w.NOTICE_HASHES:
            saved = self.contents.pop(filename)
            with self.assertRaisesRegex(ValueError, "missing"):
                self.archive()
            self.contents[filename] = saved
        path = self.path / "iati-validator"
        path.mkdir()
        (path / "LICENSE").symlink_to("not-in-package")
        with self.assertRaisesRegex(ValueError, "link"):
            r.w.check_notices(path)
        self.contents["Cargo.toml"] = self.contents["Cargo.toml"].replace(r.w.LICENSE.encode(), b"Unreviewed")
        with self.assertRaisesRegex(ValueError, "license"):
            self.archive()
        self.pkg["license"] = "Unreviewed"
        with self.assertRaisesRegex(ValueError, "license"):
            self.archive()

    def test_reject_mixed_and_stale_terms(self):
        for choice in ("MIT OR Apache-2.0", "AGPL-3.0-or-later", "AGPL-3.0-only OR MIT"):
            with self.assertRaises(ValueError):
                r.check_manifest(f'[package]\nlicense="{choice}"'.encode(), {"license": choice})
        for name in r.w.NOTICE_HASHES:
            saved = self.contents[name]
            self.contents[name] += b"changed"
            with self.assertRaises(ValueError):
                self.archive()
            self.contents[name] = saved

    def test_license_guide_and_agreement(self):
        (self.path / r.w.LEGAL).mkdir(parents=True)
        for name in ["Cargo.toml", "docs/legal/CLA.md", "docs/legal/LICENSING.md"]:
            (self.path / name).write_bytes((r.w.ROOT / name).read_bytes())
        for name, bad in [
            ("docs/legal/CLA.md", "old"),
            ("docs/legal/LICENSING.md", "All vendors owe fees."),
            ("Cargo.toml", ""),
        ]:
            path = self.path / name
            saved = path.read_text()
            path.write_text(saved + bad if bad else saved.replace(r.w.LICENSE, "MIT"))
            with self.assertRaisesRegex(ValueError, "workspace license|contributor or vendor"):
                r.w.check_licensing(self.path)
            path.write_text(saved)

    def test_consolidated_notices(self):
        w = r.w
        root = self.path / "repo"
        for base, names in [
            (w.LEGAL, ("CLA.md", "CLA-FAQ.md", "LICENSING.md", w.NOTICES)),
            (Path(".github"), ("CONTRIBUTING.md", "SECURITY.md")),
        ]:
            (root / base).mkdir(parents=True)
            for name in names:
                (root / base / name).write_bytes((w.ROOT / base / name).read_bytes())
        w.check_structure(root)
        notice = root / w.LEGAL / w.NOTICES
        original = notice.read_bytes()
        for marker in [b"Copyright (c) 2025 Cody Wallace", b"Apache License"]:
            # Change the embedded grant, not the preceding explanation.
            pos = original.rindex(marker)
            notice.write_bytes(original[:pos] + original[pos + 1:])
            with self.assertRaisesRegex(ValueError, "historical grants"):
                w.check_structure(root)
        notice.write_bytes(original)
        for rel in ["CLA.md", "SECURITY.md", w.NOTICES]:
            (root / rel).write_bytes(b"obsolete")
            with self.assertRaisesRegex(ValueError, "root copy"):
                w.check_structure(root)
            (root / rel).unlink()
        (root / ".github/CONTRIBUTING.md").unlink()
        with self.assertRaisesRegex(ValueError, "Missing"):
            w.check_structure(root)
        for marker in [b"Ben Webb", b"CC BY 4.0", b"Copyright (c) 2025 Cody Wallace"]:
            self.contents[w.NOTICES] = original.replace(marker, b"")
            with self.assertRaisesRegex(ValueError, "notice differs"):
                self.archive()

    def test_standalone_legacy_material_is_excluded(self):
        for name in ["LICENSES/MIT.txt", "LICENSES/Apache-2.0.txt", "LICENSE-APACHE", "LICENSE-MIT"]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.archive([(name, b"legacy")])
        (self.path / "LICENSES").mkdir()
        with self.assertRaisesRegex(ValueError, "standalone legacy"):
            r.w.check_notices(self.path)

    def test_standalone_readme_and_policy_links(self):
        w = r.w
        page = w.ROOT / "crates/iati-types/README.md"
        for target in (
            "../../.github/CONTRIBUTING.md",
            "../../docs/legal/CLA.md",
            w.REPO + "/blob/main/CLA.md",
            w.REPO + "/blob/main/LICENSE",
            w.REPO + "/blob/main/docs/legal/CLA.md",
            w.REPO + "/blob/main/.github/CONTRIBUTING.md",
        ):
            with self.subTest(target=target), self.assertRaises(ValueError):
                links.resolve(page, target)
        self.assertEqual(
            links.resolve(w.ROOT / ".github/CONTRIBUTING.md", "../docs/legal/CLA.md"),
            w.ROOT / w.LEGAL / "CLA.md",
        )
        root = (w.ROOT / "README.md").read_text()
        for heading in ("License", "Contributing"):
            self.assertEqual(root.count(f"\n## {heading}\n"), 1)
        for path in (
            "LICENSE",
            "docs/legal/CLA.md",
            "docs/legal/LICENSING.md",
            "docs/legal/THIRD-PARTY-NOTICES.md",
            ".github/CONTRIBUTING.md",
        ):
            self.assertIn(path, set(links.targets(root)))

    def test_stale_badge(self):
        from unittest.mock import patch

        w = r.w
        for page in [
            w.ROOT / "README.md",
            *(w.ROOT / "crates" / name / "README.md" for name in w.CATALOG),
        ]:
            # The default branch may still serve the previous edition's MIT license.
            target = "./LICENSE" if page.parent == w.ROOT else "https://spdx.org/licenses/AGPL-3.0-only.html"
            badge = [line for line in page.read_text().splitlines() if "/badge/license-" in line]
            self.assertEqual(len(badge), 1, page)
            self.assertIn("/badge/license-AGPL--3.0--only-", badge[0])
            self.assertTrue(badge[0].endswith(f")]({target})"), page)
        with patch.object(w, "header", return_value="MIT OR Apache-2.0"):
            with self.assertRaisesRegex(ValueError, "Stale sections"):
                w.render(w.metadata(), w.registry())

    def test_consistent_package(self):
        self.assertRegex(self.archive(), r"^[0-9a-f]{64}$")

    def test_reject_unsafe_entries(self):
        for path in [
            "../escaped",
            ".env",
            "sub/.Env.local",
            "local-docs/x",
            "LICENSE",
            "dir//file",
        ]:
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.archive([(path, b"")])
        with self.assertRaisesRegex(ValueError, "possible credential"):
            self.archive([("fixture.txt", b"cio" + b"x" * 32)])
        self.assertFalse((self.path / "escaped").exists())

    def test_stale_or_incomplete_package(self):
        self.contents["README.md"] = b"Old"
        with self.assertRaisesRegex(ValueError, "README differs"):
            self.archive()
        self.contents.pop("README.md")
        with self.assertRaisesRegex(ValueError, "missing"):
            self.archive()

    def test_unreviewed_files_and_stale_code(self):
        for path in ["internal-notes.md", "src/LIB.rs", "fixtures/secret.json", "test:ads"]:
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.archive([(path, b"")])
        for key in ("src/lib.rs", *r.w.NOTICE_HASHES):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "differs"):
                self.contents[key] += b"0"
                self.archive()
            self.contents[key] = self.contents[key][:-1]

    def test_a_command_package_carries_its_build_script_and_samples(self):
        added = (("build.rs", b"fn main() {}\n"), ("samples/a.xml", b"<a/>"), ("samples/rates.json", b"{}"))
        for file, contents in added:
            (self.path / file).parent.mkdir(parents=True, exist_ok=True)
            (self.path / file).write_bytes(contents)
            self.contents[file] = contents
        self.archive()
        # Each is compared with the reviewed source, and nothing else rides along.
        self.contents["samples/a.xml"] = b"<b/>"
        with self.assertRaisesRegex(ValueError, "differs"):
            self.archive()
        self.contents["samples/a.xml"] = b"<a/>"
        for path in ("samples/notes.txt", "samples/.hidden.xml", "build.sh"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.archive([(path, b"")])
        self.contents.pop("build.rs")
        with self.assertRaisesRegex(ValueError, "missing"):
            self.archive()

    def test_renamed_dependency_and_target_path(self):
        self.contents["Cargo.toml"] += (
            b'\n[build-dependencies.alias]\npackage="iati-types"\nversion="0.1"'
        )
        with self.assertRaisesRegex(ValueError, "sibling"):
            self.archive()
        self.contents["Cargo.toml"] = self.contents["Cargo.toml"].split(b"[build-")[0]
        self.contents["Cargo.toml"] += b'[target.other.dev-dependencies.a]\npath="/tmp"'
        with self.assertRaisesRegex(ValueError, "registry"):
            self.archive()

    def test_underscore_collision_and_newer_release(self):
        with self.assertRaisesRegex(ValueError, "conflict"):
            r.registry_status(self.pkg, set(), lambda n, **kw: {} if "_" in n else None)
        self.data["versions"].append({"num": "0.3.0"})
        with self.assertRaisesRegex(ValueError, "higher"):
            r.registry_status(self.pkg, self.published, self.fetch)

    def test_paths_inside_public_urls(self):
        self.contents["src/lib.rs"] = b"// https://www.iso.org/iso/home/about/example"
        (self.path / "src/lib.rs").write_bytes(self.contents["src/lib.rs"])
        self.archive()
        for source in (b"/home/user/project", b'"/Users/test/file"', rb"C:\Users\demo"):
            with self.subTest(source=source), self.assertRaisesRegex(ValueError, "local path"):
                self.archive([("private.txt", source)])

    def test_registry_first_release(self):
        self.data = None
        self.assertIn("No listing", r.registry_status(self.pkg, set(), self.fetch))
        with self.assertRaises(ValueError):
            r.registry_status(self.pkg, self.published, self.fetch)

    def test_registry_identity(self):
        self.assertIn("0.1.0", r.registry_status(self.pkg, self.published, self.fetch))
        with self.assertRaises(ValueError):
            r.registry_status(self.pkg, set(), self.fetch)
        self.owners["users"].append({"id": 1, "kind": "user", "login": "other"})
        with self.assertRaisesRegex(ValueError, "additional owners"):
            r.registry_status(self.pkg, self.published, self.fetch)
        self.owners["users"].clear()
        with self.assertRaisesRegex(ValueError, "maintainer"):
            r.registry_status(self.pkg, self.published, self.fetch)
        self.data["crate"]["repository"] = "https://example.org"
        with self.assertRaisesRegex(ValueError, "repository"):
            r.registry_status(self.pkg, self.published, self.fetch)

    def test_yanked_versions_are_taken(self):
        self.data["versions"].append({"num": "0.2.0", "yanked": True})
        with self.assertRaisesRegex(ValueError, "already exists"):
            r.registry_status(self.pkg, self.published, self.fetch)


if __name__ == "__main__":
    unittest.main()
