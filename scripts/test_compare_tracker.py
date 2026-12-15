# SPDX-License-Identifier: AGPL-3.0-only
"""Synthetic tests for the private tracker comparison. No live catalogue is needed."""

import csv
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from compare_tracker import SCHEMAS, compare, describe, capture
import json


class Compare(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.a, self.b = (Path(tmp.name) / tag for tag in ("before", "after"))
        for d in (self.a, self.b):
            d.mkdir()
            for name in SCHEMAS:
                self.write(d, name, [self.row(name)])

    def row(self, name="rulesets.csv", **changes):
        values = dict.fromkeys(SCHEMAS[name], "demo")
        values.update(
            id="001.01", version="2.03", severity="warning", message="Demo, line one\nand line two"
        )
        values.update(changes)
        return values

    def write(self, d, name, rows, columns=None):
        with (d / name).open("w", encoding="utf-8", newline="") as f:
            cols = columns or SCHEMAS[name]
            w = csv.writer(f)
            w.writerow(cols)
            w.writerows([[row[key] for key in cols] for row in rows])

    def review(self):
        return compare(self.a, self.b)["review"]

    def test_family_isolation_and_order(self):
        self.assertEqual(self.review(), [])
        n = "rulesets.csv"
        rows = [self.row(), self.row(xpath="/another")]
        self.write(self.a, n, rows)
        self.write(self.b, n, rows[::-1], SCHEMAS[n][::-1])
        self.assertEqual(self.review(), [])
        self.write(self.b, n, [rows[0]])
        self.assertEqual(self.review()[0]["kind"], "multiple_matches")

    def test_severity_and_message(self):
        self.write(self.b, "rulesets.csv", [self.row(severity="critical", message="changed")])
        (item,) = self.review()
        self.assertEqual(item["severity"], ["warning", "critical"])
        self.assertEqual(item["fields"], ["severity", "message"])
        self.assertEqual(item["id"], "001.01")

    def test_message_only(self):
        self.write(self.b, "rulesets.csv", [self.row(message="edited")])
        (item,) = self.review()
        self.assertEqual(item["fields"], ["message"])
        self.assertNotIn("severity", item)

    def test_multiversion(self):
        self.write(self.b, "rulesets.csv", [self.row(version="2.02")])
        self.assertEqual([r["kind"] for r in self.review()], ["added", "removed"])

    def test_duplicate_and_blank(self):
        self.write(self.b, "rulesets.csv", [self.row(), self.row()])
        self.assertEqual(self.review()[0]["kind"], "duplicate_rows")
        self.write(self.b, "rulesets.csv", [self.row(id="")])
        self.assertIn("incomplete_identity", [r["kind"] for r in self.review()])

    def test_unmodified_repeated_rows_are_visible(self):
        n = "rulesets.csv"
        for d in (self.a, self.b):
            self.write(d, n, [self.row(), self.row()])
        self.assertEqual(self.review(), [])
        self.assertEqual(compare(self.a, self.b)["repeated_keys"][0]["new_distinct"], 1)
        self.write(self.b, n, [self.row()])
        self.assertEqual(self.review()[0]["lost_rows"], 1)

    def test_published_header_spacing_and_special_versions(self):
        for name in SCHEMAS:
            rows = [self.row(name, version=v) for v in ("all", "N/A", "2.03")]
            self.write(self.a, name, rows)
            self.write(self.b, name, rows)
            p = self.b / name
            data = p.read_text(encoding="utf-8")
            data = data.replace(",sub rule type,guidance", ", sub rule type,guidance ")
            data = data.replace(",codelist\n", ",codelist \n")
            p.write_text(data, encoding="utf-8-sig")
        self.assertEqual(self.review(), [])
        self.assertNotEqual(
            compare(self.a, self.b)["before_sha256"], compare(self.a, self.b)["after_sha256"]
        )

    def test_codelist_id_collision(self):
        n = "codelists.csv"
        rows = [
            self.row(n, id="9.129.1", xpath=path)
            for path in ("/example/sector", "/example/transaction/aid-type")
        ]
        self.write(self.a, n, rows)
        self.write(self.b, n, rows[::-1])
        self.assertEqual(self.review(), [])
        self.write(self.b, n, [rows[0]])
        (item,) = self.review()
        self.assertEqual(item["kind"], "multiple_matches")
        self.assertEqual(item["lost_rows"], 1)

    def test_path_swap_and_tampered_receipt(self):
        n = "rulesets.csv"
        self.write(self.b, n, [self.row(xpath="/new")])
        (change,) = self.review()
        self.assertEqual(change["lost"][0]["row"]["xpath"], "demo")
        self.assertEqual(change["gained"][0]["row"]["xpath"], "/new")
        meta = describe(self.b, "1" * 40, "2026-01-01T00:00:00Z")
        (self.b / "receipt.json").write_text(json.dumps(meta))
        self.assertEqual(self.review(), [change])
        self.write(self.b, n, [self.row()])
        with self.assertRaises(ValueError):
            self.review()
        with self.assertRaises(ValueError):
            capture(self.a, "1" * 40)
        with self.assertRaises(ValueError):
            capture(self.b / "elsewhere", "main")

    def test_archive_tamper_and_raw_change_without_row_change(self):
        name = "application.csv"
        path = self.b / name
        path.write_bytes(path.read_bytes().replace(b"\r\n", b"\n"))
        diff = compare(self.a, self.b)
        self.assertEqual(diff["review"], [])
        self.assertEqual(diff["raw_changed"], [name])
        meta = describe(self.b, "1" * 40, "2026-01-01T00:00:00Z")
        receipt = self.b / "receipt.json"
        for bad in ({"rows": {}}, {"retrieved_utc": "unknown"}, {"archive_sha256": "0" * 64}):
            receipt.write_text(json.dumps(meta | bad))
            with self.assertRaises(ValueError):
                self.review()

    def test_headers_and_incomplete_inputs(self):
        name = "application.csv"
        self.write(self.b, name, [], ["id", "id"])
        with self.assertRaises(ValueError):
            self.review()
        self.write(self.b, name, [])
        with self.assertRaises(ValueError):
            self.review()
        (self.b / name).unlink()
        with self.assertRaises(ValueError):
            self.review()


if __name__ == "__main__":
    unittest.main()
