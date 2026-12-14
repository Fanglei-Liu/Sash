"""Check the Git index after stopping a working-tree edit on invalid UTF-8.

Run python -B evals/index_only.py PATH_TO_SASH NEW_OUTPUT.json
Both arms answer the same index question. Only the combined command also
checks the unedited worktree and saves an observation. No model or network.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns

from paired_recheck import CHANGED, corpus, isolated_env, require
from strict_recheck import file_hash


ARMS = ("combined", "index_only")
SIZES = (16, 256)
FLAGS = ("--compact", "--ascii-json")
BROKEN = "src/invalid-utf8.txt"
OUTSIDE = "excluded-marker.bin"
CANARY = "PRIVATE_FIXTURE_CONTENT"


def run(folder, exe, git, files, pairs, start):
    repo = folder / "repo"
    repo.mkdir(parents=True)
    env = isolated_env(folder)

    def command(argv, timed=False):
        before = perf_counter_ns() if timed else None
        p = subprocess.run(argv, cwd=repo, env=env, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=30)
        elapsed = perf_counter_ns() - before if timed else None
        return p, elapsed

    def git_call(*args):
        p, _ = command([git, "-c", "core.autocrlf=false", *args])
        require(p.returncode == 0, "Git fixture command failed")
        return p.stdout

    def index():
        return git_call("ls-files", "--stage", "-z")

    def contents():
        result = {}
        for parent, dirs, names in os.walk(repo):
            if Path(parent) == repo:
                dirs.remove(".git")
            for name in names:
                path = Path(parent) / name
                result[path.relative_to(repo)] = path.read_bytes()
        return result

    def cli(*args, timed=False):
        p, elapsed = command([exe, *args, *FLAGS], timed)
        require(not p.stderr and p.stdout.isascii(), "unexpected CLI stream")
        data = json.loads(p.stdout)
        require(data["cli_exit"] == p.returncode, "inconsistent CLI status")
        return data, elapsed, len(p.stdout)

    git_call("init", "--quiet", "--template=")
    hits, _ = corpus(repo, files)
    for path in hits:
        path.write_bytes(path.read_bytes().replace(b"OLD_FLAG", b"OLD_FLAG " + CANARY.encode()))
    git_call("add", "-f", "--", ".")
    # The malformed file is deliberately untracked. A tracked-only scan would miss it.
    (repo / BROKEN).write_bytes(b"\xff\x80" + CANARY.encode())
    (repo / OUTSIDE).write_bytes(b"OLD_FLAG " + CANARY.encode())
    original = contents()
    initial = index()
    require(len(original) == files + 2 and initial.count(b"\0") == files, "wrong fixture size")
    state = Path(env["SASH_STATE_DIR"]) / "results-v1"

    def gap(data):
        require(data["complete"] is False and data["files_read"] == files
                and data["counts"] == [CHANGED, 0] and data["issue_count"] == 1
                and data["issues"][0]["path"] == BROKEN
                and "invalid UTF-8" in data["issues"][0]["reason"], "unexpected coverage gap")

    base, _, _ = cli("find", "OLD_FLAG", "--also", "NEW_FLAG", "--scope", "working", "-g", "*.txt")
    gap(base)
    require(base["cli_exit"] == 2 and base["verdict"] == "observed" and base["boundary"] == "git_root"
            and base["baseline"]["index_ready"] is True and base["baseline"]["exact_ready"] is False
            and base["baseline"]["reason"] == "baseline_gap" and base["id"], "wrong baseline")
    require(any(CANARY in h["text"] for h in base["hits"]), "missing disclosure control")
    baseline = base["id"]
    record = state / f"{baseline}.json"
    saved = file_hash(record)
    require(contents() == original and index() == initial, "baseline altered fixture")

    def verify(arm, expected_index, timed):
        changed = expected_index != initial
        expected = "failed" if changed else "passed"
        reason = "staged_entries_changed" if changed else None
        prior = set(state.iterdir())
        extra = ("--exact-replacement",) if arm == "combined" else ()
        data, elapsed, size = cli("verify", baseline, *extra, "--same-index", timed=timed)
        require(data["baseline_id"] == baseline and data["index_entries"] ==
                dict(verdict=expected, reason=reason), "incorrect index evidence")
        if arm == "combined":
            gap(data)
            require(data["replacement"]["verdict"] in ("failed", "unknown")
                    and data["replacement"]["complete"] is False
                    and data["verdict"] == ("failed" if changed else data["replacement"]["verdict"])
                    and data["cli_exit"] == {"failed": 1, "unknown": 2}[data["verdict"]],
                    "unmade replacement must not pass")
            result_file = state / (data["id"] + ".json")
            require(result_file not in prior and set(state.iterdir()) == prior | {result_file},
                    "missing new worktree observation")
        else:
            allowed = {"schema_version", "kind", "worktree_checked", "baseline_id", "verdict",
                       "index_entries", "cli_exit", "compact", "id"}
            require(set(data) <= allowed and data["schema_version"] == 1 and data["kind"] == "index_only"
                    and isinstance(data.get("compact", False), bool)
                    and data["worktree_checked"] is False and data.get("id") is None
                    and data["verdict"] == expected and data["cli_exit"] == int(changed)
                    and set(state.iterdir()) == prior, "unexpected index-only report or save")
            text = json.dumps(data, ensure_ascii=False)
            require(all(s not in text for s in (CANARY, BROKEN, OUTSIDE, "OLD_FLAG", "NEW_FLAG")),
                    "index-only report disclosed fixture data")
        require(index() == expected_index and contents() == original and file_hash(record) == saved,
                "index, worktree or shared baseline drift")
        return dict(elapsed_ns=elapsed, stdout_bytes=size, cli_exit=data["cli_exit"],
                    verdict=data["verdict"], index_verdict=expected, index_reason=reason)

    rows = []
    for i in range(-1, pairs):
        order = ARMS if (i + start) % 2 == 0 else ARMS[::-1]
        rows.append(dict(phase="warmup" if i < 0 else "sample", order=order,
                         **{arm: verify(arm, initial, True) for arm in order}))
    # Stage an existing excluded file without changing any worktree bytes.
    git_call("add", "-f", "--", OUTSIDE)
    changed = index()
    require(changed != initial and changed.count(b"\0") == files + 1
            and b"\t" + OUTSIDE.encode() + b"\0" in changed, "negative control not staged")
    negative = {arm: verify(arm, changed, False) for arm in ARMS}
    summary = {}
    for arm in ARMS:
        samples = [r[arm] for r in rows if r["phase"] == "sample"]
        times = [r["elapsed_ns"] for r in samples]
        summary[arm] = dict(median_ns=median(times), total_ns=sum(times),
                            median_bytes=median(r["stdout_bytes"] for r in samples))
    return dict(valid_files=files, working_files=len(original), initial_index_entries=files,
                working_bytes=sum(map(len, original.values())), matches=CHANGED,
                summary=summary, runs=rows, staged_outside_filter=negative)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--seed", type=int, default=417)
    parser.add_argument("--pairs", type=int, default=6)
    args = parser.parse_args()
    git = shutil.which("git")
    if not git or args.output.exists() or not args.exe.is_file():
        parser.error("need Git, a Sash executable and a new output path")
    if args.pairs % 2 or not 2 <= args.pairs <= 40:
        parser.error("--pairs must be even and between 2 and 40")
    exe, git = args.exe.resolve(strict=True), Path(git).resolve(strict=True)
    digest = file_hash(exe)
    start = random.Random(args.seed).randrange(2)
    with tempfile.TemporaryDirectory(prefix="index-only-") as temp:
        folder = Path(temp).resolve()
        results = [run(folder / str(n), exe, git, n, args.pairs, start + i)
                   for i, n in enumerate(SIZES)]
    require(file_hash(exe) == digest, "executable changed")
    report = dict(schema=1, seed=args.seed, pairs_per_size=args.pairs, warmup_pairs_per_size=1,
                  executable_sha256=digest, git_sha256=file_hash(git),
                  scripts={name: file_hash(Path(__file__).with_name(name))
                           for name in ("index_only.py", "paired_recheck.py", "strict_recheck.py")},
                  system=platform.system(), machine=platform.machine(), python=platform.python_version(),
                  scope="Working tree filtered to *.txt. Stop before editing on one invalid UTF-8 file.",
                  timing="Fresh verify CLI wall ns including stdout. One shared warm baseline per size. "
                         "Excludes find, grading, Git controls and fixture setup.",
                  arms=dict(combined="Exact replacement plus index. Saves another worktree observation.",
                            index_only="Index entries only. No worktree conclusion or new observation."),
                  results=results)
    with args.output.open("x", encoding="utf8", newline="\n") as f:
        json.dump(report, f, indent=2)
        f.write("\n")
    print(json.dumps({r["valid_files"]: r["summary"] for r in results}))


if __name__ == "__main__":
    main()
