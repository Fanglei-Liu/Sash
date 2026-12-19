"""One-call evidence on supplied paths. Python 3.9+, local synthetic fixtures only."""

import argparse
from collections import defaultdict
import hashlib
import json
import math
from pathlib import Path
import platform
import shutil
from statistics import median
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from cases import A, B, BAD, FIRST, NEW, NORMAL, OLD, SECOND, Case
from run import Fixture, check


TOOLS = ("git", "rg", "sash")
# Same index, same path list, same question. BAD + OLD contains a byte match
# but is not a valid UTF-8 document. Neither kind of gap is a confirmed hit.
POST = (
    ("clean", NEW, NEW, [], []),
    ("missing", NEW, None, [], [B]),
    ("invalid", NEW, BAD, [], [B]),
    ("residual-b", NEW, OLD, [B], []),
    ("invalid-with-bytes", NEW, BAD + OLD, [], [B]),
    ("residual-a", OLD, NEW, [A], []),
    ("residual-and-missing", OLD, None, [A], [B]),
    ("residual-and-invalid", OLD, BAD, [A], [B]),
)


def cases():
    for case in NORMAL:
        labels = case.hits if case.edits is None else case.remaining
        yield "normal", case, dict(hits=sorted({p for p, _, _ in labels}), gaps=[])
    for name, a, b, hits, gaps in POST:
        case = Case(name, {A: OLD, B: OLD}, (FIRST, SECOND), edits={A: a, B: b})
        yield "post", case, dict(hits=hits, gaps=gaps)


def commands(exe, case, paths):
    extra = ["--untracked", "--exclude-standard"] if case.scope == "working" else []
    filters = [arg for path in paths for arg in ("--path", path)]
    return {
        "git": ["git", "--literal-pathspecs", "grep", "--no-color", "--no-textconv",
                "-a", "-F", "-l", "-z", *extra, "-f", "-", "--", *paths],
        "rg": ["rg", "--no-config", "--encoding", "none", "--text", "-F", "-l", "-0",
               "-e", case.query, "--", *paths],
        "sash": [exe, "find", "--scope", "directory", *filters, "--context", "0",
                 "--no-store", "--json", "--limit", "100", "--", case.query],
    }


def parse(tool, proc, paths):
    code, out, err = proc.returncode, proc.stdout, proc.stderr
    if tool in ("git", "rg"):
        hits = {p.decode().replace("\\", "/") for p in out.split(b"\0") if p}
        # Give the tools credit for path diagnostics regardless of locale.
        gaps = {p for p in paths if p.encode() in err.replace(b"\\", b"/")}
        check(code == (0 if hits else 1) or (code == 2 and gaps),
              f"{tool} unexpected exit {code}: {err[:200]!r}")
    elif tool == "sash":
        data = json.loads(out)
        hits = {item["path"] for item in data["hits"]}
        gaps = {item["path"] for item in data["issues"]}
        check(code == (2 if gaps else 0) and data["complete"] == (not gaps)
              and data["files_read"] == len(paths) - len(gaps)
              and not data["has_more"] and data["capture_complete"]
              and not data["issues_truncated"], "unexpected or truncated Sash response")
    else:
        raise ValueError("unregistered tool")
    check((hits | gaps) <= set(paths), f"{tool} returned a path outside the supplied list")
    return dict(hits=sorted(hits), gaps=sorted(gaps))


def measure(exe, folder, group, case, truth, index, signatures):
    fixture = Fixture(folder, case)
    options = ["--others", "--exclude-standard"] if case.scope == "working" else []
    names = fixture.git("ls-files", "--cached", "-z", *options)
    paths = sorted(p.decode() for p in names.split(b"\0") if p)
    check(paths, "empty supplied path list")
    if group == "post":
        check(paths == [A, B] and case.query == "OLD", "post inputs differ")
    if case.edits is not None:
        fixture.edit()
    cmd = commands(exe, case, paths)
    rows = {}
    orders = []
    # Rotate the starting tool for each case. Do not count the warmup.
    for rnd in range(-1, len(TOOLS)):
        order = [TOOLS[(index + rnd + n) % len(TOOLS)] for n in range(len(TOOLS))]
        orders.append(order)
        for tool in order:
            stdin = case.query.encode() + b"\n" if tool == "git" else b""
            start = perf_counter_ns()
            proc = fixture.run(*cmd[tool], stdin=stdin)
            first = parse(tool, proc, paths)
            end = perf_counter_ns()
            if rnd < 0:
                continue
            row = rows.setdefault(tool, dict(
                exit=proc.returncode, first=first, first_ns=[], stdout_bytes=[], stderr_bytes=[],
            ))
            check((row["exit"], row["first"]) == (proc.returncode, first),
                  f"{case.name}: {tool} unstable")
            row["first_ns"].append(end - start)
            row["stdout_bytes"].append(len(proc.stdout))
            row["stderr_bytes"].append(len(proc.stderr))
            # Only the post group has identical inputs. Compare raw bytes.
            if group == "post":
                signatures[tool][proc.returncode, proc.stdout, proc.stderr].add(case.name)
    return dict(case=case.name, query=case.query, paths=paths, truth=truth,
                warmup_order=orders[0], orders=orders[1:], tools=rows)


def distribution(values):
    values = sorted(values)
    return dict(median_ms=round(median(values) / 1e6, 4),
                p95_ms=round(values[math.ceil(.95 * len(values)) - 1] / 1e6, 4))


def summary(rows, tool, signatures):
    records = [r["tools"][tool] for r in rows]
    truth = {r["case"]: r["truth"] for r in rows}
    conflicts, affected = [], set()
    for (code, out, err), members in signatures.items():
        if len({json.dumps(truth[m], sort_keys=True) for m in members}) > 1:
            affected.update(members)
            conflicts.append(dict(cases=sorted(members), exit=code, stdout_hex=out.hex(),
                                  stderr_hex=err.hex()))
    times = [n for r in records for n in r["first_ns"]]
    sizes = [a + b for r in records for a, b in zip(r["stdout_bytes"], r["stderr_bytes"])]
    return dict(
        cases=len(rows),
        first_exact=sum(r["tools"][tool]["first"] == r["truth"] for r in rows),
        first=distribution(times), median_response_bytes=median(sizes),
        raw_conflict_cases=len(affected) if signatures else None, raw_conflicts=conflicts,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path)
    exe = parser.parse_args().sash.resolve(strict=True)
    check(shutil.which("git") and shutil.which("rg"), "Git and ripgrep are required")
    signatures = {tool: defaultdict(set) for tool in TOOLS}
    groups = {"normal": [], "post": []}
    for i, (group, case, truth) in enumerate(cases()):
        with tempfile.TemporaryDirectory(prefix="sash-first-") as folder:
            row = measure(exe, Path(folder).resolve(), group, case, truth, i, signatures)
            groups[group].append(row)
    totals = {
        group: {tool: summary(rows, tool, signatures[tool] if group == "post" else {})
                for tool in TOOLS}
        for group, rows in groups.items()
    }
    versions = {tool: subprocess.check_output([binary, "--version"]).decode().splitlines()[0]
                for tool, binary in (("git", "git"), ("rg", "rg"), ("sash", exe))}
    report = dict(
        schema=2, os=platform.system(), machine=platform.machine(), python=platform.python_version(),
        versions=versions, sash_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
        harness_sha256_at_collection={f: hashlib.sha256(Path(__file__).with_name(f).read_bytes()).hexdigest()
                        for f in ("cases.py", "run.py", "first_call.py")},
        timing="One warmup then three timed rounds per case. Warm files, fresh processes. "
               "Includes capture and parsing. Excludes setup, shared path list and grading.",
        scope="Synthetic supplied paths. Exact means both hit and gap path sets. "
              "Equal raw outputs with distinct truth demonstrate ambiguity. "
              "Different bytes alone do not establish sufficiency.",
        summary=totals,
    )
    # Keep each case on one line, while leaving the human summary expanded.
    print(json.dumps(report, indent=2)[:-2] + ',\n  "groups": {')
    for i, (name, rows) in enumerate(groups.items()):
        print('    ' + json.dumps(name) + ': [')
        print(',\n'.join('      ' + json.dumps(row) for row in rows))
        print('    ]' + (',' if i + 1 < len(groups) else ''))
    print('  }\n}')
    if any(group["sash"]["first_exact"] != group["sash"]["cases"] for group in totals.values()):
        sys.exit("first_call: Sash missed expected paths")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError, ValueError, LookupError, TypeError) as exc:
        sys.exit(f"first_call: {exc}")
