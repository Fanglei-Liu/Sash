"""Paired, warm-cache CLI timings on one synthetic rename. Python 3.9+.

Run: python paired_recheck.py PATH_TO_SASH --pairs 20 --warmups 3 --seed 417
Writes one redacted JSON document to stdout. A failed check aborts the run.
Only the initial finds save snapshots. Both verification arms reuse the same
pre-edit ID for each scope and always pass --no-store --json.
"""

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import subprocess
import sys
import tempfile
from time import perf_counter_ns


SCOPES = ("tracked", "directory")
FILES = 48
CHANGED = 8
EXPECT = ("absent", "present")
CONFIRMED = (0, CHANGED)


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def isolated_env(folder):
    # Sash removes GIT_* variables before invoking Git. Isolate the home
    # directories too, without changing any settings in the caller's process.
    home = folder / "profile"
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(
        HOME=str(home), USERPROFILE=str(home), XDG_CONFIG_HOME=str(home),
        APPDATA=str(home), LOCALAPPDATA=str(home), SASH_STATE_DIR=str(folder / "state"),
        GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0",
    )
    if os.name == "nt":
        env.update(HOMEDRIVE=home.drive, HOMEPATH=str(home)[len(home.drive):])
    return env


def corpus(repo, files=FILES):
    """One literal reference in each of eight files. Other lines are ordinary UTF-8."""
    edits = {}
    size = 0
    for i in range(files):
        path = repo / (f"文档/设置 [{i:02}].txt" if i % 2 else f"src/module {i:02}.txt")
        path.parent.mkdir(exist_ok=True)
        lines = [f"module_{i:02}.setting_{j:02} = value_{j:02}" for j in range(32)]
        if i < CHANGED:
            lines[3 * i] = "配置项 = OLD_FLAG" if i % 2 else "setting = OLD_FLAG"
        raw = ("\r\n".join(lines) + "\r\n").encode("utf8")
        path.write_bytes(raw)
        size += len(raw)
        if i < CHANGED:
            edits[path] = raw.replace(b"OLD_FLAG", b"NEW_FLAG")
    return edits, size


def invoke(cwd, env, argv):
    start = perf_counter_ns()
    proc = subprocess.run(
        argv, cwd=cwd, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=30
    )
    elapsed = perf_counter_ns() - start
    require(proc.returncode == 0, f"unexpected subprocess exit {proc.returncode}")
    return elapsed, proc.stdout


def snapshot(exe, repo, env, scope):
    _, raw = invoke(repo, env, [exe, "find", "OLD_FLAG", "--also", "NEW_FLAG",
                               "--scope", scope, "--json"])
    data = json.loads(raw)
    require(data["verdict"] == "observed" and data["complete"] is True, "incomplete baseline")
    require(data["counts"] == [CHANGED, 0] and data["files_read"] == FILES, "bad fixture")
    require(data["query"]["scope"] == scope, "scope mismatch")
    require(isinstance(data["id"], str) and data["id"], "baseline not persisted")
    return data["id"]


def validate(raw, baseline, pattern):
    data = json.loads(raw)
    require(data["baseline_id"] == baseline and data["id"] is None, "wrong result ID")
    require(data["complete"] is True and data["verdict"] == "passed", "verification failed")
    require(data["files_read"] == FILES and not data["issues"], "incomplete file coverage")
    if pattern is None:
        checks = data["checks"]
        require(isinstance(checks, list) and len(checks) == 2, "missing joint assertions")
        key = "pattern"
    else:
        checks = [data]
        key = "baseline_pattern"
    seen = set()
    for check in checks:
        i = check[key]
        require(type(i) is int and i in (0, 1) and i not in seen, "wrong pattern index")
        require(pattern is None or i == pattern, "wrong single assertion")
        require(check["expect"] == EXPECT[i], "changed expectation")
        require(type(check["confirmed"]) is int and check["confirmed"] == CONFIRMED[i],
                "wrong confirmed count")
        require(check["verdict"] == "passed" and check.get("complete", data["complete"]) is True,
                "incomplete or incorrect assertion")
        seen.add(i)


def pair(exe, repo, env, baseline, first):
    def command(*args):
        return [exe, "verify", baseline, *args, "--no-store", "--json"]

    argv = {
        0: command("--pattern", "0", "--expect", "absent"),
        1: command("--pattern", "1", "--expect", "present"),
        None: command("--expect-all", "absent,present"),
    }
    order = (0, 1, None) if first == "separate" else (None, 0, 1)
    # Capture output inside the timer. Parse and check after all three calls.
    calls = {index: invoke(repo, env, argv[index]) for index in order}
    for index, (_, output) in calls.items():
        validate(output, baseline, index)
    left, right, joint = (calls[k][0] for k in (0, 1, None))
    separate = left + right
    return dict(first=first, absent_ns=left, present_ns=right, separate_ns=separate,
                joint_ns=joint, saved_ns=separate - joint,
                reduction_pct=100 * (separate - joint) / separate)


def schedule(count, rng):
    """Balance AB and BA within each scope, then shuffle intact pairs."""
    slots = []
    for scope in SCOPES:
        arms = ["separate", "joint"]
        order = arms * (count // 2)
        if count % 2:
            order.append(rng.choice(arms))
        slots.extend((scope, first) for first in order)
    rng.shuffle(slots)
    return slots


def summarize(rows):
    def distribution(key):
        values = sorted(r[key] for r in rows)
        return dict(median=median(values), p95=values[math.ceil(.95 * len(rows)) - 1])

    separate = sum(r["separate_ns"] for r in rows)
    saved = sum(r["saved_ns"] for r in rows)
    return dict(
        pairs=len(rows),
        separate_first=sum(r["first"] == "separate" for r in rows),
        separate_ns=distribution("separate_ns"),
        joint_ns=distribution("joint_ns"),
        paired_saved_ns=distribution("saved_ns"),
        paired_reduction_pct=distribution("reduction_pct"),
        aggregate_reduction_pct=100 * saved / separate,
        joint_faster_pairs=sum(r["saved_ns"] > 0 for r in rows),
        ties=sum(r["saved_ns"] == 0 for r in rows),
    )


def run(exe, git, folder, args):
    env = isolated_env(folder)
    repo = folder / "worktree"
    repo.mkdir()
    invoke(repo, env, [git, "init", "--quiet", "--template="])
    edits, size = corpus(repo)
    invoke(repo, env, [git, "add", "--force", "--", "."])
    baselines = {scope: snapshot(exe, repo, env, scope) for scope in SCOPES}
    for path, raw in edits.items():
        path.write_bytes(raw)

    rng = random.Random(args.seed)
    runs = []
    for phase, count in (("warmup", args.warmups), ("sample", args.pairs)):
        for scope, first in schedule(count, rng):
            row = pair(exe, repo, env, baselines[scope], first)
            runs.append(dict(slot=len(runs) + 1, phase=phase, scope=scope, **row))
    return dict(
        schema=1, experiment="synthetic_literal_rename", seed=args.seed,
        os=platform.system(), os_release=platform.release(), machine=platform.machine(),
        python=platform.python_version(), executable_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
        script_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        files=FILES, bytes=size, edited=CHANGED, expected_confirmed=CONFIRMED,
        warmups_per_scope=args.warmups, pairs_per_scope=args.pairs,
        timing="Warm filesystem, fresh CLI processes. Sum of captured subprocess wall ns. "
               "Setup, initial find, edits and Python JSON checks excluded. Nearest-rank p95.",
        scope_of_claim="One synthetic fixture. No model calls, agent outcomes or cost estimates.",
        summary={scope: summarize([r for r in runs if r["phase"] == "sample" and r["scope"] == scope])
                 for scope in SCOPES},
        runs=runs,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path, help="path to the built Sash executable")
    parser.add_argument("--pairs", type=int, default=20, help="measured pairs per scope")
    parser.add_argument("--warmups", type=int, default=3, help="unscored pairs per scope")
    parser.add_argument("--seed", type=int, default=417)
    args = parser.parse_args()
    if args.warmups < 1 or args.pairs < 1:
        parser.error("--warmups and --pairs must both be positive")
    exe = args.sash.resolve()
    git = shutil.which("git")
    if not exe.is_file() or not git:
        parser.error("a Sash binary and Git on PATH are required")
    with tempfile.TemporaryDirectory(prefix="sash-paired-") as temp:
        result = run(exe, Path(git).resolve(), Path(temp).resolve(), args)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.TimeoutExpired, ValueError, KeyError, TypeError) as error:
        # Never echo a subprocess command, snapshot ID, local path or raw child output.
        reason = str(error) if type(error) is ValueError else type(error).__name__
        sys.exit(f"Paired check aborted: {reason}")
