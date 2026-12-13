"""Compare an optimized Python + Git helper with Sash on a static UTF-8 edit.

Run python -B evals/exact_control.py PATH_TO_SASH --pairs 20 --warmups 2 --sizes 48 768
Each arm uses two fresh processes. Changes and independent grading are untimed.
"""

import argparse
import json
import os
from pathlib import Path
import platform
import random
import shutil
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from paired_recheck import CHANGED, invoke, require
from strict_recheck import ARMS, Fixture, canonical, file_hash, schedule, summarize

HERE = Path(__file__).resolve().parent
HELPER = HERE / "python_exact.py"


def launch(fixture, env, argv, expected=0):
    start = perf_counter_ns()
    proc = subprocess.run(argv, cwd=fixture.repo, env=env, capture_output=True,
                          stdin=subprocess.DEVNULL, timeout=30)
    elapsed = perf_counter_ns() - start
    require(proc.returncode == expected and not proc.stderr, "wrong exit or diagnostic")
    return json.loads(proc.stdout), elapsed, len(proc.stdout)


def staged(fixture, git):
    return invoke(fixture.repo, fixture.env, [git, "ls-files", "--stage", "-z"])[1]


def check_verify(fixture, request, content="passed", index="passed", lost_edits=0):
    env, argv, key = request
    failed = "failed" in (content, index)
    data, elapsed, size = launch(fixture, env, argv, int(failed))
    if key is not None:
        require(data["baseline_id"] == key and data["id"] and data["complete"] is True
                and data["cli_exit"] == int(failed) and not data["issues"]
                and data["observation"] == "rechecked"
                and data.get("compact", False) == (not failed), "bad Sash result")
        replacement = data["replacement"]
        require(replacement["checked_files"] == fixture.files and replacement["complete"] is True
                and replacement["unavailable_count"] == 0
                and replacement["mismatch_count"] == int(content == "failed")
                and replacement["baseline_files_read"] == fixture.files
                and replacement["confirmed_counts"] == [0, CHANGED]
                and replacement["original_occurrences"] == CHANGED
                and replacement["verified_replacements"] == CHANGED - lost_edits,
                "wrong verified coverage")
        exact, same = replacement["verdict"], data["index_entries"]["verdict"]
    else:
        exact, same = data["replacement"], data["index"]
    require(data["files_read"] == fixture.files and data["counts"] == [0, CHANGED]
            and data["verdict"] == ("failed" if failed else "passed")
            and exact == content and same == index, "wrong replacement or staged verdict")
    return elapsed, size


def measure(fixture, git, exe, slot, arm):
    for path, raw in fixture.original.items():
        path.write_bytes(raw)
    state = fixture.folder / f"{arm}-{slot}"
    env = dict(fixture.env, SASH_STATE_DIR=str(state))
    python = [sys.executable, "-I", "-S", "-B", HELPER, git]
    if arm == "baseline":
        argv = [*python, "find", state]
    else:
        argv = [exe, "find", "OLD_FLAG", "--also", "NEW_FLAG", "--scope", "working", "--compact"]
    data, find_ns, find_bytes = launch(fixture, env, argv)
    require(data["files_read"] == fixture.files and data["counts"] == [CHANGED, 0]
            and data["verdict"] == "observed", "wrong discovery or counts")
    if arm == "baseline":
        hits = data["hits"]
        request = env, [*python, "verify", state], None
    else:
        key = data["id"]
        require(isinstance(key, str) and key and data["complete"] is True and not data["issues"]
                and data["query"]["scope"] == "working" and data["boundary"] == "git_root"
                and data["capture_complete"] is True and not data["has_more"]
                and data["compact"] is True and data["cli_exit"] == 0, "incomplete Sash result")
        hits = [location(hit) for hit in data["hits"]]
        request = env, [exe, "verify", key, "--exact-replacement", "--same-index", "--compact"], key
    require(canonical(hits) == canonical(sorted(map(location, fixture.hits[0].values()))),
            "incorrect edit locations")
    for path, raw in fixture.edited.items():
        path.write_bytes(raw)
    verify_ns, verify_bytes = check_verify(fixture, request)
    return dict(find_ns=find_ns, verify_ns=verify_ns, total_ns=find_ns + verify_ns,
                find_bytes=find_bytes, verify_bytes=verify_bytes), request


def location(hit):
    return [hit[key] for key in ("path", "line", "column", "pattern", "text")]


def check_faults(fixture, git, requests):
    # None of the faults change the expected literal counts. Each must fail
    # its own assertion while the other assertion continues to pass.
    other = fixture.repo / "src" / "module 08.txt"
    clean = other.read_bytes()
    other.write_bytes(clean.replace(b"\r\n", b"\n", 1))
    for request in requests.values():
        check_verify(fixture, request, content="failed")
    other.write_bytes(clean)
    # Move an untracked reference within its file without changing counts.
    changed = fixture.repo / "src" / "module 04.txt"
    edited = fixture.edited[changed]
    require(b"NEW_FLAG" in edited and b"value_00" in edited, "wrong fault target")
    moved = edited.replace(b"NEW_FLAG", b"value_00").replace(b"value_00", b"NEW_FLAG", 1)
    require(moved != edited and moved.count(b"NEW_FLAG") == 1, "wrong fault mutation")
    changed.write_bytes(moved)
    for request in requests.values():
        check_verify(fixture, request, content="failed", lost_edits=1)
    changed.write_bytes(edited)
    invoke(fixture.repo, fixture.env, [git, "add", "--", "src/module 00.txt"])
    for request in requests.values():
        check_verify(fixture, request, index="failed")


def run(args, git, folder):
    exe = args.sash.resolve(strict=True)
    sources = dict(sash=exe, helper=HELPER, driver=Path(__file__),
                   fixture=HERE / "paired_recheck.py", strict=HERE / "strict_recheck.py")
    hashes = {k: file_hash(v) for k, v in sources.items()}
    fixtures = {n: Fixture(folder / str(n), git, n, "working") for n in args.sizes}
    for f in fixtures.values():
        f.env["PATH"] = str(git.parent) + os.pathsep + f.env.get("PATH", "")
    stages = {n: staged(f, git) for n, f in fixtures.items()}
    requests = {n: {} for n in args.sizes}
    rng = random.Random(args.seed)
    rows = []
    for phase, count in (("warmup", args.warmups), ("sample", args.pairs)):
        for size, first in schedule(args.sizes, count, rng):
            f = fixtures[size]
            row = dict(slot=len(rows) + 1, phase=phase, files=size, first=first)
            for arm in (ARMS if first == "baseline" else reversed(ARMS)):
                row[arm], requests[size][arm] = measure(f, git, exe, row["slot"], arm)
                require(staged(f, git) == stages[size], "staged entries changed")
            rows.append(row)
    for n, f in fixtures.items():
        check_faults(f, git, requests[n])
    require({k: file_hash(v) for k, v in sources.items()} == hashes, "build or control changed")
    return dict(
        schema=1, experiment="static_utf8_exact_rename", seed=args.seed,
        os=platform.system(), os_release=platform.release(), machine=platform.machine(),
        python=platform.python_version(), pairs_per_size=args.pairs, warmups_per_size=args.warmups,
        git=subprocess.check_output([git, "--version"]).decode().strip(),
        sha256=hashes, scope="working", edits=CHANGED, untracked_edits=CHANGED // 2,
        baseline="Python -I -S helper and Git, one listing and read per call on a static tree",
        candidate="Sash compact find and exact replacement with unchanged staged entries",
        timing="Fresh process wall ns including raw stdout. Edits, grading and fault checks excluded.",
        fault_checks=["unrelated_crlf_change", "moved_untracked_reference", "staged_edit_only"],
        summary={n: dict(bytes=f.size, **summarize([
                     r for r in rows if r["phase"] == "sample" and r["files"] == n]))
                 for n, f in fixtures.items()}, runs=rows,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path)
    parser.add_argument("--sizes", type=int, nargs="+", default=[48, 768], choices=[48, 768])
    parser.add_argument("--pairs", type=int, default=20)
    parser.add_argument("--warmups", type=int, default=2)
    parser.add_argument("--seed", type=int, default=417)
    args = parser.parse_args()
    git = shutil.which("git")
    if not git or args.warmups < 0 or args.pairs < 1 or len(set(args.sizes)) != len(args.sizes):
        parser.error("need Git, distinct sizes, positive pairs and nonnegative warmups")
    with tempfile.TemporaryDirectory(prefix="sash-control-") as temp:
        result = run(args, Path(git).resolve(), Path(temp).resolve())
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError) as error:
        reason = str(error) if type(error) is ValueError else type(error).__name__
        sys.exit(f"Exact control aborted: {reason}")
