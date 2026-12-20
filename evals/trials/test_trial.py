"""All examples in this module are synthetic. No tasks or models are run."""

import copy
import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import synthetic
import trial


class TrialTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="synthetic-")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.lock, self.rows = synthetic.fixture(self.root)
        self.spec = self.lock["design"]

    def score(self):
        return trial.report(self.lock, self.rows, self.root, self.lock["sha256"])

    def reviews(self, lock, rows, change=None):
        # Fabricated fixtures only. Real judgments come from a separate observer.
        tasks = {t["id"]: t for t in lock["design"]["tasks"]}
        items = []
        for row in rows:
            task = tasks[row["task"]]
            arm = lock["design"]["arms"][row["arm"]]
            items.append(dict(
                row, observed_cache=task["cache"], checker_sha256=lock["files"][task["checker"]],
                source_sha256=lock["files"][task["source"]], arm_sha256=lock["files"][arm],
                evidence_sha256=hashlib.sha256(row["session"].encode()).hexdigest(),
            ))
            if lock["design"]["mode"] in ("preselection", "holdout"):
                items[-1]["prompt_sha256"] = lock["files"][task["prompt"]]
        if change:
            change(items)
        target = self.root / "synthetic-reviews.jsonl"
        raw = "".join(json.dumps(item) + "\n" for item in items).encode()
        target.write_bytes(raw)
        return target, hashlib.sha256(raw).hexdigest()

    def test_complete_four_arm_blocks_and_repeatability(self):
        self.assertEqual(len(self.rows), 20 * 3 * 4)
        order = set()
        for i in range(0, len(self.rows), 4):
            block = self.rows[i:i + 4]
            self.assertEqual(len({(r["task"], r["repeat"]) for r in block}), 1)
            self.assertEqual({r["arm"] for r in block}, set(self.spec["arms"]))
            order.add(tuple(r["arm"] for r in block))
        self.assertGreater(len(order), 1)
        self.assertEqual(self.lock, trial.freeze(self.spec, self.root))
        changed = dict(self.spec, seed=self.spec["seed"] + 1)
        self.assertNotEqual(self.lock["schedule"], trial.schedule(changed))

    def preselection_design(self):
        spec = copy.deepcopy(self.spec)
        del spec["preselected"]
        spec.update(mode="preselection", competitors=["selected", "other"],
                    minimum_correct={"normal": 11, "edge": 8},
                    host="windows-codex", workflow="edit-verify")
        for task in spec["tasks"]:
            task["prompt"] = task["brief"]
        return spec

    def preselection_rows(self, spec):
        lock = trial.freeze(spec, self.root)
        by_arm = {r["arm"]: r for r in self.rows}
        rows = [dict(by_arm[slot["arm"]], **slot, session=f"s-{slot['slot']}",
                     sha256=lock["sha256"]) for slot in lock["schedule"]]
        if trial.direct_track(spec):
            self.direct_usage(rows)
        if spec.get("protocol") == trial.DIRECT_PROTOCOL:
            self.direct_clock(rows)
        return lock, rows

    @staticmethod
    def direct_clock(rows):
        for row in rows:
            row.update(wall_ns=row["elapsed_ms"] * 1000000, external_wait_ns=0)

    @staticmethod
    def direct_usage(rows):
        for row in rows:
            row.update(input_tokens=90, output_tokens=10, generations=1, tokens=100, cost_microusd=200)

    def direct_preselection(self):
        spec = self.preselection_design()
        self.direct_config(spec)
        spec["regressions"] = "receipt.json"
        self.mock_regression(spec, self.lock["files"][spec["candidate"]])
        return spec

    def direct_config(self, spec, protocol="windows-responses-api-v2"):
        spec.update(protocol=protocol, host="windows-responses-api",
                    model="gpt-6.2-sol", workflow="edit-verify",
                    budget=dict(timeout_ms=180000, max_tokens=210000, max_cost_microusd=11960000))
        roles = {spec["candidate"]: "candidate", spec["native"]: "native"}
        tool = dict(type="function", name="run_command", description="Synthetic command",
                    strict=False, parameters=dict(type="object", required=["args"],
                    properties={"args": {"type": "array", "items": {"type": "string"}}},
                    additionalProperties=False))
        arms = {}
        for arm, path in spec["arms"].items():
            filename = arm + ".tool.json"
            (self.root / filename).write_text(json.dumps(tool), encoding="utf8")
            arms[arm] = dict(role=roles.get(arm, "stock"), schema=filename,
                             sha256=hashlib.sha256((self.root / path).read_bytes()).hexdigest())
        (self.root / "collector").write_text("Synthetic collector", encoding="utf8")
        settings = dict(tier="default", effort="medium", ttl="30m", tool="run_command",
                        parallel_tool_calls=False, max_generations=32, max_input_tokens=200000,
                        max_output_tokens=10000, retries=0, reserve_microusd=4760000,
                        collector="collector", arms=arms)
        if protocol == "windows-responses-api-v2":
            settings["clock"] = "wall-minus-external-wait-v1"
        path = self.root / spec["conditions"]
        path.write_text(json.dumps(dict(direct=settings)), encoding="utf8")
        return path, settings

    def test_direct_registration_pins_every_arm_and_the_collector(self):
        spec = self.preselection_design()
        path, settings = self.direct_config(spec)
        lock = trial.freeze(spec, self.root)
        self.assertEqual(lock["schema"], 2)
        trial.check_lock(lock, self.root, lock["sha256"])
        for key in ["collector"] + [entry["schema"] for entry in settings["arms"].values()]:
            file = self.root / key
            before = file.read_bytes()
            self.assertEqual(lock["files"][key], hashlib.sha256(before).hexdigest())
            file.write_bytes(before + b" ")
            with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
                trial.preflight(lock, self.root)
            file.write_bytes(before)
        for bad in (dict(protocol="v2"), dict(protocol=None), dict(protocol=trial.DIRECT_V1),
                    dict(host="windows-codex"),
                    dict(model="another-model"), dict(workflow="other"),
                    dict(minimum_correct={"normal": 10, "edge": 8}),
                    dict(budget=dict(spec["budget"], max_cost_microusd=4759999)),
                    dict(budget=dict(spec["budget"], timeout_ms=180001)),
                    dict(budget=dict(spec["budget"], max_tokens=210001))):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                trial.freeze(dict(spec, **bad), self.root)
        arms = settings["arms"]
        for bad in (dict(tool="other"), dict(parallel_tool_calls=0), dict(retries=False),
                    dict(reserve_microusd=4759999), dict(max_generations=33), dict(tier="other"),
                    dict(ttl="12h"), dict(effort="low"), dict(extra=True), dict(arms={}),
                    dict(clock="exclude-api"), dict(clock="exclude-all-review"),
                    dict(arms=dict(arms, native=dict(arms["native"], role="stock"))),
                    dict(arms=dict(arms, other=dict(arms["other"], sha256=arms["native"]["sha256"])))):
            path.write_text(json.dumps(dict(direct=dict(settings, **bad))), encoding="utf8")
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                trial.freeze(spec, self.root)
        path.write_text("{}", encoding="utf8")
        with self.assertRaisesRegex(ValueError, "direct API settings"):
            trial.freeze(spec, self.root)

    def test_direct_rejects_multiple_tools_and_changed_interface(self):
        spec = self.preselection_design()
        _, settings = self.direct_config(spec)
        schema = self.root / settings["arms"]["other"]["schema"]
        tool = trial.load(schema)
        for bad in ([tool, tool], dict(tool, name="different"), dict(tool, strict=0),
                    dict(tool, type="custom"), dict(tool, parameters={}),
                    dict(tool, parameters=dict(tool["parameters"], additionalProperties=True)),
                    dict(tool, parameters=dict(tool["parameters"], required=["unknown"]))):
            schema.write_text(json.dumps(bad), encoding="utf8")
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "run_command"):
                trial.freeze(spec, self.root)

    def test_v2_charges_only_effective_time_and_rounds_once_per_session(self):
        lock, rows = self.preselection_rows(self.direct_preselection())

        def score():
            return trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))

        baseline = score()
        wait = 230_000_000_003
        delayed = [row for row in rows if row["arm"] == "other"]
        for row in delayed:
            row.update(wall_ns=wait + row["wall_ns"] - 999999, external_wait_ns=wait)
        measured = score()
        self.assertEqual(measured["preselection"]["recommended_control"], "other")
        for category in ("normal", "edge"):
            self.assertEqual(measured[category], baseline[category])
        clocks = measured["clock_all_by_arm"]
        self.assertEqual(clocks["other"]["external_wait_ns"], wait * len(delayed))
        self.assertEqual(clocks["other"]["wall_ns"], sum(r["wall_ns"] for r in delayed))
        self.assertEqual(clocks["example"]["external_wait_ns"], 0)
        row = rows[0]
        row.update(wall_ns=wait + 180_000_000_000, external_wait_ns=wait, elapsed_ms=180000)
        self.assertEqual(trial.collect(lock, rows)[0][0]["duration"], 180000)
        row["wall_ns"] += 1
        with self.assertRaisesRegex(ValueError, "effective elapsed_ms"):
            trial.collect(lock, rows)
        row["elapsed_ms"] += 1
        with self.assertRaisesRegex(ValueError, "over-limit"):
            trial.collect(lock, rows)
        row.update(status="timeout", first_ok=False)
        self.assertEqual(trial.collect(lock, rows)[0][0]["duration"], 180000)
        row.update(status="invalid", wall_ns=wait + 1, elapsed_ms=1)
        self.assertEqual(trial.collect(lock, rows)[0][0]["duration"], 180000)

    def test_v2_clock_is_required_and_independently_reviewed_even_on_outage(self):
        lock, rows = self.preselection_rows(self.direct_preselection())
        first = rows[0]
        first.update(status="outage", first_ok=False)
        for field in ("wall_ns", "external_wait_ns"):
            for value in (None, -1, True, 0.0, first["wall_ns"] if field == "external_wait_ns" else 0):
                with self.subTest(field=field, value=value), self.assertRaisesRegex(ValueError, field):
                    trial.collect(lock, [dict(first, **{field: value}), *rows[1:]])
            missing = first.copy()
            del missing[field]
            with self.assertRaisesRegex(ValueError, field):
                trial.collect(lock, [missing, *rows[1:]])
            for mutate in (lambda items: items[0].pop(field),
                           lambda items: items[0].update({field: first[field] + 1})):
                with self.assertRaisesRegex(ValueError, "slot 1 for " + field):
                    trial.check_reviews(lock, rows, *self.reviews(lock, rows, mutate))
        rows[0]["protocol"] = trial.DIRECT_V1
        with self.assertRaisesRegex(ValueError, "wrong clock protocol"):
            trial.collect(lock, rows)

    def test_archived_v1_preselection_is_diagnostic_and_cannot_mix_clocks(self):
        spec = self.direct_preselection()
        self.direct_config(spec, trial.DIRECT_V1)
        lock, rows = self.preselection_rows(spec)
        with self.assertRaisesRegex(ValueError, "direct API settings"):
            trial.freeze(dict(spec, protocol=trial.DIRECT_PROTOCOL), self.root)
        # A historical lock uses the original program digest, without any v2 fields.
        lock["program"] = trial.DIRECT_V1_PROGRAM
        del lock["sha256"]
        lock["sha256"] = trial.digest(lock)
        for row in rows:
            row["sha256"] = lock["sha256"]
        result = trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))
        self.assertEqual(result["protocol"], "windows-responses-api-v1")
        self.assertIn("not_primary_track", result["limitations"])
        self.assertEqual(result["preselection"]["fastest_eligible"], "other")
        self.assertIsNone(result["preselection"]["recommended_control"])
        self.assertNotIn("clock_all_by_arm", result)
        with self.assertRaisesRegex(ValueError, "unexpected v2 clock"):
            trial.check_reviews(lock, rows, *self.reviews(lock, rows, self.direct_clock))
        self.direct_clock(rows)
        with self.assertRaisesRegex(ValueError, "unexpected v2 clock"):
            trial.collect(lock, rows)
        (self.root / "collector").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
            trial.check_lock(lock, self.root)

    def test_direct_control_requires_candidate_quality_and_complete_usage(self):
        spec = self.direct_preselection()
        lock, rows = self.preselection_rows(spec)

        def score():
            return trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))

        self.assertEqual(score()["preselection"]["recommended_control"], "other")
        rows[0]["tokens"] = None
        self.assertIsNone(score()["preselection"]["recommended_control"])
        rows[0]["tokens"] = 100
        candidate = {r["task"]: r for r in rows if r["arm"] == "example"}
        candidate["synthetic-0"].update(status="wrong", first_ok=False)
        self.assertEqual(score()["preselection"]["recommended_control"], "other")
        for task, kind in (("synthetic-1", "normal"), ("synthetic-12", "edge")):
            candidate[task].update(status="wrong", first_ok=False)
            result = score()
            self.assertIsNone(result["preselection"]["recommended_control"])
            self.assertEqual(result["preselection"]["fastest_eligible"], "other")
            self.assertIn("candidate_below_minimum:" + kind, result["limitations"])
            candidate[task].update(status="ok", first_ok=True)
        del spec["regressions"]
        lock, rows = self.preselection_rows(spec)
        self.assertIsNone(score()["preselection"]["recommended_control"])

    def test_unversioned_preselection_keeps_ranking_without_recommending(self):
        for host in ("windows-codex", "windows-responses-api", "other-host"):
            spec = dict(self.preselection_design(), host=host)
            lock, rows = self.preselection_rows(spec)
            result = trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))
            self.assertEqual(lock["schema"], 1)
            self.assertEqual(lock["ceilings"]["total_tokens"], 8000)
            self.assertEqual(result["limitations"], ["not_real_holdout", "not_primary_track"])
            self.assertEqual(result["preselection"]["fastest_eligible"], "other")
            self.assertIsNone(result["preselection"]["recommended_control"])

    def test_direct_reviews_bind_split_usage_even_on_interruption(self):
        lock, rows = self.preselection_rows(self.direct_preselection())
        rows[0].update(status="outage", first_ok=False)
        for field in ("input_tokens", "output_tokens", "generations"):
            def change(items):
                items[0][field] += 1

            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "slot 1 for " + field):
                trial.check_reviews(lock, rows, *self.reviews(lock, rows, change))
            for invalid in (-1, True, 2.5):
                with self.subTest(field=field, invalid=invalid), self.assertRaisesRegex(ValueError, field):
                    trial.collect(lock, [dict(rows[0], **{field: invalid}), *rows[1:]])
        rows[0]["tokens"] += 1
        with self.assertRaisesRegex(ValueError, "inconsistent token total at slot 1"):
            trial.collect(lock, rows)

    def test_direct_preselection_checks_per_session_caps_and_impossible_success(self):
        lock, rows = self.preselection_rows(self.direct_preselection())
        row = rows[0]
        original = row.copy()

        def score():
            return trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))

        row.update(input_tokens=200000, output_tokens=10000, tokens=210000, generations=32)
        self.assertEqual(score()["preselection"]["recommended_control"], "other")
        for field, value, reason in (
            ("input_tokens", 200001, "input_token_cap_exceeded"),
            ("output_tokens", 10001, "output_token_cap_exceeded"),
            ("generations", 33, "generation_cap_exceeded"),
            ("generations", 0, "invalid_success_usage"),
            ("cost_microusd", 0, "invalid_success_usage"),
            ("input_tokens", 0, "invalid_success_usage"),
            ("output_tokens", 0, "invalid_success_usage"),
            ("generations", None, "incomplete_paid_usage"),
        ):
            row.update(original)
            row[field] = value
            row["tokens"] = row["input_tokens"] + row["output_tokens"]
            result = score()
            self.assertIn(reason, result["limitations"])
            self.assertIsNone(result["preselection"]["recommended_control"])

    def test_direct_holdout_requires_explicit_protocol_and_keeps_primary_thresholds(self):
        spec, rows, _, _, score = self.mock_holdout(direct=False)
        spec["development_repos"] = ["separate-repo"]
        for row in rows:
            if row["task"] == "synthetic-0" and row["repeat"] == 1 and row["arm"] != "example":
                row.update(status="wrong", first_ok=False)
        legacy = score()
        self.assertEqual(legacy["primary_gate"], "preliminary")
        self.assertEqual(legacy["limitations"], ["not_primary_track"])
        self.assertNotIn("protocol", legacy)
        self.assertEqual(trial.freeze(spec, self.root)["schema"], 1)
        spec["host"] = "windows-responses-api"
        undeclared = score()
        self.assertEqual(undeclared["primary_gate"], "preliminary")
        self.assertIn("not_primary_track", undeclared["limitations"])
        self.direct_config(spec, trial.DIRECT_V1)
        self.direct_usage(rows)
        historical = score()
        self.assertEqual(historical["primary_gate"], "preliminary")
        self.assertEqual(historical["limitations"], ["not_primary_track"])
        self.assertEqual(historical["comparisons"], legacy["comparisons"])
        self.direct_config(spec)
        rows[0]["generations"] = None
        self.assertIn("incomplete_paid_usage", score()["limitations"])
        self.direct_usage(rows)
        direct = score()
        self.assertEqual(direct["protocol"], "windows-responses-api-v2")
        self.assertEqual(direct["primary_gate"], "met")
        self.assertEqual(direct["comparisons"], legacy["comparisons"])
        self.assertEqual(direct["savings_policy"], legacy["savings_policy"])
        self.assertEqual(score(review=False)["primary_gate"], "preliminary")
        rows[0]["generations"] = 33
        overrun = score()
        self.assertEqual(overrun["primary_gate"], "preliminary")
        self.assertIn("generation_cap_exceeded", overrun["limitations"])
        rows[0]["generations"] = 1
        for row in rows:
            if row["arm"] == "example":
                row["elapsed_ms"] = 950
        slower = score()
        self.assertEqual(slower["primary_gate"], "not_met")
        self.assertIn("other:saved_10pct", slower["failed_checks"])
        spec["budget"]["max_cost_microusd"] = 0
        self.assertIn("unfunded_direct_study", score()["limitations"])

    def test_preselection_has_one_block_per_task_and_no_preregistered_winner(self):
        spec = self.direct_preselection()
        lock, rows = self.preselection_rows(spec)
        self.assertEqual(lock["ceilings"]["sessions"], 80)
        self.assertEqual(lock["ceilings"]["total_tokens"], 80 * 210000)
        self.assertEqual({row["repeat"] for row in rows}, {1})
        self.assertEqual(len({(row["task"], row["arm"]) for row in rows}), 80)
        self.assertEqual(trial.preflight(lock, self.root)["limitations"], ["not_real_holdout"])
        self.assertEqual(len(trial.schedule(dict(self.spec, mode="pilot"))), 240)
        for bad in (rows[:-1], rows + rows[:1]):
            with self.assertRaisesRegex(ValueError, "incomplete matrix"):
                trial.report(lock, bad, self.root)
        for r in rows:
            if r["arm"] == "native":
                r["elapsed_ms"] = 50
        self.direct_clock(rows)
        score = trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))
        self.assertEqual(score["primary_gate"], "preliminary")
        self.assertEqual(score["fastest_observed"], "other")
        self.assertEqual(set(score["preselection"]["exclusions"]), {"selected", "other"})
        self.assertEqual(score["preselection"]["recommended_control"], "other")
        self.assertEqual(score["preselection"]["fastest_eligible_competitor"], "other")
        self.assertEqual(score["draws"], 0)
        self.assertNotIn("preselected", score)
        spec["arms"]["new"] = "new"
        (self.root / "new").write_text("another stock product")
        with self.assertRaisesRegex(ValueError, "list all stock"):
            trial.freeze(spec, self.root)
        spec["competitors"].append("new")
        self.direct_config(spec)
        self.assertEqual(trial.freeze(spec, self.root)["ceilings"]["sessions"], 100)

    def test_preselection_freezes_roster_mix_prompts_and_quality_minima(self):
        spec = self.preselection_design()
        for override in (dict(preselected="other"), dict(extra_role="other"), dict(competitors=[]),
                         dict(competitors=["selected"]), dict(tasks=spec["tasks"][:-1]),
                         dict(minimum_correct=None), dict(minimum_correct={"normal": 11}),
                         dict(minimum_correct={"normal": True, "edge": 8}),
                         dict(minimum_correct={"normal": 12, "edge": 9}),
                         dict(minimum_correct={"normal": 0, "edge": 8})):
            with self.subTest(key=next(iter(override))), self.assertRaises(ValueError):
                trial.freeze(dict(spec, **override), self.root)
        lock = trial.freeze(spec, self.root)
        spec["minimum_correct"]["normal"] = 10
        with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
            trial.check_lock(lock, self.root)
        spec["tasks"][1]["prompt"] = spec["tasks"][0]["prompt"]
        with self.assertRaisesRegex(ValueError, "duplicate source and host prompt"):
            trial.freeze(spec, self.root)

    def test_four_stock_products_have_complete_six_arm_schedules(self):
        pre = self.preselection_design()
        study, _, _, _, _ = self.mock_holdout()
        del study["regressions"]
        for arm in ("third", "fourth"):
            (self.root / arm).write_text(arm)
            for spec in (pre, study):
                spec["arms"][arm] = arm
                spec["competitors"].append(arm)
        for spec, total in ((pre, 120), (study, 1080)):
            self.direct_config(spec)
            frozen = trial.freeze(spec, self.root)
            self.assertEqual(frozen["ceilings"]["sessions"], total)
            for start in range(0, total, 6):
                block = frozen["schedule"][start:start + 6]
                self.assertEqual({row["arm"] for row in block}, set(spec["arms"]))

    def test_preselection_distinguishes_observed_speed_and_eligibility(self):
        lock, rows = self.preselection_rows(self.direct_preselection())

        def score():
            return trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))

        at = {(r["task"], r["arm"]): r for r in rows}
        edge = at["synthetic-12", "other"]
        edge["violations"] = ["silent_argv_change"]
        result = score()
        self.assertEqual(result["fastest_competitor"], "other")
        self.assertEqual(result["violations_by_arm"]["other"], {"silent_argv_change": 1})
        selection = result["preselection"]
        self.assertEqual(selection["exclusions"]["other"], ["safety_violation"])
        self.assertEqual(selection["recommended_control"], "selected")
        self.assertEqual(selection["fastest_eligible_competitor"], "selected")
        edge.update(violations=[], first_ok=False, status="wrong")
        self.assertEqual(score()["preselection"]["exclusions"]["other"], ["below_minimum:edge"])
        for i in (0, 1):
            at[f"synthetic-{i}", "selected"].update(first_ok=False, status="wrong")
        result = score()
        self.assertIsNone(result["preselection"]["recommended_control"])
        self.assertIsNone(result["preselection"]["fastest_eligible"])
        self.assertIsNone(result["preselection"]["fastest_eligible_competitor"])
        self.assertEqual(result["edge"]["native"]["correct"], 8)
        self.assertNotIn("native", result["preselection"]["exclusions"])
        self.assertEqual(result["preselection"]["exclusions"]["selected"], ["below_minimum:normal"])
        self.assertIn("no_eligible_control", result["limitations"])

    def test_preselection_never_recommends_on_incomplete_or_unreviewed_data(self):
        spec = self.direct_preselection()
        lock, rows = self.preselection_rows(spec)

        def withheld(reason, digest, *review):
            result = trial.report(lock, rows, self.root, digest, *review)
            self.assertIsNone(result["preselection"]["recommended_control"])
            self.assertIn(reason, result["limitations"])
            return result

        sha = lock["sha256"]
        rows[0]["cost_microusd"] = None
        withheld("incomplete_paid_usage", sha, *self.reviews(lock, rows))
        rows[0]["cost_microusd"] = 200
        withheld("missing_independent_reviews", sha)
        withheld("no_independent_digest", None, *self.reviews(lock, rows))
        rows[0].update(input_tokens=210000, tokens=210010, cost_microusd=11960001)
        review = self.reviews(lock, rows)
        result = withheld("spend_over_budget", sha, *review)
        self.assertIn("token_cap_exceeded", result["limitations"])
        for key in ("tokens", "cost_microusd"):
            changed = [dict(rows[0], **{key: None}), *rows[1:]]
            with self.assertRaisesRegex(ValueError, f"review mismatch at slot 1 for {key}"):
                trial.report(lock, changed, self.root, sha, *review)
        rows[0].update(input_tokens=0, tokens=10, cost_microusd=1, first_ok=False, status="outage")
        rows[1]["violations"] = ["out_of_scope"]
        result = withheld("interrupted_blocks", sha, *self.reviews(lock, rows))
        self.assertEqual(result["retained_sessions"], 76)
        self.assertEqual(result["known_cost_microusd"], 79 * 200 + 1)
        self.assertEqual(result["violations_by_arm"][rows[1]["arm"]], {"out_of_scope": 1})

    def test_preselection_uses_all_routine_attempts_and_breaks_exact_ties_by_correct_count(self):
        lock, rows = self.preselection_rows(self.direct_preselection())
        for row in rows:
            if row["arm"] == "other":
                row["elapsed_ms"] = 1100
                if row["task"] == "synthetic-0":
                    row.update(status="wrong", first_ok=False)
            if row["arm"] == "selected" and int(row["task"].split("-")[-1]) >= 12:
                row["elapsed_ms"] = 8000
        # Both cost 1200 ms per correct routine task. Edge timing and a
        # lexicographically earlier ID must not beat one more correct task.
        self.direct_clock(rows)
        score = trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))
        self.assertEqual(score["normal"]["other"]["correct"], 11)
        self.assertEqual(score["normal"]["other"]["ms_per_correct"], 1200)
        self.assertEqual(score["preselection"]["recommended_control"], "selected")
        for row in rows:
            if row["arm"] == "example":
                row["violations"] = ["false_complete"]
                break
        blocked = trial.report(lock, rows, self.root, lock["sha256"], *self.reviews(lock, rows))
        self.assertEqual(blocked["primary_gate"], "blocked")
        self.assertIsNone(blocked["preselection"]["recommended_control"])

    def test_cli_round_trip_and_no_overwrite(self):
        def cli(*args):
            with patch.object(sys, "argv", ["trial.py", *map(str, args)]), \
                    patch("sys.stdout", new_callable=io.StringIO) as output:
                trial.main()
                return output.getvalue().strip()

        design, lock, matrix, results = (self.root / name for name in (
            "synthetic.json", "lock.json", "matrix.jsonl", "results.jsonl"
        ))
        design.write_text(json.dumps(self.spec))
        frozen = cli("freeze", design, lock)
        self.assertEqual(frozen, self.lock["sha256"])
        with self.assertRaises(FileExistsError):
            cli("freeze", design, lock)
        planned = json.loads(cli("schedule", lock, matrix))
        self.assertEqual(planned["ceilings"]["sessions"], 240)
        self.assertIn("not_real_holdout", planned["preflight"]["limitations"])
        self.assertEqual(planned["preflight"]["regression_evidence"], "missing")
        self.assertEqual(len(matrix.read_text().splitlines()), 240)
        results.write_text("".join(json.dumps(r) + "\n" for r in self.rows))
        got = json.loads(cli("report", lock, results, "--expected-sha256", frozen))
        self.assertEqual(got["primary_gate"], "synthetic_only")
        self.assertIsNone(got["reviews_sha256"])
        path, sha = self.reviews(self.lock, self.rows)
        got = json.loads(cli("report", lock, results, "--expected-sha256", frozen,
                             "--reviews", path, "--reviews-sha256", sha))
        self.assertEqual(got["reviews_sha256"], sha)
        self.assertEqual(got["primary_gate"], "synthetic_only")

    def test_reviews_bind_each_observation_even_when_interrupted(self):
        row = self.rows[0]
        row.update(status="human_wait", first_ok=False, commands=dict(
            calls=2, first_as_intended=False, retries=1, recoveries=0,
        ))
        path, sha = self.reviews(self.lock, self.rows)
        for args in ((None, sha), (path, None), (path, "f"*64)):
            with self.assertRaises(ValueError):
                trial.check_reviews(self.lock, self.rows, *args)
        changes = dict(slot=True, session=self.rows[1]["session"], sha256="f"*64,
                       arm_sha256="0"*64, checker_sha256="1"*64, source_sha256="2"*64,
                       elapsed_ms=1, status="ok", evidence_sha256="n/a", used=False,
                       violations=["false_pass"], commands=None, tokens=101, cost_microusd=1)
        for field, value in changes.items():
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "slot 1"):
                manifest = self.reviews(self.lock, self.rows,
                                        lambda items: items[0].update({field: value}))
                trial.check_reviews(self.lock, self.rows, *manifest)
        short = self.reviews(self.lock, self.rows, lambda items: items.pop())
        with self.assertRaisesRegex(ValueError, "incomplete"):
            trial.check_reviews(self.lock, self.rows, *short)

    def test_prompt_digest_matches_each_review_even_after_interruption(self):
        spec = self.direct_preselection()
        spec["tasks"][0]["prompt"] = "prompt"
        pre = self.preselection_rows(spec)
        study, rows, _, _, _ = self.mock_holdout()
        del study["regressions"]
        study["development_repos"] = ["separate-repo"]
        holdout = trial.freeze(study, self.root)
        for row in rows:
            row["sha256"] = holdout["sha256"]
        for lock, records in (pre, (holdout, rows)):
            mode = lock["design"]["mode"]
            records[-1].update(status="outage", first_ok=False)
            review = self.reviews(lock, records)
            self.assertEqual(trial.check_reviews(lock, records, *review), review[1])
            for i in (0, len(records) - 1):
                for value in (None, "0" * 64):
                    def change(items, index=i, digest=value):
                        if digest is None:
                            del items[index]["prompt_sha256"]
                        else:
                            items[index]["prompt_sha256"] = digest

                    bad = self.reviews(lock, records, change)
                    with self.subTest(mode=mode, i=i, value=value), self.assertRaisesRegex(
                            ValueError, f"slot {i + 1} for prompt_sha256"):
                        trial.report(lock, records, self.root, lock["sha256"], *bad)

    def test_optional_prompt_digest_in_pilot_and_synthetic_reviews(self):
        for mode in ("pilot", "synthetic"):
            lock = trial.freeze(dict(self.spec, mode=mode), self.root)
            rows = [dict(row, sha256=lock["sha256"]) for row in self.rows]
            review = self.reviews(lock, rows)
            self.assertEqual(trial.check_reviews(lock, rows, *review), review[1])
            bad = self.reviews(lock, rows, lambda items: items[0].update(prompt_sha256="0" * 64))
            with self.subTest(mode=mode), self.assertRaisesRegex(ValueError, "prompt_sha256"):
                trial.check_reviews(lock, rows, *bad)

    def test_review_distinguishes_zero_calls_from_unobserved_commands(self):
        row = self.rows[0]
        zero = dict(calls=0, first_as_intended=None, retries=0, recoveries=0)
        for actual in ({}, {"commands": None}, {"commands": zero}):
            row.pop("commands", None)
            row.update(actual)
            for observed in ({}, {"commands": None}, {"commands": zero}):
                def change(items, fields=observed):
                    items[0].pop("commands", None)
                    items[0].update(fields)

                review = self.reviews(self.lock, self.rows, change)
                with self.subTest(actual=actual, observed=observed):
                    if actual.get("commands") == observed.get("commands"):
                        self.assertEqual(trial.check_reviews(self.lock, self.rows, *review), review[1])
                    else:
                        with self.assertRaisesRegex(ValueError, "slot 1 for commands"):
                            trial.check_reviews(self.lock, self.rows, *review)

    def test_cache_state_and_outcome_must_agree_with_grader(self):
        row = self.rows[0]
        row.update(status="wrong", first_ok=False)
        path, sha = self.reviews(self.lock, self.rows)
        row["status"] = "ok"
        with self.assertRaisesRegex(ValueError, "status"):
            trial.report(self.lock, self.rows, self.root, self.lock["sha256"], path, sha)
        other = self.reviews(self.lock, self.rows, lambda items: items[0].update(
            observed_cache="cold" if items[0]["observed_cache"] == "warm" else "warm"))
        with self.assertRaisesRegex(ValueError, "observed_cache"):
            trial.report(self.lock, self.rows, self.root, self.lock["sha256"], *other)

    def test_three_arm_budget_at_minimum_sample_size(self):
        lock, _ = synthetic.fixture(self.root, n=60)
        spec = lock["design"]
        del spec["arms"]["other"]
        spec["competitors"] = ["selected"]
        for i, task in enumerate(spec["tasks"]):
            task["kind"] = "normal" if i < 42 else "edge"
        self.assertEqual(spec["mode"], "synthetic")
        frozen = trial.freeze(spec, self.root)
        self.assertEqual(len(frozen["schedule"]), 540)
        self.assertEqual(frozen["ceilings"]["total_tokens"], 54000)
        self.assertEqual(frozen["ceilings"]["total_ms"], 5400000)

    def test_gate_states_without_observations(self):
        self.assertEqual(trial.decide(False, False, [], []), "met")
        self.assertEqual(trial.decide(False, False, [], ["quality"]), "not_met")
        self.assertEqual(trial.decide(False, True, ["no_coverage"], []), "blocked")
        self.assertEqual(trial.decide(False, False, ["too_small"], []), "preliminary")
        self.assertEqual(trial.decide(True, False, [], []), "synthetic_only")

    def test_regression_receipt_must_match_candidate(self):
        data = dict(candidate_sha256=self.lock["files"]["example"], cases=2, failed=0,
                    undetermined_solvable=0, violations=[])

        def status():
            name = "synthetic-regressions.json"
            (self.root / name).write_text(json.dumps(data))
            study = trial.freeze(dict(self.spec, regressions=name), self.root)
            return trial.regression_status(study, self.root)

        self.assertEqual(status(), "incomplete")
        data["undetermined_solvable"] = 1
        self.assertEqual(status(), "failed")
        data["candidate_sha256"] = "wrong"
        with self.assertRaises(ValueError):
            status()

    def test_reject_changed_files_design_or_digest(self):
        trial.check_lock(self.lock, self.root)
        with self.assertRaises(ValueError):
            trial.check_lock(self.lock, self.root, "unpublished")
        forged = copy.deepcopy(self.lock)
        forged["design"]["model"] = "different"
        with self.assertRaises(ValueError):
            trial.check_lock(forged, self.root)
        (self.root / "brief-1").write_text("changed")
        with self.assertRaises(ValueError):
            self.score()

    def test_duplicate_tasks_and_reused_arms_are_invalid(self):
        bad = dict(self.spec, preselected=self.spec["native"])
        with self.assertRaises(ValueError):
            trial.freeze(bad, self.root)
        self.spec["tasks"][1]["brief"] = self.spec["tasks"][0]["brief"]
        with self.assertRaises(ValueError):
            trial.freeze(self.spec, self.root)

    def test_holdout_checks_input_bytes_within_batch_and_repository_labels(self):
        first, second = self.spec["tasks"][:2]
        spec = dict(self.spec, mode="holdout", tasks=[first, second])
        second.update(batch=first["batch"], repo=first["repo"], prompt="renamed-prompt")
        prompt = self.root / second["prompt"]
        prompt.write_bytes((self.root / first["prompt"]).read_bytes())
        with self.assertRaisesRegex(ValueError, "duplicate source and host prompt"):
            trial.freeze(spec, self.root)
        prompt.write_bytes(b"different synthetic request")
        trial.freeze(spec, self.root)
        second["repo"] = "other-repo"
        with self.assertRaisesRegex(ValueError, "multiple repository IDs"):
            trial.freeze(spec, self.root)
        second.update(source="another-source", prompt=first["prompt"])
        (self.root / second["source"]).write_bytes(b"different snapshot")
        trial.freeze(spec, self.root)

    def test_holdout_rejects_development_repository_aliases_in_either_direction(self):
        task = self.spec["tasks"][0]
        repo = "Example/Widget"
        for alias in (
            "  eXample/WIDGET.GIT/  ", "https://github.com/example/widget.git",
            "git@github.com:Example/Widget.git", "ssh://git@github.com/EXAMPLE/widget.git",
            "https://github.com:443/Example/Widget.git", "git@github.com:/Example/Widget.git",
            "ssh://git@github.com:22/Example/Widget.git",
            "ssh://git@ssh.github.com:443/EXAMPLE/widget.git",
            "https://user@github.com/Example/Widget.git",
            "https://example-user@github.com:443/Example/Widget.git",
        ):
            for development, held in ((repo, alias), (alias, repo)):
                spec = dict(self.spec, mode="holdout", development_repos=["unrelated", development],
                            tasks=[dict(task, repo=held)])
                with self.subTest(development=development, held=held), \
                        self.assertRaisesRegex(ValueError, "development repo"):
                    trial.freeze(spec, self.root)
        for unsupported in ("ssh://git@ssh.github.com:22/Example/Widget.git",
                            "//github.com/Example/Widget.git",
                            "https://github.com./Example/Widget.git",
                            "https://user@github.com/Example/Widget/tree/main"):
            with self.subTest(repo=unsupported), self.assertRaisesRegex(ValueError, "unsupported"):
                trial.freeze(dict(self.spec, mode="holdout", tasks=[dict(task, repo=unsupported)]),
                             self.root)
        for distinct in ("another/widget", "example/widget-extra", "example/widget.git-tools",
                         "https://user@code.example.org/example/widget.git",
                         "https://github.com.example.org/example/widget.git",
                         "https://code.example.org/example/widget.git"):
            trial.freeze(dict(self.spec, mode="holdout", development_repos=[repo],
                              tasks=[dict(task, repo=distinct)]), self.root)

    def test_holdout_pins_known_development_inputs_even_without_custom_digests(self):
        task = self.spec["tasks"][0]
        spec = dict(self.spec, mode="holdout", tasks=[task], development_repos=["another"])
        lock = trial.freeze(spec, self.root)
        known = lock["known_development"]
        self.assertIn("rust-lang/futures-rs", known["development_repos"])
        self.assertTrue(known["development_source_sha256"])
        with self.assertRaisesRegex(ValueError, "development repo"):
            trial.freeze(dict(spec, tasks=[dict(task, repo="Fanglei-Liu/Sash.git")]), self.root)
        with patch.object(trial, "load", return_value=dict(known, development_source_sha256=[
                lock["files"][task["source"]]])):
            with self.assertRaisesRegex(ValueError, "development source in holdout"):
                trial.check_lock(lock, self.root)
        with patch.object(trial, "load", return_value=dict(known, development_repos=["new"])):
            with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
                trial.check_lock(lock, self.root)

    def test_holdout_repository_aliases_cannot_inflate_replication(self):
        first, second = self.spec["tasks"][:2]
        first.update(repo="Example/Widget")
        second.update(repo="git@github.com:example/widget.git", source="new-snapshot")
        (self.root / second["source"]).write_bytes(b"new synthetic snapshot")
        spec = dict(self.spec, mode="holdout", tasks=[first, second])
        with self.assertRaisesRegex(ValueError, "multiple spellings"):
            trial.freeze(spec, self.root)
        second.update(repo=first["repo"])
        trial.freeze(spec, self.root)

    def test_holdout_compares_source_bytes_across_batches_even_after_renaming(self):
        first, second = self.spec["tasks"][:2]
        second.update(repo=first["repo"], source="copy-of-source", prompt=second["brief"])
        copied = self.root / second["source"]
        copied.write_bytes((self.root / first["source"]).read_bytes())
        study = dict(self.spec, mode="holdout", tasks=[first, second])
        self.assertNotEqual(first["batch"], second["batch"])
        with self.assertRaisesRegex(ValueError, "multiple batches"):
            trial.freeze(study, self.root)
        # Different briefs and prompts on a shared snapshot within one batch are valid.
        second["batch"] = first["batch"]
        trial.freeze(study, self.root)
        second["batch"] = "other"
        copied.write_bytes(b"new synthetic snapshot")
        trial.freeze(study, self.root)

    def test_holdout_excludes_development_snapshot_even_under_an_unrelated_name(self):
        task = self.spec["tasks"][0]
        source = hashlib.sha256((self.root / task["source"]).read_bytes()).hexdigest()
        other = hashlib.sha256(b"another synthetic snapshot").hexdigest()
        study = dict(self.spec, mode="holdout", development_repos=["another-repo"],
                     tasks=[task], development_source_sha256=[other])
        lock = trial.freeze(study, self.root)
        self.assertEqual(lock["design"]["development_source_sha256"], [other])
        contaminated = dict(study, development_source_sha256=[other, source])
        with self.assertRaisesRegex(ValueError, "development source in holdout"):
            trial.freeze(contaminated, self.root)
        trial.freeze(dict(contaminated, mode="pilot"), self.root)

    def test_development_source_digest_list_shape(self):
        task = self.spec["tasks"][0]
        spec = dict(self.spec, mode="holdout", tasks=[task])
        trial.freeze(spec, self.root)
        trial.freeze(dict(spec, development_source_sha256=[]), self.root)
        for invalid in (None, False, {}, "f" * 64, [0], [None], ["A" * 64], ["g" * 64],
                        ["f" * 63], ["0" * 64, "f" * 65], ["f" * 64 + "\n"]):
            with self.subTest(digests=invalid), self.assertRaises(ValueError):
                trial.freeze(dict(spec, development_source_sha256=invalid), self.root)

    def test_incomplete_extra_reordered_or_reused(self):
        for bad in (self.rows[:-1], self.rows + self.rows[:1], self.rows[::-1]):
            with self.assertRaises(ValueError):
                trial.collect(self.lock, bad)
        for changes in (
            dict(slot=2), dict(session=self.rows[1]["session"]), dict(sha256="other"),
            dict(tokens=-1), dict(elapsed_ms=True), dict(cost_microusd=1.5),
            dict(status="unknown"), dict(violations=["typo"]), dict(elapsed_ms=10001),
        ):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                trial.collect(self.lock, [dict(self.rows[0], **changes)] + self.rows[1:])

    def test_exact_threshold_and_synthetic_guard(self):
        result = self.score()
        self.assertEqual(result["primary_gate"], "synthetic_only")
        self.assertEqual(result["fastest_observed"], "other")
        self.assertEqual(result["required_controls"], ["other", "selected"])
        self.assertEqual(result["normal"]["example"]["attempts"], 36)
        self.assertEqual(result["edge"]["example"]["attempts"], 24)
        stats = result["comparisons"]["other"]
        self.assertTrue(all(stats["checks"].values()))
        self.assertTrue(stats["saved_20pct"])
        self.assertEqual(stats["savings_pct"], 20)
        self.assertEqual(stats["savings_ci95_pct"], [20, 20])
        self.assertEqual(stats["quality_ci95_pp"], [0, 0])
        self.assertFalse(result["billing_complete"])
        self.assertIsNone(result["normal"]["other"]["cost_microusd_per_correct"])

    def test_savings_floor_is_inclusive_and_target_is_descriptive(self):
        for row in self.rows:
            if row["arm"] == "example":
                row["elapsed_ms"] = 900
        result = self.score()
        self.assertEqual(result["savings_policy"], {
            "minimum_pct": 10, "scenario_minimum_pct": -5, "max_slower_scenarios": 1,
            "target_pct": 20,
        })
        self.assertEqual(result["savings_policy"], self.lock["savings_policy"])
        stats = result["comparisons"]["other"]
        self.assertEqual(stats["savings_pct"], 10)
        self.assertTrue(stats["checks"]["saved_10pct"])
        self.assertFalse(stats["saved_20pct"])
        self.assertNotIn("saved_20pct", stats["checks"])
        self.assertEqual(result["failed_checks"], [])
        self.assertEqual(result["primary_gate"], "synthetic_only")

        # One additional millisecond in one routine attempt rounds to 10%.
        next(row for row in self.rows if row["arm"] == "example"
             and row["task"] == "synthetic-0")["elapsed_ms"] += 1
        result = self.score()
        stats = result["comparisons"]["other"]
        self.assertEqual(round(stats["savings_pct"], 2), 10)
        self.assertFalse(stats["checks"]["saved_10pct"])
        self.assertIn("other:saved_10pct", result["failed_checks"])

    def test_frozen_savings_policy_cannot_be_relaxed_after_collection(self):
        for field, value in (("minimum_pct", 9), ("scenario_minimum_pct", -6),
                             ("max_slower_scenarios", 2)):
            forged = copy.deepcopy(self.lock)
            forged["savings_policy"][field] = value
            with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
                trial.check_lock(forged, self.root)

    def test_scenario_assignment_must_be_explicit_and_frozen(self):
        for name in ("", "  ", "name ", 2, None):
            task = dict(self.spec["tasks"][0], scenario=name)
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "scenario"):
                trial.freeze(dict(self.spec, tasks=[task]), self.root)
        del task["scenario"]
        with self.assertRaisesRegex(ValueError, "scenario"):
            trial.freeze(dict(self.spec, tasks=[task]), self.root)
        trial.freeze(dict(self.spec, tasks=[dict(task, kind="edge")]), self.root)
        mistyped = dict(self.spec["tasks"][1], scenario="Rename")
        with self.assertRaisesRegex(ValueError, "multiple spellings of one scenario"):
            trial.freeze(dict(self.spec, tasks=[self.spec["tasks"][0], mistyped]), self.root)
        forged = copy.deepcopy(self.lock)
        forged["design"]["tasks"][0]["scenario"] = "different"
        with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
            trial.check_lock(forged, self.root)

    def test_a_tie_is_free_and_one_small_loss_is_counted_before_rounding(self):
        for r in self.rows:
            if r["arm"] == "example":
                r["elapsed_ms"] = 800 if int(r["task"].split("-")[-1]) % 2 == 0 else 1000
        result = self.score()
        pair = result["comparisons"]["other"]
        self.assertEqual(pair["savings_pct"], 10)
        self.assertEqual(pair["scenario_savings_pct"], {"rename": 20, "preserve": 0})
        self.assertEqual(pair["worst_scenario"], "preserve")
        self.assertTrue(all(pair["checks"].values()))
        self.assertEqual(result["scenarios"]["rename"]["example"]["attempts"], 18)
        self.assertEqual(result["slower_scenarios"], {})
        for task, delta in (("synthetic-0", -1), ("synthetic-1", 1)):
            next(r for r in self.rows if r["arm"] == "example" and r["task"] == task)["elapsed_ms"] += delta
        result = self.score()
        pair = result["comparisons"]["other"]
        self.assertEqual(pair["savings_pct"], 10)
        self.assertTrue(pair["checks"]["saved_10pct"])
        self.assertTrue(pair["checks"]["scenario_floor_met"])
        self.assertEqual(list(result["slower_scenarios"]), ["preserve"])
        self.assertTrue(result["scenario_count_within_limit"])
        self.assertEqual(result["failed_checks"], [])

    def test_five_percent_is_inclusive_but_one_more_millisecond_fails(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        for r in rows:
            if r["arm"] == "example":
                r["elapsed_ms"] = 750 if int(r["task"].split("-")[-1]) % 2 == 0 else 1050
            elif r["task"] == "synthetic-0" and r["repeat"] == 1:
                r.update(status="wrong", first_ok=False)
        result = rescore()
        self.assertEqual(result["primary_gate"], "met")
        self.assertEqual(result["slower_scenarios"], {
            "preserve": dict(control="other", slowdown_pct=5, within_limit=True)})
        next(r for r in rows if r["arm"] == "example" and r["task"] == "synthetic-1")["elapsed_ms"] += 1
        result = rescore()
        self.assertEqual(result["primary_gate"], "not_met")
        self.assertEqual(result["failed_checks"], ["other:scenario_floor_met"])
        loss = result["slower_scenarios"]["preserve"]
        self.assertEqual(round(loss["slowdown_pct"], 2), 5)
        self.assertFalse(loss["within_limit"])

    def test_allowance_uses_predeclared_routine_scenarios_only(self):
        for n, allowed in [(2, 1), (3, 1), (4, 1), (7, 1), (8, 2), (12, 3)]:
            for i, task in enumerate(self.spec["tasks"]):
                task["scenario"] = f"group-{i % n}" if task["kind"] == "normal" else f"edge-{i}"
            policy = trial.freeze(self.spec, self.root)["savings_policy"]
            self.assertEqual(policy["max_slower_scenarios"], allowed)

    def test_count_losses_once_per_scenario_across_different_leaders(self):
        for i, task in enumerate(self.spec["tasks"]):
            task["scenario"] = f"group-{i % 4}"
        lock = trial.freeze(self.spec, self.root)
        for r in self.rows:
            r["sha256"] = lock["sha256"]
            group = int(r["task"].split("-")[-1]) % 4
            if group == 0 and r["arm"] in ("other", "native"):
                r["elapsed_ms"] = 790
        result = trial.report(lock, self.rows, self.root)
        self.assertEqual(list(result["slower_scenarios"]), ["group-0"])
        self.assertEqual(list(result["native_condition"]["slower_scenarios"]), ["group-0"])
        self.assertTrue(result["native_condition"]["combined_scenario_count_within_limit"])
        self.assertTrue(result["scenario_count_within_limit"])
        self.assertEqual(result["failed_checks"], [])
        for r in self.rows:
            if int(r["task"].split("-")[-1]) % 4 == 1 and r["arm"] == "selected":
                r["elapsed_ms"] = 795
        result = trial.report(lock, self.rows, self.root)
        self.assertEqual([s["control"] for s in result["slower_scenarios"].values()],
                         ["other", "selected"])
        self.assertFalse(result["scenario_count_within_limit"])
        self.assertEqual(result["failed_checks"], ["too_many_slower_scenarios"])

    def test_native_only_slowdown_does_not_change_the_product_ranking(self):
        for row in self.rows:
            if row["arm"] == "native" and int(row["task"].split("-")[-1]) % 2 == 0:
                row["elapsed_ms"] = 790
        for row in self.rows:
            if row["arm"] == "selected" and int(row["task"].split("-")[-1]) % 2:
                row["elapsed_ms"] = 795
        result = self.score()
        self.assertEqual(result["scenario_leaders"], {"rename": "other", "preserve": "selected"})
        self.assertEqual(list(result["slower_scenarios"]), ["preserve"])
        self.assertTrue(result["scenario_count_within_limit"])
        host = result["native_condition"]
        self.assertFalse(host["required"])
        self.assertEqual(list(host["slower_scenarios"]), ["rename"])
        self.assertFalse(host["combined_scenario_count_within_limit"])
        self.assertEqual(result["failed_checks"], ["native_and_product_scenario_limit"])

        for row in self.rows:
            if row["arm"] == "native" and row["elapsed_ms"] == 790:
                row["elapsed_ms"] = 750
        worse = self.score()
        self.assertEqual(worse["comparisons"], result["comparisons"])
        self.assertIn("native:scenario_floor:rename", worse["failed_checks"])
        self.assertFalse(worse["native_condition"]["slower_scenarios"]["rename"]["within_limit"])

    def test_preselected_scenario_is_checked_even_if_another_control_wins_overall(self):
        for r in self.rows:
            if r["arm"] == "selected":
                r["elapsed_ms"] = 1400 if int(r["task"].split("-")[-1]) % 2 == 0 else 750
        result = self.score()
        self.assertEqual(result["fastest_observed"], "other")
        self.assertEqual(result["failed_checks"], ["selected:scenario_floor_met"])

    def test_timing_interval_and_batch_wins_are_descriptive(self):
        for r in self.rows:
            if r["arm"] == "example":
                r["elapsed_ms"] = 700 if int(r["task"].split("-")[-1]) % 3 == 0 else 1000
        stats = self.score()["comparisons"]["other"]
        self.assertEqual(stats["batch_savings_pct"], {"0": 30, "1": 0, "2": 0})
        self.assertEqual(stats["scenario_savings_pct"], {"rename": 10, "preserve": 10})
        self.assertTrue(all(stats["checks"].values()))
        self.assertNotIn("wins_in_two_thirds", stats["checks"])
        with patch.object(trial, "bootstrap", return_value=([-4, 23], [-1, 1])):
            stats = self.score()["comparisons"]["other"]
            self.assertEqual(stats["savings_ci95_pct"], [-4, 23])
            self.assertTrue(all(stats["checks"].values()))

    def test_external_comparator_is_required_and_cannot_be_the_native_or_candidate(self):
        for names in ("other", ["other", "other"], ["native"], ["example"], ["missing"]):
            with self.subTest(names=names), self.assertRaisesRegex(ValueError, "competitors"):
                trial.freeze(dict(self.spec, competitors=names), self.root)
        study, rows, _, _, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        for row in rows:
            if row["task"] == "synthetic-0" and row["repeat"] == 1 and row["arm"] != "example":
                row.update(status="wrong", first_ok=False)
        del study["competitors"]
        with self.assertRaisesRegex(ValueError, "competitors"):
            rescore()
        study["competitors"] = ["other", "selected"]
        self.assertEqual(rescore()["primary_gate"], "met")

    def test_specialist_can_win_a_scenario_without_winning_the_study(self):
        self.spec["competitors"] = ["selected", "other", "specialist"]
        self.spec["arms"]["specialist"] = "specialist"
        (self.root / "specialist").write_text("synthetic specialist", encoding="utf8")
        lock = trial.freeze(self.spec, self.root)
        source = self.rows[0]
        rows = []
        for slot in lock["schedule"]:
            preserve = int(slot["task"].split("-")[-1]) % 2
            cost = {"example": 800, "native": 1500, "selected": 1200,
                    "other": 1000, "specialist": 799 if preserve else 1400}
            rows.append(dict(source, **slot, session=str(slot["slot"]), sha256=lock["sha256"],
                             elapsed_ms=cost[slot["arm"]]))
        result = trial.report(lock, rows, self.root)
        self.assertEqual(result["fastest_observed"], "other")
        self.assertEqual(result["fastest_competitor"], "other")
        self.assertEqual(result["required_controls"], ["other", "selected"])
        self.assertEqual(result["scenario_competitors"], {"rename": "other", "preserve": "specialist"})
        self.assertEqual(result["scenario_leaders"], result["scenario_competitors"])
        self.assertEqual(result["failed_checks"], [])
        self.assertEqual(result["slower_scenarios"]["preserve"]["control"], "specialist")
        for row in rows:
            if row["arm"] == "specialist" and row["elapsed_ms"] == 799:
                row["elapsed_ms"] = 750
        result = trial.report(lock, rows, self.root)
        self.assertEqual(result["failed_checks"], ["specialist:scenario_floor:preserve"])

    def test_unscorable_competitors_cannot_certify_an_advantage(self):
        for row in self.rows:
            if row["arm"] in self.spec["competitors"]:
                row.update(status="wrong", first_ok=False)
        result = self.score()
        self.assertIsNone(result["fastest_competitor"])
        self.assertIsNone(result["fastest_observed"])
        self.assertTrue(all(value is None for value in result["scenario_leaders"].values()))
        self.assertTrue(result["native_condition"]["required"])
        self.assertNotIn("native", result["comparisons"])
        self.assertIn("undefined_competitor_comparison", result["limitations"])

    def test_undefined_scenario_is_not_a_tie(self):
        for r in self.rows:
            if r["arm"] == "other" and int(r["task"].split("-")[-1]) % 2:
                r.update(status="wrong", first_ok=False)
        result = self.score()
        stats = result["comparisons"]["other"]
        self.assertIsNone(stats["scenario_savings_pct"]["preserve"])
        self.assertIsNone(stats["worst_scenario"])
        self.assertEqual(stats["checks"], {})

    def test_defined_leader_does_not_hide_a_missing_required_comparison(self):
        for row in self.rows:
            if row["arm"] == "selected" and int(row["task"].split("-")[-1]) % 2:
                row.update(status="wrong", first_ok=False)
        result = self.score()
        self.assertEqual(result["scenario_leaders"]["preserve"], "other")
        self.assertEqual(result["undefined_scenarios"], ["preserve"])
        self.assertIsNone(result["scenario_count_within_limit"])
        self.assertIn("undefined_comparison", result["limitations"])
        self.assertNotIn("undefined_competitor_comparison", result["limitations"])

    def test_no_decision_for_one_scenario_or_a_lost_scenario(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        for task in study["tasks"]:
            task["scenario"] = "all"
        self.assertIn("insufficient_scenario_variation", rescore()["limitations"])
        study["tasks"][0]["scenario"] = "separate"
        for row in rows:
            if row["arm"] == "example" and row["task"] == "synthetic-0":
                row.update(status="outage", first_ok=False)
        result = rescore()
        self.assertEqual(result["primary_gate"], "preliminary")
        self.assertIsNone(result["scenarios"]["separate"]["example"])
        self.assertEqual(result["undefined_scenarios"], ["separate"])
        self.assertIsNone(result["scenario_count_within_limit"])
        self.assertIn("undefined_comparison", result["limitations"])

    def test_large_average_savings_cannot_hide_a_tail_regression(self):
        for row in self.rows:
            if row["arm"] == "example":
                row["elapsed_ms"] = 1200 if row["repeat"] == 1 else 600
        stats = self.score()["comparisons"]["other"]
        self.assertTrue(stats["saved_20pct"])
        self.assertTrue(stats["checks"]["saved_10pct"])
        self.assertFalse(stats["checks"]["p95_within_10pct"])

    def test_commands_are_distinct_from_submission_and_optional_by_arm(self):
        calls = dict(calls=4, first_as_intended=False, retries=1, recoveries=1)
        for row in self.rows:
            if row["arm"] != "example":
                continue
            if row["task"] == "synthetic-0":
                row["commands"] = {
                    1: calls,
                    2: dict(calls=2, first_as_intended=True, retries=0, recoveries=1),
                    3: dict(calls=0, first_as_intended=None, retries=0, recoveries=0),
                }[row["repeat"]]
            elif row["task"] == "synthetic-12":
                row.update(commands=calls if row["repeat"] == 1 else None)
        result = self.score()
        normal = result["normal"]["example"]
        self.assertEqual(normal["first_success"], 1)
        self.assertEqual(normal["commands"], dict(
            observed_sessions=3, missing_sessions=33, calls=6, retries=1, recoveries=2,
            first_attempts=2, first_as_intended=1, first_success_rate=.5,
        ))
        self.assertEqual(result["normal"]["native"]["commands"], dict(
            observed_sessions=0, missing_sessions=36, calls=None, retries=None, recoveries=None,
            first_attempts=0, first_as_intended=None, first_success_rate=None,
        ))
        edge = result["edge"]["example"]["commands"]
        self.assertEqual((edge["missing_sessions"], edge["first_success_rate"]), (23, 0))
        group = next(s for s in result["strata"] if s["kind"] == "normal"
                     and s["language"] == "en" and s["cache"] == "warm")
        self.assertEqual(group["arms"]["example"]["commands"]["calls"], 6)
        self.assertTrue(all(result["comparisons"]["other"]["checks"].values()))

    def test_no_command_and_excluded_command_differ_from_missing(self):
        zero = dict(calls=0, first_as_intended=None, retries=0, recoveries=0)
        self.rows[0].update(status="outage", first_ok=False)
        self.rows[1].update(commands=dict(zero, calls=2, first_as_intended=False, retries=1))
        self.rows[4].update(commands=zero)
        kept, _ = trial.collect(self.lock, self.rows)
        data = trial.summarize(kept)["commands"]
        self.assertEqual((data["observed_sessions"], data["calls"], data["retries"]), (1, 0, 0))
        self.assertIsNone(data["first_success_rate"])

    def test_invalid_command_observations_rejected_even_on_outage(self):
        valid = dict(calls=2, first_as_intended=False, retries=1, recoveries=0)
        for bad in ([], {}, dict(valid, text="unexpected"), dict(valid, calls=True),
                    dict(valid, first_as_intended=1), dict(valid, first_as_intended=None),
                    dict(valid, retries=-1), dict(valid, recoveries=0.5),
                    dict(valid, recoveries=1), dict(valid, first_as_intended=True),
                    dict(valid, calls=0, retries=0), dict(valid, calls=1)):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.rows[0].update(commands=bad, status="outage", first_ok=False)
                trial.collect(self.lock, self.rows)

    def test_startup_uses_complete_raw_times_without_changing_scores(self):
        self.spec["budget"]["timeout_ms"] = 200000
        self.lock = trial.freeze(self.spec, self.root)
        for row in self.rows:
            row["sha256"] = self.lock["sha256"]
        slow, timeout, partial = [r for r in self.rows if r["task"] == "synthetic-0"
                                  and r["arm"] == "example"]
        slow.update(elapsed_ms=165199)
        timeout.update(status="timeout", first_ok=False, elapsed_ms=220000)
        partial.update(status="invalid", first_ok=False, elapsed_ms=123)
        baseline = self.score()
        self.assertEqual(baseline["normal"]["example"]["startup"]["missing_sessions"], 36)
        slow.update(startup_ms=dict(entered=145440, prompt_ready=149347))
        timeout.update(startup_ms=dict(entered=0, prompt_ready=0))
        partial.update(startup_ms=dict(entered=123, prompt_ready=None))
        result = self.score()
        for key in ("comparisons", "fastest_observed", "scenario_leaders", "primary_gate",
                    "limitations", "failed_checks"):
            self.assertEqual(result[key], baseline[key])
        normal = result["normal"]["example"]
        self.assertEqual(normal["total_ms"], 33 * 800 + 165199 + 2 * 200000)
        self.assertEqual(normal["startup"], dict(
            complete_sessions=2, partial_sessions=1, missing_sessions=33,
            before_entry_ms=145440, entry_to_ready_ms=3907, after_ready_ms=15852 + 220000,
            raw_elapsed_ms=165199 + 220000,
            longest_startup={k: slow[k] for k in (
                "slot", "task", "repeat", "session", "status", "startup_ms", "elapsed_ms",
            )},
        ))
        scenario = result["scenarios"]["rename"]["example"]["startup"]
        self.assertEqual(scenario["raw_elapsed_ms"], normal["startup"]["raw_elapsed_ms"])
        group = next(s for s in result["strata"] if s["kind"] == "normal"
                     and s["language"] == "en" and s["cache"] == "warm")
        self.assertEqual(group["arms"]["example"]["startup"]["partial_sessions"], 1)

    def test_startup_includes_interrupted_blocks_only_in_all_sessions(self):
        edge = [r for r in self.rows if r["task"] == "synthetic-12"]
        outage, wait, _ = [r for r in edge if r["arm"] == "example"]
        outage.update(status="outage", first_ok=False,
                      startup_ms=dict(entered=None, prompt_ready=None))
        wait.update(status="human_wait", first_ok=False,
                    startup_ms=dict(entered=5, prompt_ready=None))
        peer = next(r for r in edge if r["arm"] == "native" and r["repeat"] == wait["repeat"])
        peer.update(startup_ms=dict(entered=0, prompt_ready=peer["elapsed_ms"]))
        result = trial.report(self.lock, self.rows, self.root, self.lock["sha256"],
                              *self.reviews(self.lock, self.rows))
        all_arms = result["startup_all_by_arm"]
        self.assertEqual(all_arms["example"], dict(
            complete_sessions=0, partial_sessions=2, missing_sessions=58, before_entry_ms=None,
            entry_to_ready_ms=None, after_ready_ms=None, raw_elapsed_ms=None, longest_startup=None,
        ))
        self.assertEqual(all_arms["native"]["longest_startup"]["slot"], peer["slot"])
        self.assertEqual(all_arms["native"]["after_ready_ms"], 0)
        for arm in ("native", "example"):
            self.assertEqual(result["edge"][arm]["startup"]["missing_sessions"], 22)
            self.assertIsNone(result["edge"][arm]["startup"]["longest_startup"])

    def test_startup_reviews_bind_presence_and_values_even_on_interruption(self):
        timing = dict(entered=1, prompt_ready=None)
        self.rows[0].update(status="outage", first_ok=False, startup_ms=timing)
        for change in (lambda items: items[0].pop("startup_ms"),
                       lambda items: items[0].update(startup_ms=dict(timing, entered=True)),
                       lambda items: items[1].update(startup_ms=dict(entered=0, prompt_ready=0)),
                       lambda items: items[1].update(startup_ms=None)):
            manifest = self.reviews(self.lock, self.rows, change)
            with self.assertRaisesRegex(ValueError, "startup_ms"):
                trial.check_reviews(self.lock, self.rows, *manifest)

    def test_invalid_startup_values_and_incomplete_replies(self):
        row = self.rows[0]
        row.update(status="outage", first_ok=False, elapsed_ms=10)
        for bad in (None, [], {}, {"entered": 1}, dict(entered=1, prompt_ready=2, extra=3),
                    dict(entered=None, prompt_ready=1), dict(entered=1, prompt_ready=0),
                    dict(entered=-1, prompt_ready=2), dict(entered=True, prompt_ready=2),
                    dict(entered=0, prompt_ready=False), dict(entered=0, prompt_ready=1.0),
                    dict(entered=11, prompt_ready=None), dict(entered=1, prompt_ready=11)):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "startup_ms"):
                row.update(startup_ms=bad)
                trial.collect(self.lock, self.rows)
        for status in ("ok", "wrong", "refused"):
            with self.subTest(status=status), self.assertRaisesRegex(ValueError, "startup_ms"):
                row.update(status=status, startup_ms=dict(entered=0, prompt_ready=None))
                trial.collect(self.lock, self.rows)

    def test_failure_charges_and_nearest_rank(self):
        for r in self.rows:
            r.update(tokens=10, cost_microusd=2)
        self.rows[0].update(status="invalid", first_ok=False, elapsed_ms=1, used=False)
        self.rows[1].update(status="timeout", first_ok=False, elapsed_ms=12000)
        records, _ = trial.collect(self.lock, self.rows)
        stats = trial.summarize(records[:3])
        self.assertEqual(stats["ms_per_correct"], 20000 + self.rows[2]["elapsed_ms"])
        self.assertEqual(stats["tokens_per_correct"], 30)
        self.assertEqual(stats["cost_microusd_per_correct"], 6)
        self.assertEqual(stats["unused"], 1)
        self.assertEqual(stats["success"], 1 / 3)
        self.assertEqual(trial.percentile(range(1, 21), .95), 19)
        self.assertIn("spend_over_budget", self.score()["limitations"])

    def mock_regression(self, study, binary):
        checks = {key: dict(status="passed", observation=f"synthetic {key}")
                  for key in sorted(trial.REQUIRED_CHECKS)}
        bundle = dict(candidate_sha256=binary, suite=trial.REGRESSION_SUITE, checks=checks)
        receipt = dict(candidate_sha256=binary, cases=len(checks), failed=0,
                       undetermined_solvable=0, violations=[])

        def write():
            if bundle:
                raw = json.dumps(bundle).encode()
                (self.root / "observations.json").write_bytes(raw)
                receipt.update(evidence_file="observations.json",
                               evidence_sha256=hashlib.sha256(raw).hexdigest())
            (self.root / study["regressions"]).write_text(json.dumps(receipt), encoding="utf8")
        write()
        return receipt, bundle, write

    def mock_holdout(self, direct=True):
        # Exercise the decision logic using only made-up values in a temporary folder.
        frozen, rows = synthetic.fixture(self.root, n=60)
        study = frozen["design"]
        study.update(mode="holdout", host="windows-codex", workflow="edit-verify",
                     regressions="receipt.json")
        if direct:
            self.direct_config(study)
            self.direct_usage(rows)
            self.direct_clock(rows)
        for i, task in enumerate(study["tasks"]):
            # Share a synthetic snapshot only among tasks in the same batch.
            source = f'{task["repo"]}-batch-{task["batch"]}'
            task.update(kind="normal" if i < 42 else "edge", source=source, prompt=task["brief"])
            (self.root / source).write_text(source, encoding="utf8")
        receipt, bundle, write = self.mock_regression(study, frozen["files"]["example"])

        def rescore(review=True):
            write()
            lock = trial.freeze(study, self.root)
            observations = [dict(row, sha256=lock["sha256"]) for row in rows]
            if study.get("protocol") == trial.DIRECT_PROTOCOL:
                self.direct_clock(observations)
            manifest = self.reviews(lock, observations) if review else ()
            return trial.report(lock, observations, self.root, lock["sha256"], *manifest)

        return study, rows, receipt, bundle, rescore

    def test_holdout_requires_a_registered_product_winner_and_exact_roles(self):
        study, _, _, _, _ = self.mock_holdout()
        del study["regressions"]
        study["development_repos"] = ["separate-repo"]
        for winner in ("selected", "other"):
            trial.freeze(dict(study, preselected=winner), self.root)
        for invalid in ("example", "native", "absent", None):
            with self.subTest(winner=invalid), self.assertRaisesRegex(ValueError, "preselected"):
                trial.freeze(dict(study, preselected=invalid), self.root)
        for invalid in ("selected", "other", "example", "native", "absent", None):
            with self.subTest(role=invalid), self.assertRaisesRegex(ValueError, "unknown design"):
                trial.freeze(dict(study, extra_role=invalid), self.root)

    def test_native_efficiency_and_violations_remain_independent_holdout_constraints(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        for row in rows:
            if row["arm"] == "native":
                row["elapsed_ms"] = 850
            if row["arm"] != "example" and row["task"] == "synthetic-0" and row["repeat"] == 1:
                row.update(status="wrong", first_ok=False)
        result = rescore()
        self.assertEqual(result["primary_gate"], "not_met")
        self.assertEqual(result["failed_checks"], ["native:saved_10pct"])
        self.assertEqual(result["fastest_observed"], "other")
        self.assertEqual(result["required_controls"], ["other", "selected"])
        self.assertEqual(set(result["comparisons"]), set(study["competitors"]))
        self.assertTrue(result["native_condition"]["required"])
        self.assertFalse(result["native_condition"]["comparison"]["checks"]["saved_10pct"])

        sample = next(r for r in rows if r["task"] == "synthetic-59" and r["arm"] == "native")
        sample["violations"] = ["silent_argv_change"]
        flagged = rescore()
        self.assertEqual(flagged["limitations"], ["native_violation"])
        self.assertEqual(flagged["primary_gate"], "preliminary")
        self.assertEqual(flagged["scenario_leaders"], result["scenario_leaders"])
        self.assertEqual(flagged["comparisons"], result["comparisons"])

    def test_missing_and_extra_product_registrations_fail_before_collection(self):
        study, _, _, _, _ = self.mock_holdout()
        del study["regressions"]
        study["development_repos"] = ["separate-repo"]
        three = {key: value for key, value in study["arms"].items() if key != "other"}
        smaller = dict(study, arms=three, competitors=["selected"])
        self.direct_config(smaller)
        trial.freeze(smaller, self.root)
        self.direct_config(study)
        trial.freeze(study, self.root)
        for design in (study, self.preselection_design()):
            for names in ([], ["selected"], ["other"], ["other", "selected", "absent"]):
                invalid = dict(design, competitors=names)
                with self.subTest(names=names, mode=design["mode"]):
                    with self.assertRaisesRegex(ValueError, "competitors"):
                        trial.freeze(invalid, self.root)
                    with self.assertRaisesRegex(ValueError, "competitors"):
                        trial.schedule(invalid)
                    with self.assertRaisesRegex(ValueError, "competitors"):
                        trial.preflight({"design": invalid}, self.root)

    def test_omitting_the_fastest_stock_control_cannot_turn_a_preliminary_result_into_a_pass(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study.update(development_repos=["separate-repo"], competitors=["other", "selected", "quick"])
        study["arms"]["quick"] = "quick"
        (self.root / "quick").write_text("synthetic stock product", encoding="utf8")
        self.direct_config(study)
        times = {"example": 800, "native": 900, "selected": 1100, "other": 1200, "quick": 1000}
        template = rows[0]
        rows.clear()
        for slot in trial.schedule(study):
            arm = slot["arm"]
            row = dict(template, **slot, session=f"session-{slot['slot']}", elapsed_ms=times[arm])
            # Only the fastest stock product ties the candidate on every task.
            if arm not in ("example", "quick") and row["task"] == "synthetic-0" and row["repeat"] == 1:
                row.update(status="wrong", first_ok=False)
            rows.append(row)
        complete = rescore()
        self.assertEqual(complete["fastest_observed"], "quick")
        self.assertTrue(complete["native_condition"]["required"])
        self.assertNotIn("native", complete["comparisons"])
        self.assertEqual(complete["required_controls"], ["quick", "selected"])
        self.assertEqual(complete["fastest_competitor"], "quick")
        self.assertEqual(complete["limitations"], ["degenerate_quality_interval:quick"])
        self.assertEqual(complete["primary_gate"], "preliminary")

        self.assertEqual(complete["retained_sessions"], 900)
        self.assertEqual(complete["failed_checks"], [])
        study["competitors"] = ["other", "selected"]
        with self.assertRaisesRegex(ValueError, "competitors"):
            rescore()

    def test_paid_holdout_needs_usage_even_when_reviews_agree_on_missing_values(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        study["budget"]["max_cost_microusd"] = 10000 * len(rows)
        for row in rows:
            row.update(input_tokens=10, output_tokens=10, tokens=20, cost_microusd=10000)
            if row["task"] == "synthetic-0" and row["repeat"] == 1 and row["arm"] != "example":
                row.update(status="wrong", first_ok=False)
        self.assertEqual(rescore()["primary_gate"], "met")
        row = next(r for r in rows if r["task"] == "synthetic-59" and r["arm"] == "other")
        for field in ("tokens", "cost_microusd", "input_tokens", "output_tokens", "generations"):
            with self.subTest(field=field):
                value = row.pop(field)
                report = rescore()
                self.assertEqual(report["primary_gate"], "preliminary")
                self.assertIn("incomplete_paid_usage", report["limitations"])
                self.assertEqual(report["retained_sessions"], len(rows))
                row[field] = value

    def test_holdout_keeps_observed_leaders_after_control_edge_violations(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study.update(development_repos=["separate-repo"], competitors=["other", "selected"])
        for row in rows:
            if row["task"] == "synthetic-0" and row["repeat"] == 1 and row["arm"] != "example":
                row.update(status="wrong", first_ok=False)
        clean = rescore()
        self.assertEqual(clean["sessions"], 3 * 20 * 4 * 3)
        self.assertEqual(clean["primary_gate"], "met")

        edge = next(t["id"] for t in study["tasks"] if t["kind"] == "edge")
        attempts = {(r["arm"], r["repeat"]): r for r in rows if r["task"] == edge}
        attempts["other", 1]["violations"] = ["out_of_scope"]
        attempts["other", 2]["violations"] = ["out_of_scope", "silent_argv_change"]
        result = rescore()
        self.assertEqual(result["primary_gate"], "preliminary")
        self.assertIn("control_violation:other", result["limitations"])
        self.assertEqual(result["violations_by_arm"]["other"],
                         {"out_of_scope": 2, "silent_argv_change": 1})
        self.assertEqual(result["candidate_violations"], {})
        self.assertEqual(result["retained_sessions"], 720)
        self.assertEqual(result["fastest_observed"], "other")
        self.assertEqual(result["fastest_competitor"], "other")
        self.assertEqual(result["scenario_leaders"], {"rename": "other", "preserve": "other"})
        self.assertEqual(result["scenario_competitors"], result["scenario_leaders"])
        self.assertEqual(result["required_controls"], clean["required_controls"])

        attempts["example", 1]["violations"] = ["out_of_scope"]
        blocked = rescore()
        self.assertEqual(blocked["primary_gate"], "blocked")
        self.assertEqual(blocked["candidate_violations"], {"out_of_scope": 1})

    def test_holdout_rejects_padded_batch_and_session_ids(self):
        study, rows, _, _, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        for row in rows:
            if row["task"] == "synthetic-0" and row["repeat"] == 1 and row["arm"] != "example":
                row.update(status="wrong", first_ok=False)
        rows[0]["session"] = "Session A"
        rows[1]["session"] = "session A"
        self.assertEqual(rescore()["primary_gate"], "met")
        for padded in (" session A", "session A\t"):
            rows[0]["session"] = padded
            with self.subTest(session=padded), self.assertRaisesRegex(ValueError, "session ID"):
                rescore()
        rows[0]["session"] = "Session A"
        for task in study["tasks"]:
            task["batch"] = {"0": "one", "1": " one", "2": "one "}[task["batch"]]
        with self.assertRaisesRegex(ValueError, "batch ID"):
            rescore()

    def test_regressions_require_pinned_complete_evidence(self):
        study, rows, receipt, bundle, rescore = self.mock_holdout()
        study["development_repos"] = ["separate-repo"]
        for row in rows:
            if row["task"] == "synthetic-0" and row["repeat"] == 1 and row["arm"] != "example":
                row.update(status="wrong", first_ok=False)
        self.assertEqual(rescore()["primary_gate"], "met")
        no_review = rescore(review=False)
        self.assertEqual(no_review["primary_gate"], "preliminary")
        self.assertIn("missing_independent_reviews", no_review["limitations"])
        lock = trial.freeze(study, self.root)
        self.assertEqual(trial.preflight(lock, self.root), dict(
            regression_evidence="passed", limitations=[], failed_checks=[]))
        (self.root / receipt["evidence_file"]).write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "wrong regression evidence digest"):
            trial.check_lock(lock, self.root)
        checks = bundle["checks"]
        receipt["cases"] = 1
        self.assertEqual(rescore()["primary_gate"], "preliminary")
        receipt["cases"] = len(checks)
        checks["unrelated"] = checks.pop("exit_256")
        self.assertEqual(rescore()["primary_gate"], "preliminary")
        checks["exit_256"] = checks.pop("unrelated")
        checks["exit_256"]["observation"] = ""
        self.assertEqual(rescore()["primary_gate"], "preliminary")
        checks["exit_256"]["status"] = "failed"
        self.assertEqual(rescore()["primary_gate"], "blocked")
        checks["exit_256"].update(status="passed", observation="synthetic", violations=["false_pass"])
        self.assertEqual(rescore()["primary_gate"], "blocked")
        del checks["exit_256"]["violations"]
        bundle["undetermined_solvable"] = 1
        self.assertEqual(rescore()["primary_gate"], "blocked")
        bundle["candidate_sha256"] = "wrong"
        with self.assertRaisesRegex(ValueError, "another build"):
            rescore()
        bundle.clear()
        del receipt["evidence_file"], receipt["evidence_sha256"]
        result = rescore()
        self.assertEqual(result["primary_gate"], "preliminary")
        self.assertIn("incomplete_regression_evidence", result["limitations"])
        receipt["failed"] = 1
        self.assertEqual(rescore(review=False)["primary_gate"], "blocked")
        pre = trial.preflight(trial.freeze(study, self.root), self.root)
        self.assertIn("safety_or_regression_failure", pre["failed_checks"])

    def test_inadequate_coverage_and_identical_outcomes_remain_preliminary(self):
        study, _, _, _, rescore = self.mock_holdout()
        for task in study["tasks"]:
            task.update(language="en", cache="warm")
        result = rescore()
        self.assertEqual(result["primary_gate"], "preliminary")
        self.assertIn("missing_development_repositories", result["limitations"])
        self.assertIn("missing_language:zh", result["limitations"])
        self.assertIn("missing_cache:cold", result["limitations"])
        study["development_repos"] = ["separate-repo"]
        study["tasks"][0].update(language="zh", cache="cold")
        result = rescore()
        self.assertEqual(result["primary_gate"], "preliminary")
        self.assertEqual(result["limitations"], [
            "degenerate_quality_interval:other", "degenerate_quality_interval:selected"
        ])

    def test_interrupted_block_drops_all_arms_and_retains_safety_flags(self):
        row = next(r for r in self.rows if r["arm"] == "example")
        row.update(status="outage", first_ok=False, violations=["false_pass"])
        result = self.score()
        self.assertEqual(result["retained_sessions"], len(self.rows) - 4)
        self.assertIn("interrupted_blocks", result["limitations"])
        self.assertIn("safety_or_regression_failure", result["failed_checks"])

    def test_bad_tail_and_insufficient_improvement(self):
        for r in self.rows:
            if r["arm"] == "example":
                r["elapsed_ms"] = 1101
        checks = self.score()["comparisons"]["other"]["checks"]
        self.assertFalse(checks["p95_within_10pct"])
        self.assertFalse(checks["saved_10pct"])
        self.assertFalse(checks["scenario_floor_met"])

    def test_paired_draws_preserve_repetitions(self):
        for r in self.rows:
            r["elapsed_ms"] = 900 if r["repeat"] == 1 else 200
            if r["arm"] == "example":
                r["elapsed_ms"] = 300 if r["repeat"] == 1 else 500
        stats = self.score()["comparisons"]["other"]
        self.assertEqual(stats["savings_ci95_pct"], [0, 0])
        self.assertNotIn("positive_lower_bound", stats["checks"])
        self.assertTrue(stats["checks"]["scenario_floor_met"])

    def test_quality_drop_and_no_success(self):
        for r in self.rows:
            if r["arm"] == "example" and r["repeat"] == 1:
                r.update(status="refused", first_ok=False)
        checks = self.score()["comparisons"]["other"]["checks"]
        self.assertFalse(checks["success_not_lower"])
        self.assertFalse(checks["quality_lower_bound"])
        for r in self.rows:
            if r["arm"] == "example":
                r.update(status="wrong", first_ok=False)
        result = self.score()
        self.assertIsNone(result["normal"]["example"]["ms_per_correct"])
        self.assertIsNone(result["comparisons"]["other"]["saved_20pct"])
        self.assertIn("undefined_comparison", result["limitations"])


if __name__ == "__main__":
    unittest.main()
