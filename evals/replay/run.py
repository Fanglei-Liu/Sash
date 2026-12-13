"""Replay literal migrations on pinned repository text. No model or network."""
import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import platform
import random
from statistics import median
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from controls import observe
from fixtures import CASES, PAPER, SASH, apply, isolated, plan, prepare, read_tree, require


def oracle(files, terms):
    """Independent byte oracle. Include duplicates on a line and known gaps."""
    hits, gaps = Counter(), []
    for path, raw in files.items():
        if raw is None:
            gaps.append(path)
            continue
        for index, term in enumerate(terms):
            term = term.encode("ascii")
            if term in raw:
                for line, content in enumerate(raw.split(b"\n"), 1):
                    count = content.count(term)
                    if count:
                        hits[path, line, index] = count
    counts = [sum(n for key, n in hits.items() if key[2] == i) for i in (0, 1)]
    verdicts = ["failed" if counts[0] else "unknown" if gaps else "passed",
                "passed" if counts[1] else "unknown" if gaps else "failed"]
    return hits, sorted(gaps), counts, verdicts


def control(root, tool, terms):
    hits, gaps = observe(root, tool, terms)
    counts = [0, 0]
    for _, _, index in hits:
        counts[index] += 1
    zero = "unknown" if gaps else None
    verdicts = ["failed" if counts[0] else zero or "passed",
                "passed" if counts[1] else zero or "failed"]
    return Counter(hits), gaps, counts, verdicts


def sash(root, env, exe, terms, saved=None):
    command = ([exe, "find", "--also=" + terms[1], "--json", "--limit", "100", "--", terms[0]]
               if saved is None else
               [exe, "verify", saved, "--expect-all", "absent,present", "--json", "--no-store"])
    proc = subprocess.run(command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          capture_output=True, timeout=60)
    require(proc.returncode in (0, 1, 2) and not proc.stderr, f"Sash exit {proc.returncode}")
    data = json.loads(proc.stdout)
    require(data["capture_complete"] and not data["has_more"] and not data["issues_truncated"],
            "fixtures must fit one complete page")
    hits = Counter((h["path"], h["line"], h["pattern"]) for h in data["hits"])
    gaps = sorted(i["path"] for i in data["issues"])
    require(data["complete"] == (not gaps) and data["issue_count"] == len(gaps),
            "incorrect coverage")
    checks = data.get("checks", [])
    verdicts = [c["verdict"] for c in checks]
    if saved is None:
        require(proc.returncode == 0 and data["id"] and data["verdict"] == "observed", "bad baseline")
    else:
        require(data["baseline_id"] == saved and data["id"] is None, "wrong observation")
        require([c["confirmed"] for c in checks] == data["counts"], "unconfirmed hits")
        outcome = next(v for v in ("failed", "unknown", "passed") if v in verdicts)
        require(data["verdict"] == outcome and proc.returncode == {"passed":0, "failed":1,
                "unknown":2}[outcome], "wrong combined verdict")
    return (hits, gaps, data["counts"], verdicts), data["id"], data["files_read"]


def measure(root, env, tool, binaries, terms, patch, files, before, after):
    start = perf_counter_ns()
    if tool in binaries:
        first, key, n = sash(root, env, binaries[tool], terms)
    else:
        first = control(root, tool, terms)
    split = perf_counter_ns()
    require(first[:3] == before[:3], "initial path, line or count mismatch")
    if tool in binaries:
        require(n == len(files), "wrong initial coverage")
    try:
        apply(root, patch)
        again = perf_counter_ns()
        if tool in binaries:
            result, _, n = sash(root, env, binaries[tool], terms, key)
        else:
            result = control(root, tool, terms)
        end = perf_counter_ns()
        require(result == after, "final locations, gaps, counts or verdicts differ")
        if tool in binaries:
            require(n + len(after[1]) == len(files), "wrong final coverage")
        for name, expected in patch.items():
            path = root / name
            require((path.read_bytes() == expected) if expected is not None else not path.exists(),
                    "edited file differs")
    finally:
        apply(root, {name: files[name] for name in patch})
    return dict(find_ns=split - start, verify_ns=end - again,
                both_ns=(split - start) + (end - again))


def summarize(rows):
    records = {}
    for group in ("normal", "edge"):
        records[group] = {}
        for tool in sorted({row["tool"] for row in rows}):
            sample = [r for r in rows if r["tool"] == tool and r["group"] == group]
            if not sample:
                continue
            total = sorted(row["both_ns"] for row in sample)
            records[group][tool] = dict(
                n=len(total), median_ms=round(median(total) / 1e6, 3),
                mean_ms=round(sum(total) / len(total) / 1e6, 3),
                p95_ms=round(total[math.ceil(.95 * len(total))-1] / 1e6, 3),
            )
    return records


def run(args):
    rng = random.Random(args.seed)
    binaries = {"sash": args.sash.resolve(strict=True)}
    if args.reference:
        binaries["previous"] = args.reference.resolve(strict=True)
    tools = list(binaries)
    if not args.sash_only:
        tools += ["git", "rg"]
    rows, sources = [], {}
    for name, source, commit in (("paper", args.paper, PAPER),
                                 ("sash", Path(__file__).resolve().parents[2], SASH)):
        with tempfile.TemporaryDirectory(prefix="sash-replay-") as temp:
            folder = Path(temp).resolve()
            env = isolated(folder)
            files, excluded = read_tree(source.resolve(strict=True), commit, env)
            sources[name] = dict(commit=commit, files=len(files),
                                 bytes=sum(map(len, files.values())), excluded=excluded)
            root = folder / "work"
            prepare(root, files, env)
            jobs = [(index, repeat) for index in range(len(CASES[name]))
                    for repeat in range(1, args.repeats + 1)]
            rng.shuffle(jobs)
            for index, repeat in jobs:
                old, new, edit = CASES[name][index]
                terms = old, new
                patch = plan(files, terms, edit)
                before = oracle(files, terms)
                after = oracle({**files, **patch}, terms)
                sequence = tools.copy()
                rng.shuffle(sequence)
                for tool in sequence:
                    try:
                        timing = measure(root, env, tool, binaries, terms, patch, files, before, after)
                    except (ValueError, RuntimeError, KeyError, subprocess.SubprocessError) as err:
                        raise ValueError(f"{name} case {index}, repeat {repeat}, {tool}: {err}") from err
                    rows.append(dict(slot=len(rows)+1, repo=name, case=index, repeat=repeat, tool=tool,
                                     group="normal" if edit == "all" else "edge",
                                     counts=after[2], missing=len(after[1]), verdicts=after[3], **timing))
                print(f"{name} {index} repeat {repeat} OK", file=sys.stderr, flush=True)
            require(all((root / path).read_bytes() == raw for path, raw in files.items()),
                    "fixture contents changed")
    return dict(schema=1, scope="scripted repository replay, warm files, no model",
                system=platform.system(), release=platform.release(), arch=platform.machine(),
                python=platform.python_version(), seed=args.seed, repeats=args.repeats, sources=sources,
                sha256={k:hashlib.sha256(p.read_bytes()).hexdigest() for k,p in binaries.items()},
                cases=CASES, results={name:summarize([r for r in rows if r["repo"] == name])
                                     for name in sources}, rows=rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--paper", type=Path, required=True, help="local repository with the pinned paper-preflight commit")
    parser.add_argument("--sash", type=Path, required=True)
    parser.add_argument("--reference", type=Path, help="optional earlier Sash with --expect-all")
    parser.add_argument("--sash-only", action="store_true", help="skip the external controls")
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--seed", type=int, default=449)
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("repeats must be positive")
    print(json.dumps(run(args), separators=(",", ":"), allow_nan=False))
