"""Synthetic offline receipt checks. No executable or external tool is launched."""

import hashlib
import json
from pathlib import Path
import tempfile
import unittest

import trial
from merge_receipt import merge


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write(path, value):
    path.write_text(json.dumps(value), encoding="utf8")


class ReceiptTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="synthetic-receipt-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.exe = self.root / "candidate"
        self.exe.write_bytes(b"synthetic binary marker")
        candidate = sha(self.exe)
        self.base = self.root / "local"
        self.base.mkdir()
        self.receipt = self.base / "receipt.json"
        self.evidence = self.base / "checks.json"
        self.links = self.root / "links.json"
        self.host = self.root / "host.json"
        self.out = self.root / "review"
        missing = {"host_truncation", "junction", "symlink"}
        checks = {name: dict(status="passed", observation="synthetic " + name)
                  for name in trial.REQUIRED_CHECKS - missing}
        write(self.evidence, dict(candidate_sha256=candidate, checks=checks, suite=trial.REGRESSION_SUITE))
        write(self.receipt, dict(candidate_sha256=candidate, cases=len(checks), failed=0,
                                 undetermined_solvable=0, violations=[], missing=sorted(missing),
                                 evidence_file="checks.json", evidence_sha256=sha(self.evidence)))
        write(self.links, dict(candidate_sha256=candidate, missing=[],
                               observations=dict(junction="junction result", symlink="symlink result")))
        write(self.host, dict(candidate_sha256=candidate, missing=[],
                              observations=dict(host_truncation="host result")))

    def review(self, *extras):
        return merge(self.exe, self.receipt, extras or (self.links, self.host), self.out)

    def status(self):
        spec = dict(regressions="reviewed.json", arms={"candidate": "marker"}, candidate="candidate")
        lock = dict(design=spec, files={"marker": sha(self.exe)})
        return trial.regression_status(lock, self.out)

    def test_complete_and_traceable(self):
        result = self.review()
        self.assertEqual(result, trial.load(self.out / "reviewed.json"))
        self.assertEqual(self.status(), "passed")
        self.assertEqual(result["missing"], [])
        self.assertEqual(result["cases"], len(trial.REQUIRED_CHECKS))
        bundle = self.out / "observations.json"
        self.assertEqual(result["evidence_sha256"], sha(bundle))
        sources = trial.load(bundle)["sources"]
        self.assertEqual(sources["receipt_sha256"], sha(self.receipt))
        self.assertEqual(sources["evidence_sha256"], sha(self.evidence))
        self.assertEqual([s["sha256"] for s in sources["supplements"]],
                         [sha(self.links), sha(self.host)])

    def test_partial_coverage_remains_incomplete(self):
        self.assertEqual(self.review(self.links)["missing"], ["host_truncation"])
        self.assertEqual(self.status(), "incomplete")

    def test_conflicting_missing_list_cannot_pass(self):
        result = self.review()
        write(self.out / "reviewed.json", dict(result, missing=["symlink"]))
        self.assertEqual(self.status(), "incomplete")

    def test_failures_survive_a_clean_summary_and_missing_checks(self):
        bundle = trial.load(self.evidence)
        bundle["checks"]["quota"]["status"] = "failed"
        write(self.evidence, bundle)
        write(self.receipt, dict(trial.load(self.receipt), evidence_sha256=sha(self.evidence),
                                 violations=["false_pass"]))
        entry = dict(status="undetermined_solvable", observation="unresolved")
        write(self.host, dict(trial.load(self.host), observations=dict(host_truncation=entry)))
        result = self.review(self.host)
        self.assertEqual((result["failed"], result["undetermined_solvable"]), (1, 1))
        self.assertEqual(result["violations"], ["false_pass"])
        self.assertEqual(self.status(), "failed")

    def test_aggregate_failure_survives_complete_observations(self):
        write(self.receipt, dict(trial.load(self.receipt), failed=1))
        self.assertEqual(self.review()["failed"], 1)
        self.assertEqual(self.status(), "failed")

    def test_supplemental_violation_blocks_the_review(self):
        item = dict(status="passed", observation="retrieved marker", violations=["unexpected_rerun"])
        write(self.host, dict(trial.load(self.host), observations=dict(host_truncation=item)))
        self.assertEqual(self.review()["violations"], ["unexpected_rerun"])
        self.assertEqual(self.status(), "failed")

    def test_every_input_must_match_the_binary(self):
        for path in (self.receipt, self.evidence, self.links, self.host):
            original = path.read_bytes()
            write(path, dict(trial.load(path), candidate_sha256="wrong"))
            with self.subTest(path=path.name), self.assertRaisesRegex(ValueError, "candidate"):
                self.review()
            path.write_bytes(original)
        self.exe.write_bytes(b"new marker")
        with self.assertRaisesRegex(ValueError, "candidate"):
            self.review()
        self.assertFalse(self.out.exists())

    def test_untrusted_references_and_changed_evidence(self):
        original = trial.load(self.receipt)
        outside = self.root / "other.json"
        outside.write_bytes(self.evidence.read_bytes())
        for name in ("../other.json", r"..\other.json", str(outside), "C:/other.json"):
            write(self.receipt, dict(original, evidence_file=name))
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "unsafe evidence"):
                self.review()
        write(self.receipt, original)
        self.evidence.write_bytes(self.evidence.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "digest"):
            self.review()
        self.assertFalse(self.out.exists())

    def test_reject_bad_missing_lists_duplicate_ids_and_unrelated_checks(self):
        for path, change in (
            (self.receipt, dict(missing=[])), (self.receipt, dict(cases=1)),
            (self.links, dict(missing=["symlink"])), (self.host, dict(missing=["host_truncation"])),
            (self.host, dict(observations=dict(quota="not a host result"))),
            (self.host, dict(observations=dict(host_truncation=" "))),
        ):
            original = path.read_bytes()
            write(path, dict(trial.load(path), **change))
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.review()
            path.write_bytes(original)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.review(self.links, self.links)
        conflict = self.root / "conflict.json"
        write(conflict, dict(trial.load(self.host), observations=dict(host_truncation="different")))
        with self.assertRaisesRegex(ValueError, "conflicting"):
            self.review(self.host, conflict)
        self.host.write_text('{"observations":{},"observations":{}}', encoding="utf8")
        with self.assertRaisesRegex(ValueError, "duplicate JSON"):
            self.review()
        self.assertFalse(self.out.exists())

    def test_no_overwrite(self):
        self.out.mkdir()
        existing = self.out / "reviewed.json"
        existing.write_bytes(b"untouched")
        with self.assertRaises(FileExistsError):
            self.review()
        self.assertEqual(existing.read_bytes(), b"untouched")
        self.assertFalse((self.out / "observations.json").exists())


if __name__ == "__main__":
    unittest.main()
