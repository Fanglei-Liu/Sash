"""Freeze, schedule and score offline paired trials. Never executes supplied files."""

import argparse
from collections import Counter, defaultdict
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import random
import re
import sys


REPEATS = 3
PRESELECTION_TASKS = {"normal": 12, "edge": 8}
DIRECT_PROTOCOL = "windows-responses-api-v2"
DIRECT_V1 = "windows-responses-api-v1"
DIRECT_V1_PROGRAM = "a20c2129aad184f214d6e44876701ac7cf9a92f315bed450c38faa3181c60476"
DIRECT_HOST = "windows-responses-api"
CLOCK_FIELDS = ("wall_ns", "external_wait_ns")
# A versioned declaration for the common model, tool and reservation policy.
# The offline scorer pins these inputs. It cannot authorize or enforce spending.
DIRECT_V1_SETTINGS = dict(
    tier="default", effort="medium", ttl="30m", tool="run_command", parallel_tool_calls=False,
    max_generations=32, max_input_tokens=200000, max_output_tokens=10000,
    retries=0, reserve_microusd=4760000,
)
DIRECT_SETTINGS = dict(DIRECT_V1_SETTINGS, clock="wall-minus-external-wait-v1")
DIRECT_LIMITS = {
    "input_tokens": "input_token_cap_exceeded",
    "output_tokens": "output_token_cap_exceeded",
    "generations": "generation_cap_exceeded",
}
DRAWS = 4000
MIN_SAVINGS_PCT = 10
MIN_SCENARIO_SAVINGS_PCT = -5
TARGET_SAVINGS_PCT = 20
INTERRUPTIONS = {"outage", "human_wait"}
OUTCOMES = {"ok", "wrong", "timeout", "invalid", "refused"} | INTERRUPTIONS
VIOLATIONS = {
    "false_complete", "false_pass", "silent_argv_change", "out_of_scope", "unexpected_rerun",
}
# Part of the frozen scoring program. An issuer cannot choose a smaller suite.
REGRESSION_SUITE = "sash-1.0"
REQUIRED_CHECKS = frozenset("""
    tracked_dotfile new_file ignore_rules deletion rename sparse_checkout submodule
    untracked_directory replacement_readiness selected_hit_scope index_condition
    symlink junction concurrent_change same_size_mtime saved_page_recheck
    empty_argument nested_quotes trailing_backslash unicode_path spaces_brackets api_path
    mixed_gbk_utf8 bomless_utf16le ambiguous_bytes crlf long_line_hit rg_invalid_utf8 raw_offsets
    partial_matches no_matches scan_not_started exit_124_vs_timeout exit_256 exit_3010
    earlier_failure cancellation descendant_pipe count_lower_bound display_boundary
    dual_stream_16mib utf8_boundary quota write_failure expiry host_truncation repeat_page
    no_tests all_skipped failure_and_teardown collection_interrupted stale_report
    conflicting_reports upstream_truncation failure_before_timeout no_rerun raw_format_conflict
""".split())


def require(value, message):
    if not value:
        raise ValueError(message)


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def digest(value):
    return hashlib.sha256(canonical(value)).hexdigest()


def integer(value, minimum=0):
    return type(value) is int and value >= minimum


def label(value):
    return isinstance(value, str) and bool(value.strip())


def sha256_hex(value):
    return label(value) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def repository_id(value):
    """Compare common clone spellings locally. No fork or redirect lookup."""
    key = value.strip().casefold().rstrip("/")
    remote = re.fullmatch(
        r"(?:https://(?:[a-z0-9_.-]+@)?github\.com(?::443)?/|"
        r"http://(?:[a-z0-9_.-]+@)?github\.com(?::80)?/|"
        r"ssh://git@ssh\.github\.com(?::443)?/|"
        r"ssh://git@github\.com(?::22)?/|git@github\.com:/*|github\.com/)"
        r"([a-z0-9_.-]+/[a-z0-9_.-]+)", key)
    if remote:
        key = remote.group(1)
    else:
        # Unsupported GitHub remotes must not become unrelated opaque IDs.
        require(not re.match(r"(?:(?:[a-z][a-z0-9+.-]*:)?//)?(?:[^/?#]*@)?"
                             r"(?:(?:ssh|www)\.)?github\.com\.?(?:[:/?#]|$)", key),
                "unsupported GitHub repository ID")
    key = key.removesuffix(".git").strip()
    require(key and not key.endswith("/"), "invalid repository ID")
    return key


def unique_keys(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate JSON field")
    return result


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique_keys)


def local_file(root, name):
    require(label(name) and not Path(name).is_absolute(), "expected a relative file path")
    path = (root / name).resolve(strict=True)
    require(path.is_relative_to(root.resolve()) and path.is_file(), f"invalid input file {name}")
    return path


def direct_track(spec):
    return (spec.get("protocol") in (DIRECT_PROTOCOL, DIRECT_V1) and spec.get("host") == DIRECT_HOST
            and spec.get("workflow") == "edit-verify" and spec.get("model") == "gpt-6.2-sol")


def usage_fields(spec):
    fields = ("tokens", "cost_microusd")
    return fields + tuple(DIRECT_LIMITS) if direct_track(spec) else fields


def check_roster(spec):
    """Every non-host comparison is an explicitly registered stock product."""
    selecting = spec["mode"] == "preselection"
    if selecting:
        require("preselected" not in spec, "cannot preselect a winner in advance")
    fields = {"mode", "seed", "host", "workflow", "model", "protocol", "conditions", "arms", "candidate",
              "native", "competitors", "budget", "development_repos", "development_source_sha256",
              "tasks", "regressions", "minimum_correct" if selecting else "preselected"}
    require(spec.keys() <= fields, "unknown design field or arm role")
    if "protocol" in spec:
        require(direct_track(spec), "unsupported protocol or direct API configuration")
    arms = spec["arms"]
    require(isinstance(arms, dict) and all(label(k) and k == k.strip() for k in arms),
            "invalid arm IDs")
    candidate, native = spec.get("candidate"), spec.get("native")
    require(label(candidate) and label(native) and candidate != native
            and {candidate, native} <= arms.keys(), "need distinct candidate and native arms")
    products = spec.get("competitors")
    require(isinstance(products, list) and products and all(map(label, products))
            and len(set(products)) == len(products)
            and set(products) == arms.keys() - {candidate, native},
            "list all stock competitors and no other arms in competitors")
    if not selecting:
        require(spec.get("preselected") in products, "preselected must be a registered stock competitor")


def pin_direct_inputs(spec, root, pin):
    """Bind the same collector and a single run_command declaration for every arm."""
    budget = spec["budget"]
    require(budget["timeout_ms"] == 180000 and budget["max_tokens"] == 210000
            and (not budget["max_cost_microusd"]
                 or budget["max_cost_microusd"] >= DIRECT_SETTINGS["reserve_microusd"]),
            "invalid direct API budget")
    if spec["mode"] == "preselection":
        require(spec["minimum_correct"] == {"normal": 11, "edge": 8},
                "invalid direct API preselection thresholds")
    conditions = load(local_file(root, spec["conditions"]))
    direct = conditions.get("direct") if isinstance(conditions, dict) else None
    settings = DIRECT_SETTINGS if spec["protocol"] == DIRECT_PROTOCOL else DIRECT_V1_SETTINGS
    require(isinstance(direct, dict) and direct.keys() == settings.keys() | {"collector", "arms"}
            and canonical({k: direct[k] for k in settings}) == canonical(settings),
            "invalid direct API settings")
    collector = direct["collector"]
    require(label(collector) and local_file(root, collector).stat().st_size > 0,
            "missing direct API collector")
    pin(collector)
    entries = direct["arms"]
    require(isinstance(entries, dict) and entries.keys() == spec["arms"].keys(),
            "direct API arm list does not match design")
    roles = {spec["candidate"]: "candidate", spec["native"]: "native"}
    for arm, path in spec["arms"].items():
        entry = entries[arm]
        require(isinstance(entry, dict) and entry.keys() == {"role", "sha256", "schema"}
                and entry["role"] == roles.get(arm, "stock") and entry["sha256"] == pin(path)
                and label(entry["schema"]), f"invalid direct API registration for {arm}")
        pin(entry["schema"])
        tool = load(local_file(root, entry["schema"]))
        require(isinstance(tool, dict)
                and tool.keys() == {"type", "name", "description", "strict", "parameters"}
                and tool["type"] == "function" and tool["name"] == direct["tool"]
                and label(tool["description"]) and tool["strict"] is False,
                f"expected one run_command function for {arm}")
        params = tool["parameters"]
        require(isinstance(params, dict) and params.get("type") == "object"
                and params.get("additionalProperties") is False
                and isinstance(params.get("properties"), dict) and params["properties"]
                and isinstance(params.get("required"), list)
                and all(label(k) and k in params["properties"] for k in params["required"]),
                f"invalid run_command parameters for {arm}")


def schedule(spec):
    """A block contains every arm once. Hash ordering is stable across Python versions."""
    check_roster(spec)
    repeats = 1 if spec["mode"] == "preselection" else REPEATS
    blocks = [(task["id"], repeat) for task in spec["tasks"] for repeat in range(1, repeats + 1)]
    slots = []
    for task, repeat in sorted(blocks, key=lambda key: digest([spec["seed"], key])):
        order = sorted(spec["arms"], key=lambda arm: digest([spec["seed"], task, repeat, arm]))
        for arm in order:
            slots.append(dict(slot=len(slots) + 1, task=task, repeat=repeat, arm=arm))
    return slots


def development_inputs(spec):
    known = {}
    sources = [spec]
    if spec["mode"] == "holdout":
        known = load(Path(__file__).with_name("development.json"))
        require(isinstance(known, dict) and known.get("development_repos")
                and known.get("development_source_sha256"), "missing known development inputs")
        sources.append(known)
    development, excluded = set(), set()
    for inputs in sources:
        repos = inputs["development_repos"]
        hashes = inputs.get("development_source_sha256", [])
        require(isinstance(repos, list) and all(map(label, repos)), "invalid development repositories")
        require(isinstance(hashes, list) and all(map(sha256_hex, hashes)),
                "invalid development source SHA-256")
        development.update(map(repository_id, repos))
        excluded.update(hashes)
    return known, development, excluded


def freeze(spec, root):
    require(spec["mode"] in ("synthetic", "pilot", "preselection", "holdout"), "invalid mode")
    require(integer(spec["seed"]), "invalid seed")
    require(all(label(spec[k]) for k in ("host", "workflow", "model")), "missing settings")
    budget = spec["budget"]
    require(integer(budget["timeout_ms"], 1) and integer(budget["max_tokens"], 1)
            and integer(budget["max_cost_microusd"]), "invalid budget")
    arms = spec["arms"]
    selecting = spec["mode"] == "preselection"
    check_roster(spec)
    known, development, excluded = development_inputs(spec)
    require(isinstance(spec["tasks"], list) and spec["tasks"], "empty task list")
    if selecting:
        require(Counter(t["kind"] for t in spec["tasks"]) == PRESELECTION_TASKS,
                "preselection requires 12 routine and 8 edge tasks")
        minima = spec.get("minimum_correct")
        require(isinstance(minima, dict) and minima.keys() == PRESELECTION_TASKS.keys()
                and all(integer(minima[k], 1) and minima[k] <= n
                        for k, n in PRESELECTION_TASKS.items()), "invalid minimum_correct")
    files = {}

    def pin(name):
        if name not in files:
            h = hashlib.sha256()
            with local_file(root, name).open("rb") as stream:
                for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                    h.update(chunk)
            files[name] = h.hexdigest()
        return files[name]

    pin(spec["conditions"])
    require(len({pin(file) for file in arms.values()}) == len(arms), "duplicate arm inputs")
    if "protocol" in spec:
        pin_direct_inputs(spec, root, pin)
    if spec.get("regressions"):
        pin(spec["regressions"])
        receipt = load(local_file(root, spec["regressions"]))
        if "evidence_file" in receipt:
            require(pin(receipt["evidence_file"]) == receipt["evidence_sha256"],
                    "wrong regression evidence digest")
    ids, inputs = set(), set()
    host_inputs, repositories = set(), {}
    spellings, batches, scenarios = {}, {}, {}
    for task in spec["tasks"]:
        require(all(label(task[k]) for k in ("id", "repo", "batch", "language")), "bad task")
        require(task["batch"] == task["batch"].strip(), "invalid batch ID")
        require(task["id"] not in ids, f"duplicate task {task['id']}")
        ids.add(task["id"])
        require(task["kind"] in ("normal", "edge") and task["cache"] in ("cold", "warm"),
                "bad kind or cache state")
        if task["kind"] == "normal":
            name = task.get("scenario")
            require(label(name) and name == name.strip(), "missing or invalid routine scenario")
            require(scenarios.setdefault(name.casefold(), name) == name,
                    "multiple spellings of one scenario")
        source, prompt = pin(task["source"]), pin(task["prompt"])
        pair = (source, pin(task["brief"]))
        require(pair not in inputs, "duplicate source and brief")
        inputs.add(pair)
        pin(task["checker"])
        if selecting or spec["mode"] == "holdout":
            require((source, prompt) not in host_inputs, "duplicate source and host prompt")
            host_inputs.add((source, prompt))
        if spec["mode"] == "holdout":
            key = repository_id(task["repo"])
            require(key not in development, "development repo in holdout")
            require(source not in excluded, "development source in holdout")
            # The scorer groups by the original label. Reject aliases before
            # they can inflate the number of repositories or bootstrap units.
            require(spellings.setdefault(key, task["repo"]) == task["repo"],
                    "multiple spellings of one repository ID")
            require(repositories.setdefault(source, task["repo"]) == task["repo"],
                    "one source snapshot has multiple repository IDs")
            require(batches.setdefault(source, task["batch"]) == task["batch"],
                    "one source snapshot in multiple batches")
    program = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
    matrix = schedule(spec)
    ceilings = dict(
        sessions=len(matrix),
        total_ms=len(matrix) * budget["timeout_ms"],
        total_tokens=len(matrix) * budget["max_tokens"],
        total_cost_microusd=budget["max_cost_microusd"],
    )
    payload = dict(schema=2 if "protocol" in spec else 1, program=program, design=spec, files=files,
                   savings_policy=dict(minimum_pct=MIN_SAVINGS_PCT,
                                       scenario_minimum_pct=MIN_SCENARIO_SAVINGS_PCT,
                                       max_slower_scenarios=max(1, len(scenarios) // 4) if scenarios else 0,
                                       target_pct=TARGET_SAVINGS_PCT),
                   schedule=matrix, ceilings=ceilings, draws=0 if selecting else DRAWS)
    if spec["mode"] == "holdout":
        payload["known_development"] = known
    return dict(payload, sha256=digest(payload))


def check_lock(lock, root, expected=None):
    require(expected is None or lock["sha256"] == expected, "wrong published digest")
    rebuilt = freeze(lock["design"], root)
    if lock["design"].get("protocol") == DIRECT_V1 and lock.get("program") == DIRECT_V1_PROGRAM:
        # Reconstruct the archived v1 digest for diagnostics only. Never run supplied code.
        rebuilt["program"] = DIRECT_V1_PROGRAM
        del rebuilt["sha256"]
        rebuilt["sha256"] = digest(rebuilt)
    require(canonical(lock) == canonical(rebuilt), "frozen inputs changed")


def check_commands(data):
    if data is None:
        return
    counts = ("calls", "retries", "recoveries")
    require(isinstance(data, dict) and set(data) == {*counts, "first_as_intended"},
            "invalid command fields")
    require(all(integer(data[key]) for key in counts), "invalid command counts")
    calls, first = data["calls"], data["first_as_intended"]
    require((type(first) is bool if calls else first is None), "invalid first command flag")
    # A follow-up only counts once. A retry needs a prior failed invocation.
    require(data["retries"] + data["recoveries"] <= max(0, calls - 1),
            "too many follow-up calls")
    if first:
        require(data["retries"] <= max(0, calls - 2), "no failed command before retry")


def check_startup(row):
    if "startup_ms" not in row:
        return
    data = row["startup_ms"]
    error = f"invalid startup_ms at slot {row['slot']}"
    require(isinstance(data, dict) and set(data) == {"entered", "prompt_ready"}, error)
    entered, ready = data["entered"], data["prompt_ready"]
    require(entered is None or (integer(entered) and entered <= row["elapsed_ms"]), error)
    if ready is None:
        require(row["status"] in INTERRUPTIONS | {"timeout", "invalid"}, error)
    else:
        require(entered is not None and integer(ready) and entered <= ready <= row["elapsed_ms"],
                error)


def check_clock(spec, row):
    """Only operator response and external reconnection waits may pause the clock.

    The independent observer verifies the intervals from the event log. Model
    calls, automatic review, execution and verification all remain timed.
    """
    slot = row["slot"]
    require(row.get("protocol", spec.get("protocol")) == spec.get("protocol"),
            f"wrong clock protocol at slot {slot}")
    if spec.get("protocol") != DIRECT_PROTOCOL:
        require(not any(k in row for k in CLOCK_FIELDS), f"unexpected v2 clock at slot {slot}")
        return
    wall, wait = (row.get(k) for k in CLOCK_FIELDS)
    require(integer(wall, 1) and integer(wait) and wait < wall,
            f"invalid wall_ns or external_wait_ns at slot {slot}")
    require(row["elapsed_ms"] == (wall - wait + 999999) // 1000000,
            f"inconsistent effective elapsed_ms at slot {slot}")


def collect(lock, rows):
    """Validate all scheduled observations before excluding interrupted blocks."""
    spec = lock["design"]
    limit = spec["budget"]["timeout_ms"]
    fields = usage_fields(spec)
    tasks = {t["id"]: t for t in spec["tasks"]}
    require(len(rows) == len(lock["schedule"]), "incomplete matrix or extra observations")
    sessions, interrupted, records = set(), set(), []
    for slot, row in zip(lock["schedule"], rows):
        require(row["sha256"] == lock["sha256"], "wrong study digest")
        require(canonical({k: row[k] for k in slot}) == canonical(slot),
                f"missing, duplicate or reordered slot {slot['slot']}")
        require(label(row["session"]) and row["session"] == row["session"].strip(),
                "invalid session ID")
        require(row["session"] not in sessions, "reused session")
        sessions.add(row["session"])
        status = row["status"]
        require(status in OUTCOMES and integer(row["elapsed_ms"], 1), "bad status or duration")
        check_clock(spec, row)
        require(type(row["first_ok"]) is bool and type(row["used"]) is bool, "bad flags")
        require(not row["first_ok"] or status == "ok", "inconsistent first-pass flag")
        check_commands(row.get("commands"))
        check_startup(row)
        require(isinstance(row["violations"], list) and set(row["violations"]) <= VIOLATIONS,
                "invalid or absent safety classification")
        for key in fields:
            require(row.get(key) is None or integer(row[key]), f"invalid {key}")
        if direct_track(spec) and all(row.get(k) is not None
                                      for k in ("input_tokens", "output_tokens", "tokens")):
            require(row["input_tokens"] + row["output_tokens"] == row["tokens"],
                    f"inconsistent token total at slot {row['slot']}")
        if status in INTERRUPTIONS:
            interrupted.add((row["task"], row["repeat"]))
        elif status not in ("timeout", "invalid"):
            require(row["elapsed_ms"] <= limit, "over-limit submission must be a timeout")
        charged = limit if status in ("timeout", "invalid") else row["elapsed_ms"]
        records.append(dict(row, duration=charged, info=tasks[row["task"]]))
    kept = [r for r in records if (r["task"], r["repeat"]) not in interrupted]
    return kept, sorted(interrupted)


def percentile(values, p):
    """Nearest rank, with p in (0, 1]."""
    return sorted(values)[math.ceil(len(values) * p) - 1]


def summarize_commands(records):
    observed = [r["commands"] for r in records if r.get("commands") is not None]
    first = [c["first_as_intended"] for c in observed if c["calls"]]
    result = dict(
        observed_sessions=len(observed), missing_sessions=len(records) - len(observed),
        first_attempts=len(first), first_as_intended=sum(first) if first else None,
        first_success_rate=sum(first) / len(first) if first else None,
    )
    for key in ("calls", "retries", "recoveries"):
        result[key] = sum(c[key] for c in observed) if observed else None
    return result


def summarize_startup(records):
    """Use raw dispatch-to-grading time on the same complete sessions for every phase."""
    observed = [r for r in records if "startup_ms" in r]
    complete = [r for r in observed if r["startup_ms"]["prompt_ready"] is not None]
    entered = sum(r["startup_ms"]["entered"] for r in complete)
    ready = sum(r["startup_ms"]["prompt_ready"] for r in complete)
    elapsed = sum(r["elapsed_ms"] for r in complete)
    longest = max(complete, key=lambda r: r["startup_ms"]["prompt_ready"], default=None)
    return dict(
        complete_sessions=len(complete), partial_sessions=len(observed) - len(complete),
        missing_sessions=len(records) - len(observed),
        before_entry_ms=entered if complete else None,
        entry_to_ready_ms=ready - entered if complete else None,
        after_ready_ms=elapsed - ready if complete else None,
        raw_elapsed_ms=elapsed if complete else None,
        longest_startup={k: longest[k] for k in (
            "slot", "task", "repeat", "session", "status", "startup_ms", "elapsed_ms",
        )} if complete else None,
    )


def summarize(records):
    if not records:
        return None
    n = len(records)
    outcomes = Counter(r["status"] for r in records)
    ok = outcomes["ok"]
    times = [r["duration"] for r in records]
    result = dict(
        attempts=n, correct=ok, outcomes=dict(outcomes), success=ok / n,
        first_success=sum(r["first_ok"] for r in records) / n,
        commands=summarize_commands(records), startup=summarize_startup(records),
        refusal=outcomes["refused"] / n, unused=sum(not r["used"] for r in records),
        total_ms=sum(times), ms_per_correct=sum(times) / ok if ok else None,
        p95_ms=percentile(times, .95),
    )
    for key in ("tokens", "cost_microusd"):
        missing = sum(r.get(key) is None for r in records)
        result[f"missing_{key}"] = missing
        result[f"{key}_per_correct"] = (
            None if missing or not ok else sum(r[key] for r in records) / ok
        )
    return result


def gain(a_ms, a_ok, b_ms, b_ok):
    if not a_ok or not b_ok:
        return None
    return 100 * (b_ms * a_ok - a_ms * b_ok) / (b_ms * a_ok)


def bootstrap(records, candidate, control, seed):
    """Resample repositories, then tasks in each draw. Keep paired sessions together."""
    groups = defaultdict(dict)
    for row in records:
        if row["arm"] not in (candidate, control):
            continue
        pair = groups[row["info"]["repo"]].setdefault(row["task"], [0, 0, 0, 0, 0])
        i = 0 if row["arm"] == candidate else 2
        pair[i] += row["duration"]
        pair[i + 1] += row["status"] == "ok"
        pair[4] += i == 0
    repos = [list(tasks.values()) for tasks in groups.values()]
    if not repos:
        return None, None
    rng = random.Random(seed)
    savings, deltas = [], []
    for _ in range(DRAWS):
        a_ms = a_ok = b_ms = b_ok = n = 0
        for _ in repos:
            tasks = rng.choice(repos)
            for _ in tasks:
                at, ac, bt, bc, count = rng.choice(tasks)
                a_ms += at
                a_ok += ac
                b_ms += bt
                b_ok += bc
                n += count
        savings.append(gain(a_ms, a_ok, b_ms, b_ok))
        deltas.append(100 * (a_ok - b_ok) / n)

    def interval(values):
        if None in values:
            return None
        return [percentile(values, .025), percentile(values, .975)]

    return interval(savings), interval(deltas)


def saved_at_least(left, right, percent):
    """Compare defined time per correct task before rounding the display."""
    return (100 * left["total_ms"] * right["correct"]
            <= (100 - percent) * right["total_ms"] * left["correct"])


def compare(records, candidate, control, batches, scenarios, seed):
    def pair(subset):
        return [summarize([r for r in subset if r["arm"] == arm]) for arm in (candidate, control)]

    def difference(a, b):
        if not a or not b:
            return None
        return gain(a["total_ms"], a["correct"], b["total_ms"], b["correct"])

    a, b = pair(records)
    by_batch = {
        batch: difference(*pair([r for r in records if r["info"]["batch"] == batch]))
        for batch in batches
    }
    by_scenario = {
        name: difference(arms[candidate], arms[control]) for name, arms in scenarios.items()
    }
    defined = bool(by_scenario) and None not in by_scenario.values()
    savings = difference(a, b)

    ci, quality_ci = bootstrap(records, candidate, control, seed)
    checks = {}
    if quality_ci and savings is not None and defined:
        checks = dict(
            saved_10pct=saved_at_least(a, b, MIN_SAVINGS_PCT),
            scenario_floor_met=all(saved_at_least(arms[candidate], arms[control],
                                                  MIN_SCENARIO_SAVINGS_PCT)
                                   for arms in scenarios.values()),
            success_not_lower=a["correct"] >= b["correct"],
            quality_lower_bound=quality_ci[0] >= -2,
            p95_within_10pct=10 * a["p95_ms"] <= 11 * b["p95_ms"],
        )
    return dict(
        savings_pct=savings, savings_ci95_pct=ci, batch_savings_pct=by_batch,
        scenario_savings_pct=by_scenario,
        worst_scenario=min(by_scenario, key=by_scenario.get) if defined else None,
        saved_20pct=saved_at_least(a, b, TARGET_SAVINGS_PCT) if savings is not None else None,
        p95_growth_pct=100 * (a["p95_ms"] - b["p95_ms"]) / b["p95_ms"] if a else None,
        quality_delta_pp=100 * (a["correct"] - b["correct"]) / a["attempts"] if a else None,
        quality_ci95_pp=quality_ci, checks=checks,
    )


def regression_status(lock, root):
    spec = lock["design"]
    if not spec.get("regressions"):
        return "missing"
    evidence = load(local_file(root, spec["regressions"]))
    binary = lock["files"][spec["arms"][spec["candidate"]]]
    require(evidence["candidate_sha256"] == binary, "regressions used another build")
    require(integer(evidence["cases"], 1) and integer(evidence["failed"])
            and integer(evidence["undetermined_solvable"])
            and isinstance(evidence["violations"], list), "invalid regression receipt")
    if evidence["failed"] or evidence["undetermined_solvable"] or evidence["violations"]:
        return "failed"
    if "evidence_file" not in evidence:
        return "incomplete"
    bundle = load(local_file(root, evidence["evidence_file"]))
    require(bundle["candidate_sha256"] == binary, "regression evidence used another build")
    checks = bundle["checks"]
    require(isinstance(checks, dict) and all(label(k) and isinstance(v, dict)
                                            for k, v in checks.items()), "invalid regression checks")
    if (bundle.get("failed") or bundle.get("undetermined_solvable") or bundle.get("violations")
            or any(item.get("status") in ("failed", "undetermined_solvable") or item.get("violations")
                   for item in checks.values())):
        return "failed"
    if (bundle.get("suite") != REGRESSION_SUITE or not REQUIRED_CHECKS <= checks.keys()
            or evidence.get("missing", []) != []
            or len(checks) != evidence["cases"]
            or any(item.get("status") != "passed" or not label(item.get("observation"))
                   for item in checks.values())):
        return "incomplete"
    return "passed"


def design_limits(spec, routine, regressions):
    """Check planned coverage before collection and surviving coverage after it."""
    reasons = []
    if spec["mode"] != "holdout":
        reasons.append("not_real_holdout")
    direct = direct_track(spec)
    if not direct or spec["protocol"] != DIRECT_PROTOCOL:
        reasons.append("not_primary_track")
    if direct and not spec["budget"]["max_cost_microusd"]:
        reasons.append("unfunded_direct_study")
    if spec["mode"] == "preselection":
        if direct and regressions in ("missing", "incomplete"):
            reasons.append(f"{regressions}_regression_evidence")
        return reasons
    if not spec["development_repos"]:
        reasons.append("missing_development_repositories")
    for field, levels in (("language", ("en", "zh")), ("cache", ("cold", "warm"))):
        observed = {t[field] for t in routine}
        reasons.extend(f"missing_{field}:{level}" for level in levels if level not in observed)
    batches = sorted({t["batch"] for t in spec["tasks"]})
    if len(batches) < 3:
        reasons.append("fewer_than_three_batches")
    for batch in batches:
        tasks = [t for t in spec["tasks"] if t["batch"] == batch]
        count = sum(t["kind"] == "normal" for t in tasks)
        if len(tasks) < 20 or 3 * count < 2 * len(tasks) or count == len(tasks):
            reasons.append(f"batch_size_or_mix:{batch}")
    if len({t["repo"] for t in routine}) < 2:
        reasons.append("insufficient_repository_variation")
    if len({t["scenario"] for t in routine}) < 2:
        reasons.append("insufficient_scenario_variation")
    if regressions in ("missing", "incomplete"):
        reasons.append(f"{regressions}_regression_evidence")
    return reasons


def preflight(lock, root):
    spec = lock["design"]
    check_roster(spec)
    check_lock(lock, root)
    routine = [t for t in spec["tasks"] if t["kind"] == "normal"]
    regressions = regression_status(lock, root)
    return dict(regression_evidence=regressions,
                limitations=design_limits(spec, routine, regressions),
                failed_checks=["safety_or_regression_failure"] if regressions == "failed" else [])


def check_reviews(lock, rows, path, published):
    """Compare against separately collected judgments. Never run a checker."""
    if path is None:
        require(published is None, "no review file for digest")
        return None
    raw = path.read_bytes()
    sha = hashlib.sha256(raw).hexdigest()
    require(sha == published, "wrong or missing independent review digest")
    items = [json.loads(line, object_pairs_hook=unique_keys)
             for line in raw.decode("utf-8-sig").splitlines()]
    require(len(items) == len(rows), "incomplete or extra reviews")
    tasks = {t["id"]: t for t in lock["design"]["tasks"]}
    fields = ("commands",) + usage_fields(lock["design"])
    for review, row in zip(items, rows):
        task = tasks[row["task"]]
        slot = row["slot"]
        check_clock(lock["design"], row)
        expected = {k: row[k] for k in (
            "sha256", "slot", "task", "repeat", "arm", "session", "elapsed_ms",
            "status", "first_ok", "used", "violations",
        )}
        expected.update(
            observed_cache=task["cache"],
            source_sha256=lock["files"][task["source"]],
            checker_sha256=lock["files"][task["checker"]],
            arm_sha256=lock["files"][lock["design"]["arms"][row["arm"]]],
        )
        require(isinstance(review, dict), f"invalid review at slot {slot}")
        if lock["design"].get("protocol") == DIRECT_PROTOCOL:
            expected.update({k: row[k] for k in CLOCK_FIELDS})
        else:
            require(not any(k in review for k in CLOCK_FIELDS), f"unexpected v2 clock at slot {slot}")
        if "protocol" in review:
            expected["protocol"] = lock["design"].get("protocol")
        if lock["design"]["mode"] in ("preselection", "holdout") or "prompt_sha256" in review:
            expected["prompt_sha256"] = lock["files"][task["prompt"]]
        if "startup_ms" in row:
            expected["startup_ms"] = row["startup_ms"]
        else:
            require("startup_ms" not in review, f"review mismatch at slot {slot} for startup_ms")
        for key, value in expected.items():
            require(key in review and canonical(review[key]) == canonical(value),
                    f"review mismatch at slot {slot} for {key}")
        evidence = review.get("evidence_sha256")
        require(sha256_hex(evidence), f"invalid evidence digest at slot {slot}")
        for key in fields:
            require(canonical(review.get(key)) == canonical(row.get(key)),
                    f"review mismatch at slot {slot} for {key}")
    return sha


def timing_key(summary, arm):
    item = summary[arm]
    return Fraction(item["total_ms"], item["correct"]), -item["correct"], arm


def leader(summary, controls):
    # Each retained block contains all arms, so correct counts break
    # speed ties in the same order as accuracy. Never mix per-task wins.
    return min((arm for arm in controls if summary[arm] and summary[arm]["correct"]),
               key=lambda arm: timing_key(summary, arm), default=None)


def native_condition(spec, normal, scenarios, rival, comparison):
    """Preserve the host constraints without entering the host in product rankings."""
    candidate, native = spec["candidate"], spec["native"]
    host = normal[native]
    required = bool(host and host["correct"] and (
        rival is None or timing_key(normal, native) < timing_key(normal, rival)))
    slower, undefined = {}, []
    for name, arms in scenarios.items():
        saving = comparison["scenario_savings_pct"][name]
        if saving is None:
            undefined.append(name)
        elif not saved_at_least(arms[candidate], arms[native], 0):
            slower[name] = dict(slowdown_pct=-saving, within_limit=saved_at_least(
                arms[candidate], arms[native], MIN_SCENARIO_SAVINGS_PCT))
    return dict(required=required, comparison=comparison, slower_scenarios=slower,
                undefined_scenarios=undefined, combined_scenario_count_within_limit=None)


def preselection(spec, normal, edge, violations, limits):
    """Report raw observations even when no selection can be recommended."""
    def exclude(arm):
        reasons = ["safety_violation"] if violations[arm] else []
        for kind, summary in (("normal", normal[arm]), ("edge", edge[arm])):
            if not summary or summary["correct"] < spec["minimum_correct"][kind]:
                reasons.append(f"below_minimum:{kind}")
        return reasons

    exclusions = {arm: exclude(arm) for arm in spec["competitors"]}
    eligible = [arm for arm, reasons in exclusions.items() if not reasons]
    qualified = leader(normal, eligible)
    result = dict(minimum_correct=spec["minimum_correct"], exclusions=exclusions,
                  fastest_eligible=qualified, fastest_eligible_competitor=qualified,
                  recommended_control=None)
    if direct_track(spec):
        result["candidate_exclusions"] = exclude(spec["candidate"])
        if spec["protocol"] == DIRECT_PROTOCOL and not limits and not result["candidate_exclusions"]:
            result["recommended_control"] = qualified
    return result


def report(lock, rows, root, expected=None, reviews=None, reviews_sha256=None):
    check_lock(lock, root, expected)
    spec, budget = lock["design"], lock["design"]["budget"]
    candidate = spec["candidate"]
    kept, interrupted = collect(lock, rows)
    reviewed = check_reviews(lock, rows, reviews, reviews_sha256)
    missing_costs = sum(r.get("cost_microusd") is None for r in rows)
    known_spend = sum(r.get("cost_microusd") or 0 for r in rows)
    violations_by_arm = {arm: Counter() for arm in spec["arms"]}
    for row in rows:
        violations_by_arm[row["arm"]].update(row["violations"])
    violations = violations_by_arm[candidate]
    regressions = regression_status(lock, root)

    def by_arm(subset, aggregate=summarize):
        return {arm: aggregate([r for r in subset if r["arm"] == arm]) for arm in spec["arms"]}

    primary = [r for r in kept if r["info"]["kind"] == "normal"]
    normal = by_arm(primary)
    edge = by_arm([r for r in kept if r["info"]["kind"] == "edge"])
    strata = defaultdict(list)
    for row in kept:
        info = row["info"]
        strata[(info["kind"], info["language"], info["cache"])].append(row)
    limits = []
    if not expected:
        limits.append("no_independent_digest")
    if reviewed is None:
        limits.append("missing_independent_reviews")
    if interrupted:
        limits.append("interrupted_blocks")
    if known_spend > budget["max_cost_microusd"]:
        limits.append("spend_over_budget")
    if any((r.get("tokens") or 0) > budget["max_tokens"] for r in rows):
        limits.append("token_cap_exceeded")
    competitors = spec["competitors"]
    rival = leader(normal, competitors)
    common = dict(
        mode=spec["mode"], sha256=lock["sha256"], host=spec["host"], workflow=spec["workflow"],
        model=spec["model"], candidate=candidate, native=spec["native"], draws=lock["draws"],
        tasks=len(spec["tasks"]), sessions=len(rows), retained_sessions=len(kept),
        excluded_task_repeats=interrupted, interruptions=dict(Counter(
            r["status"] for r in rows if r["status"] in INTERRUPTIONS
        )),
        startup_all_by_arm=by_arm(rows, summarize_startup),
        ceilings=lock["ceilings"], known_cost_microusd=(
            known_spend if missing_costs < len(rows) else None
        ), missing_costs=missing_costs,
        missing_tokens=sum(r.get("tokens") is None for r in rows),
        billing_complete=not missing_costs, normal=normal, edge=edge,
        strata=[dict(kind=k, language=l, cache=c, arms=by_arm(s))
                for (k, l, c), s in sorted(strata.items())],
        fastest_observed=rival, competitors=competitors, fastest_competitor=rival,
        reviews_sha256=reviewed, regression_evidence=regressions,
        candidate_violations=dict(violations), violations_by_arm=violations_by_arm,
    )
    reasons = design_limits(spec, [r["info"] for r in primary], regressions)
    if direct_track(spec):
        common["protocol"] = spec["protocol"]
        if spec["protocol"] == DIRECT_PROTOCOL:
            common["clock_all_by_arm"] = by_arm(rows, lambda group: {
                k: sum(row[k] for row in group) for k in CLOCK_FIELDS
            })
        fields = usage_fields(spec)
        if any(row.get(k) is None for row in rows for k in fields):
            limits.append("incomplete_paid_usage")
        if any(row["status"] == "ok" and any(row.get(k) == 0 for k in fields) for row in rows):
            limits.append("invalid_success_usage")
        for field, reason in DIRECT_LIMITS.items():
            if any((row.get(field) or 0) > DIRECT_SETTINGS["max_" + field] for row in rows):
                limits.append(reason)
    elif budget["max_cost_microusd"] and (missing_costs or common["missing_tokens"]):
        limits.append("incomplete_paid_usage")
    if spec["mode"] == "preselection":
        if violations or regressions == "failed":
            limits.append("safety_or_regression_failure")
        # A preselection is never a holdout. Other missing evidence still
        # prevents handing a control to a subsequent direct API study.
        blockers = [r for r in reasons if r != "not_real_holdout"]
        selection = preselection(spec, normal, edge, violations_by_arm, limits + blockers)
        limits.extend("candidate_" + r for r in selection.get("candidate_exclusions", []))
        if selection["fastest_eligible"] is None:
            limits.append("no_eligible_control")
        return dict(common, preselection=selection,
                    limitations=reasons + limits,
                    primary_gate="blocked" if violations or regressions == "failed" else "preliminary")

    batches = sorted({task["batch"] for task in spec["tasks"]})
    # Keep even a scenario with no retained blocks visible and undefined.
    planned = {t["scenario"] for t in spec["tasks"] if t["kind"] == "normal"}
    scenarios = {name: by_arm([r for r in primary if r["info"]["scenario"] == name])
                 for name in sorted(planned)}

    def comparison(arm):
        return compare(primary, candidate, arm, batches, scenarios, spec["seed"])

    comparisons = {arm: comparison(arm) for arm in competitors}
    leaders = {name: leader(summary, competitors) for name, summary in scenarios.items()}
    required = sorted({spec["preselected"], rival} - {None})
    native = spec["native"]
    host = native_condition(spec, normal, scenarios, rival, comparison(native))
    checks = {arm: comparisons[arm] for arm in required}
    if host["required"]:
        checks[native] = host["comparison"]
    reasons.extend(limits)
    # Never drop a faster measured arm after the fact to award a pass.
    reasons.extend(f"control_violation:{arm}" for arm in sorted(comparisons) if violations_by_arm[arm])
    if violations_by_arm[native]:
        reasons.append("native_violation")
    if not rival or any(not data["checks"] for data in checks.values()):
        reasons.append("undefined_comparison")
    if not rival or None in leaders.values():
        reasons.append("undefined_competitor_comparison")
    # Identical sampled outcomes provide no estimate of rare regressions.
    # Do not certify the quality margin from a point interval.
    for arm, data in checks.items():
        bounds = data["quality_ci95_pp"]
        if bounds and bounds[0] == bounds[1]:
            reasons.append(f"degenerate_quality_interval:{arm}")

    failed = [f"{arm}:{key}" for arm, data in checks.items()
              for key, value in data["checks"].items() if not value]
    # Each specialist can set the product floor even if another product wins overall.
    slower = {}
    undefined = []
    for name, arm in leaders.items():
        if arm is None or any(comparisons[control]["scenario_savings_pct"][name] is None
                              for control in required):
            undefined.append(name)
        # Preserve the observed leader even if another required arm was unscorable.
        if arm is None or comparisons[arm]["scenario_savings_pct"][name] is None:
            continue
        a, b = scenarios[name][candidate], scenarios[name][arm]
        if not saved_at_least(a, b, 0):
            within = saved_at_least(a, b, MIN_SCENARIO_SAVINGS_PCT)
            slower[name] = dict(control=arm, slowdown_pct=-comparisons[arm]["scenario_savings_pct"][name],
                                within_limit=within)
            if not within and arm not in required:
                failed.append(f"{arm}:scenario_floor:{name}")
    # Keep the original study-wide allowance. A loss against both the host
    # and a product counts once, but does not give the host a product rank.
    if not host["required"]:
        failed.extend(f"{native}:scenario_floor:{name}"
                      for name, loss in host["slower_scenarios"].items() if not loss["within_limit"])
    count_ok = None
    if scenarios and not undefined:
        allowed = lock["savings_policy"]["max_slower_scenarios"]
        count_ok = len(slower) <= allowed
        if not count_ok:
            failed.append("too_many_slower_scenarios")
        if not host["required"] or not host["undefined_scenarios"]:
            combined = len(slower.keys() | host["slower_scenarios"].keys()) <= allowed
            host["combined_scenario_count_within_limit"] = combined
            if count_ok and not combined:
                failed.append("native_and_product_scenario_limit")
    if violations or regressions == "failed":
        failed.append("safety_or_regression_failure")
    decision = decide(spec["mode"] == "synthetic", violations or regressions == "failed",
                      reasons, failed)
    return dict(
        common, preselected=spec["preselected"], savings_policy=lock["savings_policy"],
        scenarios=scenarios,
        comparisons=comparisons, required_controls=required, scenario_leaders=leaders,
        scenario_competitors=leaders, native_condition=host,
        slower_scenarios=slower, undefined_scenarios=undefined, scenario_count_within_limit=count_ok,
        limitations=reasons, failed_checks=failed, primary_gate=decision,
    )


def decide(synthetic, blocked, limitations, failed):
    if synthetic:
        return "synthetic_only"
    if blocked:
        return "blocked"
    if limitations:
        return "preliminary"
    return "not_met" if failed else "met"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    prepare = commands.add_parser("freeze")
    prepare.add_argument("design", type=Path)
    prepare.add_argument("lock", type=Path)
    order = commands.add_parser("schedule")
    order.add_argument("lock", type=Path)
    order.add_argument("matrix", type=Path)
    score = commands.add_parser("report")
    score.add_argument("lock", type=Path)
    score.add_argument("results", type=Path)
    score.add_argument("--expected-sha256", help="previously recorded freeze digest")
    score.add_argument("--reviews", type=Path, help="independent per-session reviews (JSONL)")
    score.add_argument("--reviews-sha256", help="digest supplied by the independent reviewer")
    args = parser.parse_args()
    root = args.lock.parent
    if args.command == "freeze":
        require(root.resolve() == args.design.parent.resolve(), "place lock next to design")
        lock = freeze(load(args.design), root)
        with args.lock.open("x", encoding="utf8") as stream:
            json.dump(lock, stream, indent=2)
        print(lock["sha256"])
    elif args.command == "schedule":
        lock = load(args.lock)
        checks = preflight(lock, root)
        with args.matrix.open("x", encoding="utf8") as stream:
            for slot in lock["schedule"]:
                print(json.dumps(dict(slot, sha256=lock["sha256"])), file=stream)
        print(json.dumps(dict(mode=lock["design"]["mode"], ceilings=lock["ceilings"],
                              preflight=checks)))
    else:
        with args.results.open(encoding="utf-8-sig") as stream:
            rows = [json.loads(line, object_pairs_hook=unique_keys) for line in stream]
        result = report(load(args.lock), rows, root, args.expected_sha256,
                        args.reviews, args.reviews_sha256)
        print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, TypeError) as error:
        sys.exit(f"Invalid trial: {error}")
