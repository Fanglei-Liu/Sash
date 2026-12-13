"""Compare two equally built Sash binaries on the bundled synthetic rename.

Python 3.9+. Example: python strict_recheck.py BASELINE CANDIDATE --sizes 48 768
Run both builds with the same toolchain, profile, target and feature flags.
Only a complete, evidence-equivalent experiment prints a report.
"""

import argparse
import hashlib
import json
import math
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import subprocess
import sys
import tempfile

from paired_recheck import CHANGED, corpus, invoke, isolated_env, require


ARMS = ("baseline", "candidate")
TERMS = ("OLD_FLAG", "NEW_FLAG")
VOLATILE = {"started_ms", "ended_ms", "id", "baseline_id"}


def canonical(data):
    return json.dumps(data, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def file_hash(path):
    h = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def evidence(repo, contents, index):
    """Derive the expected excerpt and positions directly from known file bytes."""
    needle = TERMS[index].encode()
    hits = {}
    for path, raw in contents.items():
        require(raw.count(needle) == 1 and TERMS[1 - index].encode() not in raw,
                "unexpected fixture references")
        start = raw.index(needle)
        row = raw.count(b"\n", 0, start)
        prefix = raw[raw.rfind(b"\n", 0, start) + 1:start]
        name = path.relative_to(repo).as_posix()
        hits[name] = dict(
            path=name, pattern=index, line=row + 1, column=len(prefix.decode()) + 1,
            byte_start=start, byte_end=start + len(needle), text=raw.splitlines()[row].decode(),
            sha256=hashlib.sha256(raw).hexdigest(), encoding="utf-8", clipped=False,
            before=[], after=[],
        )
    return hits


class Fixture:
    def __init__(self, folder, git, files, scope):
        folder.mkdir()
        self.folder = folder
        self.files = files
        self.scope = scope
        self.env = isolated_env(folder)
        self.repo = folder / "worktree"
        self.repo.mkdir()
        invoke(self.repo, self.env, [git, "init", "--quiet", "--template="])
        self.edited, self.size = corpus(self.repo, files=files)
        self.original = {path: path.read_bytes() for path in self.edited}
        require(len(self.original) == CHANGED == 8, "expected exactly eight edits")
        self.hits = [evidence(self.repo, contents, i)
                     for i, contents in enumerate((self.original, self.edited))]
        # Leave the final four edits out of the index in working scope.
        # Literal pathspecs protect the bracketed names in the corpus.
        new = list(self.hits[0])[CHANGED // 2:] if scope == "working" else []
        exclusions = [f":(exclude,literal){name}" for name in new]
        invoke(self.repo, self.env, [git, "add", "--force", "--", ".", *exclusions])
        if scope == "working":
            # Use a repository-local rule outside the measured file set.
            exclude = self.repo / ".git" / "info" / "exclude"
            exclude.parent.mkdir(exist_ok=True)
            exclude.write_bytes(b"/ignored.txt\n")
            (self.repo / "ignored.txt").write_bytes(b"OLD_FLAG\nNEW_FLAG\n")
            _, raw = invoke(self.repo, self.env,
                            [git, "ls-files", "-z", "--others", "--exclude-standard"])
            require(raw.decode().split("\0") == sorted(new) + [""], "wrong untracked fixture")
        _, raw = invoke(self.repo, self.env, [git, "ls-files", "-z", "--cached"])
        tracked = raw.decode().split("\0")[:-1]
        require(len(tracked) == files - len(new) and set(self.hits[0]) - set(new) <= set(tracked),
                "wrong tracked fixture")

    def check(self, data, index):
        expected = dict(
            files_read=self.files, complete=True, issues=[], issue_count=0, issues_truncated=False,
            observation="rechecked" if index else "single_pass",
            total=CHANGED, counts=[0, CHANGED] if index else [CHANGED, 0],
            retained=CHANGED, capture_complete=True, has_more=False,
            verdict="passed" if index else "observed",
        )
        for key, value in expected.items():
            require(canonical(data[key]) == canonical(value), f"wrong {key}")
        query = data["query"]
        require(query["scope"] == self.scope and query["query"] == TERMS[0]
                and query["also"] == [TERMS[1]] and query["regex"] is False, "wrong query")
        hits = self.hits[index]
        require(canonical(data["hits"]) == canonical([hits[name] for name in sorted(hits)]),
                "wrong hit order, coordinates, text or content hash")
        if index:
            checks = []
            for i, expect in enumerate(("absent", "present")):
                delta = dict(removed=0 if i else CHANGED, remaining=0,
                             added=CHANGED if i else 0, changed_paths=CHANGED)
                checks.append(dict(pattern=i, expect=expect, confirmed=CHANGED if i else 0,
                                   verdict="passed", delta=delta))
            require(canonical(data["checks"]) == canonical(checks), "wrong assertions or delta")
        return {k: v for k, v in data.items() if k not in VOLATILE}

    def measure(self, exe, slot, arm):
        state = self.folder / f"state-{slot}-{ARMS.index(arm)}"
        env = dict(self.env, SASH_STATE_DIR=str(state))
        for path, contents in self.original.items():
            path.write_bytes(contents)
        find_ns, raw = invoke(self.repo, env, [
            exe, "find", TERMS[0], "--also", TERMS[1], "--scope", self.scope, "--json",
        ])
        found = json.loads(raw)
        key = found["id"]
        require(isinstance(key, str) and key, "missing find ID")
        for path, contents in self.edited.items():
            path.write_bytes(contents)
        verify_ns, raw = invoke(self.repo, env, [
            exe, "verify", key, "--expect-all", "absent,present", "--no-store", "--json",
        ])
        verified = json.loads(raw)
        require(verified["baseline_id"] == key and verified["id"] is None, "wrong snapshot")
        normalized = canonical([self.check(found, 0), self.check(verified, 1)])
        return dict(find_ns=find_ns, verify_ns=verify_ns, total_ns=find_ns + verify_ns), normalized


def schedule(sizes, count, rng):
    slots = []
    for size in sizes:
        firsts = list(ARMS) * (count // 2)
        if count % 2:
            firsts.append(rng.choice(ARMS))
        slots.extend((size, first) for first in firsts)
    rng.shuffle(slots)
    return slots


def summarize(rows):
    def distribution(values):
        ordered = sorted(values)
        return dict(median=median(ordered), p95=ordered[math.ceil(.95 * len(ordered)) - 1])

    summary = dict(pairs=len(rows), baseline_first=sum(r["first"] == "baseline" for r in rows))
    for key in ("find_ns", "verify_ns", "total_ns"):
        old = [r["baseline"][key] for r in rows]
        new = [r["candidate"][key] for r in rows]
        saved = [a - b for a, b in zip(old, new)]
        summary[key] = dict(
            baseline=distribution(old), candidate=distribution(new), saved_ns=distribution(saved),
            paired_reduction_pct=distribution(100 * d / a for d, a in zip(saved, old)),
            aggregate_reduction_pct=100 * sum(saved) / sum(old),
            candidate_faster=sum(d > 0 for d in saved), ties=saved.count(0),
        )
    return summary


def run(args, git, folder):
    builds = {arm: getattr(args, arm).resolve(strict=True) for arm in ARMS}
    hashes = {arm: file_hash(path) for arm, path in builds.items()}
    fixtures = {n: Fixture(folder / str(n), git, n, args.scope) for n in args.sizes}
    rng = random.Random(args.seed)
    runs, digests = [], {}
    for phase, count in (("warmup", args.warmups), ("sample", args.pairs)):
        for size, first in schedule(args.sizes, count, rng):
            row = dict(slot=len(runs) + 1, files=size, first=first, phase=phase)
            outputs = {}
            for arm in (ARMS if first == ARMS[0] else reversed(ARMS)):
                row[arm], outputs[arm] = fixtures[size].measure(builds[arm], row["slot"], arm)
            require(outputs["baseline"] == outputs["candidate"], "build outputs differ")
            digest = hashlib.sha256(outputs["baseline"]).hexdigest()
            require(digests.setdefault(size, digest) == digest, "unstable evidence across pairs")
            old, new = (row[arm]["total_ns"] for arm in ARMS)
            row.update(saved_ns=old - new, reduction_pct=100 * (old - new) / old)
            runs.append(row)
    require(all(file_hash(path) == hashes[arm] for arm, path in builds.items()), "build changed")
    return dict(
        schema=1, experiment=f"synthetic_{args.scope}_literal_rename", seed=args.seed,
        scope=args.scope, untracked_edits=CHANGED // 2 if args.scope == "working" else 0,
        os=platform.system(), os_release=platform.release(), machine=platform.machine(),
        python=platform.python_version(), build_sha256=hashes,
        script_sha256=file_hash(Path(__file__)),
        fixture_script_sha256=file_hash(Path(__file__).with_name("paired_recheck.py")),
        pairs_per_size=args.pairs, warmups_per_size=args.warmups, edited=CHANGED,
        normalized_outcomes_sha256=digests, excluded_top_level_keys=sorted(VOLATILE),
        timing="Fresh CLI processes and isolated state on a warm filesystem. "
               "Captured find plus verify wall ns. Excludes edits, setup and Python checks. "
               "Summaries exclude warmups and use nearest-rank p95.",
        scope_of_claim="Synthetic Sash fixture only. Build flags must be matched externally.",
        summary={n: dict(bytes=fixture.size, **summarize([
            r for r in runs if r["phase"] == "sample" and r["files"] == n
        ])) for n, fixture in fixtures.items()},
        runs=runs,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--scope", choices=("tracked", "working"), default="tracked")
    parser.add_argument("--pairs", type=int, default=10)
    parser.add_argument("--warmups", type=int, default=2)
    parser.add_argument("--sizes", type=int, nargs="+", default=[48, 768])
    parser.add_argument("--seed", type=int, default=417)
    args = parser.parse_args()
    if args.pairs < 1 or args.warmups < 1:
        parser.error("pairs and warmups must be positive")
    if min(args.sizes) < CHANGED or max(args.sizes) > 40_000 or len(set(args.sizes)) != len(args.sizes):
        parser.error("sizes must be distinct and between 8 and 40000 files")
    git = shutil.which("git")
    if not git:
        parser.error("Git is required on PATH")
    with tempfile.TemporaryDirectory(prefix="sash-strict-") as temp:
        result = run(args, Path(git).resolve(), Path(temp).resolve())
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.TimeoutExpired, ValueError, TypeError, KeyError) as error:
        reason = str(error) if type(error) is ValueError else type(error).__name__
        sys.exit(f"Strict recheck aborted: {reason}")
