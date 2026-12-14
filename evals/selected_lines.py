"""Compare three ways to check a rename with exceptions on a fixed UTF-8 tree.

Run python -B evals/selected_lines.py PATH_TO_SASH NEW_OUTPUT.json
All arms use the same executable, isolated state and edits. No model or network.
"""
import argparse
import itertools
import json
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import tempfile

from paired_recheck import CHANGED, FILES, corpus, invoke, isolated_env, require
from strict_recheck import file_hash


ARMS = ("known", "repeat", "verify")
MARK = "# history OLD_FLAG"


def run(folder, exe, git, seed):
    repo = folder / "repo"
    repo.mkdir()
    env = isolated_env(folder)
    git_cmd = [git, "-c", "core.autocrlf=false"]
    invoke(repo, env, [*git_cmd, "init", "--quiet", "--template="])
    edits, _ = corpus(repo)
    # Preserve two historical lines on files which also need changes.
    kept = sorted(path.relative_to(repo).as_posix() for path in list(edits)[:2])
    for name in kept:
        path = repo / name
        appendix = (MARK + "\r\n").encode()
        path.write_bytes(path.read_bytes() + appendix)
        edits[path] += appendix
    original = {path: path.read_bytes() for path in edits}
    changed = sorted(p.relative_to(repo).as_posix() for p in edits)
    expected = [{"path": p, "line": 33, "column": 11} for p in kept]
    invoke(repo, env, [*git_cmd, "add", "-f", "--", "."])

    def index():
        return invoke(repo, env, [*git_cmd, "ls-files", "--stage", "-z"])[1]

    initial = index()
    require(initial.count(b"\0") == FILES, "index size")
    digest = file_hash(exe)

    def measure(arm, slot):
        for path, raw in original.items():
            path.write_bytes(raw)
        private = dict(env, SASH_STATE_DIR=str(folder / f"{arm}-{slot}"))
        row = dict(elapsed_ns=[], stdout_bytes=[])

        def call(*args):
            ns, raw = invoke(repo, private, [exe, *args, "--compact", "--ascii-json"])
            row["elapsed_ns"].append(ns)
            row["stdout_bytes"].append(len(raw))
            data = json.loads(raw)
            require(data["complete"] and data["cli_exit"] == 0 and data["files_read"] == FILES
                    and data["id"] and not data["issues"], "coverage")
            return data

        def find(lines):
            data = call("find", "OLD_FLAG", "--also", "NEW_FLAG", "--hit-pattern", "0", *lines)
            require(data["counts"] == [CHANGED + 2, 0] and data["hit_capture_complete"]
                    and not data["has_more"] and data["baseline"]["exact_ready"]
                    and data["baseline"]["index_ready"], "baseline")
            return data

        def flags(paths):
            return [x for p in paths for x in ("--keep-line", p + ":33")]

        base = find(flags(kept) if arm == "known" else [])
        selected = sorted(h["path"] for h in base["hits"] if h["line"] == 33 and h["text"] == MARK)
        require(selected == kept, "wrong protected lines")
        if arm == "repeat":
            base = find(flags(selected))
        if arm == "verify":
            require(base["baseline"]["keep_on_verify"], "missing selection support")
        for path, raw in edits.items():
            path.write_bytes(raw)
        result = call("verify", base["id"], "--exact-replacement", "--same-index",
                      *(flags(selected) if arm == "verify" else []))
        require(result["verdict"] == result["index_entries"]["verdict"] == "passed"
                and result["baseline_id"] == base["id"] and result["counts"] == [2, CHANGED]
                and result["keep_line_count"] == 2, "incorrect verdict")
        check = result["replacement"]
        require(check["planned_replacements"] == check["verified_replacements"] == CHANGED
                and check["checked_files"] == FILES and check["verdict"] == "passed"
                and (check.get("keep_line_source") == "verify") == (arm == "verify"), "incorrect checks")
        require(result["edit_summary"] == dict(changed_path_count=CHANGED, changed_paths=changed,
                changed_paths_truncated=False, protected_occurrences=2,
                old_count=2, old_locations=expected, old_locations_truncated=False), "wrong report")
        require(index() == initial and all(p.read_bytes() == b for p, b in edits.items()), "disk drift")
        row["total_ns"] = sum(row["elapsed_ns"])
        return row

    rng = random.Random(seed)
    rows = []
    for phase in ("warmup", "sample"):
        orders = [ARMS] if phase == "warmup" else list(itertools.permutations(ARMS)) * 2
        rng.shuffle(orders)
        for order in orders:
            rows.append(dict(phase=phase, order=order,
                             **{arm: measure(arm, len(rows)) for arm in order}))
    require(file_hash(exe) == digest, "executable changed")
    sample = rows[1:]
    summary = {}
    for arm in ARMS:
        times = [r[arm]["total_ns"] for r in sample]
        summary[arm] = dict(median_ns=median(times), total_ns=sum(times),
                            calls=len(sample[0][arm]["elapsed_ns"]),
                            median_bytes=median(sum(r[arm]["stdout_bytes"]) for r in sample))
    return dict(schema=1, seed=seed, files=FILES, executable_sha256=digest,
                scripts={name: file_hash(Path(__file__).with_name(name))
                         for name in ("selected_lines.py", "paired_recheck.py", "strict_recheck.py")},
                system=platform.system(), machine=platform.machine(), python=platform.python_version(),
                timing="Warm filesystem. Fresh CLI wall ns including stdout. Excludes edits and grading.",
                summary=summary, runs=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--seed", type=int, default=417)
    args = parser.parse_args()
    git = shutil.which("git")
    if not git or args.output.exists():
        parser.error("need Git and a new output path")
    with tempfile.TemporaryDirectory(prefix="selected-") as d:
        result = run(Path(d).resolve(), args.exe.resolve(strict=True), Path(git).resolve(), args.seed)
    with args.output.open("x", encoding="utf8", newline="\n") as f:
        json.dump(result, f, indent=2)
        f.write("\n")
    print(json.dumps(result["summary"]))


if __name__ == "__main__":
    main()
