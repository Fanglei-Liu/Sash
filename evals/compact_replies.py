"""Measure raw CLI JSON bytes for a tracked rename. Python 3.9+ and Git.

Run python -B evals/compact_replies.py PATH_TO_SASH. The two show calls
test recovery separately. Only find and verify contribute to the totals.
"""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from paired_recheck import CHANGED, FILES, corpus, invoke, isolated_env, require
from strict_recheck import TERMS, VOLATILE, canonical, evidence, file_hash


def fields(data, **expected):
    for key, value in expected.items():
        require(canonical(data[key]) == canonical(value), f"wrong {key}")


def compare(full, compact, shown, hits, index):
    # The full reply must independently agree with the known fixture.
    ordered = [hits[name] for name in sorted(hits)]
    counts = [0, CHANGED] if index else [CHANGED, 0]
    fields(full, cli_exit=0, boundary="git_root", page=1, has_more=False,
           complete=True, files_read=FILES, issues=[], issue_count=0, issues_truncated=False,
           capture_complete=True, retained=CHANGED, total=CHANGED, counts=counts, hits=ordered,
           verdict="passed" if index else "observed",
           observation="rechecked" if index else "single_pass")
    fields(full["query"], scope="tracked", query=TERMS[0], also=[TERMS[1]], regex=False)
    require("compact" not in full and "omitted_hits" not in full, "full reply changed")
    if index:
        fields(full["replacement"], complete=True, confirmed_counts=counts,
               checked_files=FILES, baseline_files_read=FILES, original_occurrences=CHANGED,
               verified_replacements=CHANGED, mismatch_count=0, mismatches=[],
               unavailable_count=0, unavailable=[])
        if "edit_summary" in full:  # Also accept historical releases without this field.
            fields(full["edit_summary"], changed_path_count=CHANGED, changed_paths=sorted(hits),
                   changed_paths_truncated=False, protected_occurrences=0,
                   old_count=0, old_locations=[], old_locations_truncated=False)

    # Only the declared presentation changes and run-specific IDs/times may differ.
    expected = dict(full, compact=True)
    if index:
        expected.update(hits=[], omitted_hits=len(ordered))
    else:
        hidden = {"sha256", "byte_start", "byte_end", "before", "after"}
        expected["hits"] = [{k: v for k, v in hit.items() if k not in hidden} for hit in ordered]
    require(compact.keys() == expected.keys(), "unexpected compact fields")
    for key in VOLATILE.intersection(full):
        expected[key] = compact[key]
    require(canonical(compact) == canonical(expected), "compact evidence changed")

    # Recover the full first page from the compact ID before touching files again.
    fields(shown, id=compact["id"], cli_exit=0, verdict="observed", page=1, stale_paths=[],
           started_ms=compact["started_ms"], ended_ms=compact["ended_ms"],
           hits=ordered, query=full["query"], counts=counts, complete=True,
           files_read=FILES, capture_complete=True, retained=CHANGED, has_more=False)


def run(exe, git, folder):
    digest = file_hash(exe)
    env = isolated_env(folder)
    repo = folder / "worktree"
    repo.mkdir()
    invoke(repo, env, [git, "init", "--quiet", "--template="])
    edits, size = corpus(repo)
    original = {path: path.read_bytes() for path in edits}
    require(len(original) == CHANGED == 8 and FILES == 48, "unexpected fixture")
    invoke(repo, env, [git, "add", "--force", "--", "."])
    replies = {"full": {}, "compact": {}, "recovery": {}}

    def call(mode, stage, *args):
        argv = [exe, *args, "--json"]
        if mode == "compact":
            argv.append("--compact")
        _, raw = invoke(repo, env, argv)
        replies[mode][stage] = dict(bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest())
        data = json.loads(raw)
        require(isinstance(data["id"], str) and data["id"], "missing saved ID")
        return data

    baselines = {}
    for index, stage in enumerate(("find", "verify")):
        if index:
            for path, raw in edits.items():
                path.write_bytes(raw)
        pair = {}
        for mode in ("full", "compact"):
            if index:
                data = call(mode, stage, "verify", baselines[mode], "--exact-replacement")
                fields(data, baseline_id=baselines[mode])
            else:
                data = call(mode, stage, "find", TERMS[0], "--also", TERMS[1])
                baselines[mode] = data["id"]
            pair[mode] = data
        shown = call("recovery", stage, "show", pair["compact"]["id"])
        hits = evidence(repo, edits if index else original, index)
        compare(pair["full"], pair["compact"], shown, hits, index)

    require(file_hash(exe) == digest, "executable changed")
    totals = {mode: sum(row["bytes"] for row in replies[mode].values())
              for mode in ("full", "compact")}
    return dict(
        schema=1, experiment="synthetic_tracked_exact_replacement", files=FILES,
        source_bytes=size, edits=CHANGED, executable_sha256=digest,
        script_sha256=file_hash(Path(__file__)), replies=replies, total_bytes=totals,
        saved_bytes=totals["full"] - totals["compact"],
        measurement="Raw stdout bytes including final newline. Totals cover find and verify. "
                    "Recovery shows both saved first pages separately. Hashes include IDs and times.",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path)
    args = parser.parse_args()
    git = shutil.which("git")
    if not args.sash.is_file() or not git:
        parser.error("a Sash binary and Git on PATH are required")
    with tempfile.TemporaryDirectory(prefix="sash-compact-") as temp:
        result = run(args.sash.resolve(), Path(git).resolve(), Path(temp).resolve())
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.TimeoutExpired, ValueError, TypeError, KeyError) as error:
        reason = str(error) if type(error) is ValueError else type(error).__name__
        sys.exit(f"Compact check aborted: {reason}")
