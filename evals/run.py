"""Offline Sash v0.1 contract checks and literal-search baselines."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from cases import EDGE, NORMAL


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


class Fixture:
    def __init__(self, root, case):
        self.repo = root / "worktree"
        self.repo.mkdir()
        self.case = case
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(
            SASH_STATE_DIR=str(root / "state"),
            GIT_CONFIG_NOSYSTEM="1",
            GIT_CONFIG_GLOBAL=os.devnull,
            GIT_TERMINAL_PROMPT="0",
        )
        self.git("init", "--quiet", "--template=")
        for path, data in case.tracked.items():
            self.write(path, data)
        if case.tracked:
            self.git("add", "-f", "--", *case.tracked)
        for path, data in {**case.untracked, **case.unstaged}.items():
            self.write(path, data)

    def write(self, path, data):
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)

    def edit(self):
        for path, data in self.case.edits.items():
            target = self.repo / path
            if data is None:
                target.unlink()
                continue
            new_file = not target.exists()
            if self.case.keep_mtime:
                old = target.stat()
                check(old.st_size == len(data), "fixture size mismatch")
            self.write(path, data)
            if self.case.keep_mtime:
                os.utime(target, ns=(old.st_atime_ns, old.st_mtime_ns))
                check(target.stat().st_mtime_ns == old.st_mtime_ns, "mtime changed")
            if new_file and self.case.stage_new:
                self.git("add", "--", path)

    def run(self, *argv, stdin=b""):
        return subprocess.run(
            argv, cwd=self.repo, env=self.env, capture_output=True, input=stdin, timeout=30
        )

    def git(self, *args):
        result = self.run("git", *args)
        result.check_returncode()
        return result.stdout


def git_hits(result, fixture, codec):
    for record in result.stdout.split(b"\n"):
        if record:
            name, row, col, _ = record.split(b"\0", 3)
            path = name.decode()
            line = (fixture.repo / path).read_bytes().split(b"\n")[int(row) - 1]
            prefix = line[: int(col) - 1].decode(codec)
            yield path, int(row), len(prefix) + 1


def rg_hits(result):
    for record in result.stdout.splitlines():
        event = json.loads(record)
        if event["type"] == "match":
            match = event["data"]
            line = match["lines"]["text"].encode()
            path = match["path"]["text"].replace("\\", "/")
            for part in match["submatches"]:
                prefix = line[: part["start"]].decode()
                yield path, match["line_number"], len(prefix) + 1


def baseline(fixture, tool, expected):
    case = fixture.case
    working = case.scope == "working"
    options = ["--others", "--exclude-standard"] if working else []
    listing = fixture.git("ls-files", "--cached", "-z", *options)
    files = [name.decode() for name in listing.split(b"\0") if name]
    # Both tools see the exact same candidate set, including missing tracked paths.
    # Group by declared codec so a single byte pattern is never applied to both.
    groups = {}
    for path in files:
        codec = "gbk" if path == case.gbk else "utf-8"
        groups.setdefault(codec, []).append(path)
    hits = []
    codes = []
    for codec, paths in sorted(groups.items()):
        if tool == "git":
            extra = ["--untracked", "--exclude-standard"] if working else []
            result = fixture.run(
                "git", "--literal-pathspecs", "grep", "--no-color", "--no-textconv",
                "-F", "-n", "--column", "-z", "-o", *extra, "-f", "-", "--", *paths,
                stdin=case.query.encode(codec) + b"\n",
            )
            found = list(git_hits(result, fixture, codec))
        else:
            result = fixture.run(
                "rg", "--no-config", "--json", "--fixed-strings", "--encoding", codec,
                "-e", case.query, "--", *paths,
            )
            found = list(rg_hits(result))
        code = result.returncode
        missing = any(not (fixture.repo / path).exists() for path in paths)
        check(
            code == (0 if found else 1) or (code == 2 and missing),
            f"{tool} exited {code}: {result.stderr.decode(errors='replace')[:200]}",
        )
        hits.extend(found)
        codes.append(code)
    check(sorted(hits) == sorted(expected), f"{tool} hits {hits}, expected {expected}")
    return codes


def expected_hit(case, location, current):
    """Translate a labelled position to original file bytes without using the CLI."""
    path, row, col = location
    files = {**case.tracked, **case.untracked, **case.unstaged}
    if current:
        files.update(case.edits)
    codec = "gbk" if path == case.gbk else "utf-8"
    raw = files[path]
    lines = raw.decode(codec).splitlines(keepends=True)
    prefix = "".join(lines[: row - 1]) + lines[row - 1][: col - 1]
    start = len(prefix.encode(codec))
    needle = case.query.encode(codec)
    check(raw.startswith(needle, start), f"invalid fixture label {location}")
    text = raw.decode(codec).splitlines()
    before = text[max(0, row - 2) : row - 1]
    after = text[row : row + 1]
    return (*location, start, start + len(needle), text[row - 1], before, after)


def judge(case, result, action, page=1):
    current = action == "verify"
    hits = case.remaining if current else case.hits
    unread = case.still_unread if current else case.unread
    complete = not unread and not case.empty_scope
    verdict = "observed"
    code = 0 if complete else 2
    if current:
        if hits:
            verdict, code = "failed", 1
        else:
            verdict = "passed" if complete else "unknown"
    check(
        result.returncode == code,
        f"{action} exit {result.returncode}, expected {code}: "
        f"{result.stderr.decode(errors='replace')[:200]}",
    )
    data = json.loads(result.stdout.decode())
    fields = dict(
        total=len(hits), complete=complete, verdict=verdict,
        page=page, has_more=len(hits) > case.limit * page,
    )
    for key, wanted in fields.items():
        value = data[key]
        check(type(value) is type(wanted) and value == wanted,
              f"{action}.{key}: got {value!r}, expected {wanted!r}")
    check(isinstance(data["id"], str) and data["id"].strip(), f"{action}: invalid id")
    issues = data["issues"]
    check(isinstance(issues, list) and bool(issues) == (not complete),
          f"{action}: inconsistent issues")
    for issue in issues:
        check(isinstance(issue["reason"], str) and issue["reason"].strip(),
              f"{action}: missing issue reason")
    if not case.empty_scope:
        check(sorted(i["path"] for i in issues) == sorted(unread),
              f"{action}: expected issue paths {unread}")
    check(isinstance(data["hits"], list), f"{action}: invalid hits")
    actual = []
    for hit in data["hits"]:
        coords = tuple(hit[k] for k in ("line", "column", "byte_start", "byte_end"))
        check(all(type(n) is int for n in coords), f"{action}: invalid coordinates")
        actual.append((hit["path"], *coords, hit["text"], hit["before"], hit["after"]))
    offset = (page - 1) * case.limit
    wanted = [
        expected_hit(case, loc, current) for loc in hits[offset : offset + case.limit]
    ]
    check(sorted(actual) == sorted(wanted), f"{action}: got {actual}, expected {wanted}")
    return data


def evaluate(case, tools, sash):
    with tempfile.TemporaryDirectory(prefix="sash-eval-") as folder:
        fixture = Fixture(Path(folder).resolve(), case)
        record = {tool: [baseline(fixture, tool, case.hits)] for tool in tools}
        if sash:
            args = ["find", case.query, "--json", "--limit", str(case.limit), "--context", "1"]
            if case.scope:
                args.extend(["--scope", case.scope])
            if case.gbk:
                args.extend(["--encoding", case.gbk + "=gbk"])
            result = fixture.run(sash, *args)
            snapshot = judge(case, result, "find")["id"]
            record["sash"] = {"find": result.returncode}
        if case.edits is not None:
            fixture.edit()
            for tool in tools:
                record[tool].append(baseline(fixture, tool, case.remaining))
            if sash:
                result = fixture.run(sash, "verify", snapshot, "--expect", "absent", "--json")
                judge(case, result, "verify")
                record["sash"]["verify"] = result.returncode
        if sash and len(case.hits) > case.limit:
            pages = []
            record["sash"]["show"] = []
            for _ in range(2):
                result = fixture.run(sash, "show", snapshot, "--page", "2", "--json")
                data = judge(case, result, "show", page=2)
                check(data["id"] == snapshot, "show: snapshot id changed")
                pages.append(data["hits"])
                record["sash"]["show"].append(result.returncode)
            check(pages[0] == pages[1], "show: repeated page differs")
        return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--baseline-only", action="store_true")
    group.add_argument("--sash", type=Path, help="Path to a built Sash executable")
    parser.add_argument("--json", action="store_true", help="Emit per-case exit codes")
    args = parser.parse_args()
    if not shutil.which("git"):
        parser.error("git is required")
    tools = ["git"]
    if shutil.which("rg"):
        tools.append("rg")
    if args.sash:
        args.sash = args.sash.resolve()
        if not args.sash.is_file():
            parser.error(f"Sash executable not found at {args.sash}")
    rows = []
    for group_name, cases in [("normal", NORMAL), ("edge", EDGE)]:
        for case in cases:
            row = {"group": group_name, "case": case.name}
            try:
                row["exits"] = evaluate(case, tools, args.sash)
            except (OSError, subprocess.SubprocessError, ValueError, LookupError, TypeError) as exc:
                row["error"] = str(exc)
            rows.append(row)
    failures = [row for row in rows if "error" in row]
    if args.json:
        names = tools + (["sash"] if args.sash else [])
        print(json.dumps({"tools": names, "cases": rows}, indent=2))
    else:
        print("Literal search baselines:", ", ".join(tools))
        if "rg" not in tools:
            print("SKIP rg (not on PATH)")
        print("Empty candidate set: no baseline search process")
        if args.sash:
            print("Sash contract: find, verify, show")
        for row in failures:
            print(f"FAIL {row['case']}: {row['error']}", file=sys.stderr)
        for group_name in ("normal", "edge"):
            group = [row for row in rows if row["group"] == group_name]
            passed = sum("error" not in row for row in group)
            print(f"{group_name}: {passed}/{len(group)} cases passed")
    return int(bool(failures))


if __name__ == "__main__":
    sys.exit(main())
