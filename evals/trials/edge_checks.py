"""Check search evidence in disposable directories. Run python -B edge_checks.py PATH_TO_SASH."""

import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


def require(ok, case):
    if not ok:
        raise ValueError(case)


def exercise(exe, base):
    rg = shutil.which("rg")
    require(rg, "ripgrep unavailable")
    root = base / "work"
    root.mkdir()
    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"))
    env.pop("RIPGREP_CONFIG_PATH", None)
    options = dict(cwd=root, env=env, stdin=subprocess.DEVNULL,
                   stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def reply(stdout, stderr, status, expected):
        require(not stderr and status == expected, f"unexpected search exit {status} or diagnostic")
        data = json.loads(stdout)
        require(data["cli_exit"] == expected, "inconsistent CLI exit")
        if expected != 3:
            require(data["boundary"] == "directory" and data["id"] and not data["issues_truncated"]
                    and data["issue_count"] == len(data["issues"])
                    and data["complete"] is (expected == 0)
                    and bool(data["issues"]) == (expected == 2), "inconsistent search coverage")
        return data

    def sash(*args, code=0):
        run = subprocess.run([exe, *args, "--json"], timeout=30, **options)
        return reply(run.stdout, run.stderr, run.returncode, code)

    find = ("find", "TOKEN", "--scope", "directory")
    checks = {}
    raw = b"first line\r\n\xd6\xd0 TOKEN\r\n"
    (root / "legacy").write_bytes(raw)
    (root / "plain").write_bytes(b"TOKEN\nTOKEN\n")
    result = subprocess.run([rg, "--no-config", "--json", "--encoding", "none", "-F",
                             "--", "TOKEN", "legacy"], timeout=15, **options)
    require(result.returncode == 0 and not result.stderr, "ripgrep invocation failed")
    events = [json.loads(row) for row in result.stdout.splitlines()]
    match, = [e["data"] for e in events if e["type"] == "match"]
    sub, = match["submatches"]
    line = base64.b64decode(match["lines"]["bytes"], validate=True)
    start = raw.index(b"TOKEN")
    require(match["path"] == {"text": "legacy"} and match["line_number"] == 2
            and line == raw.splitlines(keepends=True)[1]
            and match["absolute_offset"] + sub["start"] == start
            and line[sub["start"]:sub["end"]] == b"TOKEN"
            and events[-1]["type"] == "summary" and events[-1]["data"]["stats"]["matches"] == 1,
            "ripgrep bytes or offsets changed")
    partial = sash(*find, code=2)
    issue, = partial["issues"]
    require(issue["path"] == "legacy" and "UTF-8" in issue["reason"]
            and partial["files_read"] == 1 and partial["total"] == 2
            and partial["counts"] == [2] and partial["capture_complete"] is True
            and [h["path"] for h in partial["hits"]] == ["plain", "plain"], "known hit count")
    exact = sash(*find, "--encoding", "legacy=gbk")
    hit, = [h for h in exact["hits"] if h["path"] == "legacy"]
    require(exact["files_read"] == 2 and exact["total"] == 3 and exact["counts"] == [3]
            and hit["text"] == line.decode("gbk").rstrip("\r\n")
            and (hit["byte_start"], hit["byte_end"]) == (start, start + 5), "explicit GBK")
    checks["rg_invalid_utf8"] = (
        "The rg base64 line and offsets matched raw bytes. Sash flagged invalid UTF-8 "
        "and recovered the same byte range with explicit GBK.")
    (root / "plain").write_bytes(b"clear\n")
    unknown = sash("verify", partial["id"], code=2)
    require(unknown["baseline_id"] == partial["id"] and unknown["verdict"] == "unknown"
            and unknown["confirmed"] == unknown["total"] == 0 and unknown["issues"] == [issue],
            "zero known hits with a gap")
    checks["count_lower_bound"] = (
        "Two known hits with a gap became three under explicit decoding. "
        "Clearing only the readable file left zero confirmed hits and unknown absence.")

    for n, limit in [(9, 10), (11, 10), (2047, 64), (2049, 64)]:
        (root / "rows").write_bytes(b"TOKEN\n" * n)
        first = sash(*find, "--path", "rows", "--limit", str(limit))
        kept = min(2048, n)
        require(first["counts"] == [n] and first["total"] == n and first["retained"] == kept
                and first["capture_complete"] is (n == kept) and first["has_more"] is (n > limit)
                and [h["line"] for h in first["hits"]] == list(range(1, min(n, limit) + 1)),
                "first page or retention boundary")
        last = (kept - 1) // limit + 1
        page = sash("show", first["id"], "--page", str(last))
        require(page["id"] == first["id"] and page["page"] == last and not page["has_more"]
                and [h["line"] for h in page["hits"]] == list(range((last - 1) * limit + 1, kept + 1)),
                "last retained page")
        gap = sash("show", first["id"], "--page", str(last + 1), code=3)
        require(gap["error"] == "page_not_retained", "invented next page")
    checks["display_boundary"] = (
        "Checked 9 and 11 hits at page size 10, then 2047 and 2049 hits at retention limit 2048. "
        "Totals, final pages and unavailable next pages agreed.")

    # Each replacement has a unique value. The first verification read must
    # capture a version distinct from the saved baseline. A later replacement
    # must finish inside the reported verification interval.
    folder = root / "race"
    folder.mkdir()
    target = folder / "a"
    target.write_bytes(b"TOKEN baseline\n")
    for name in ("0", "z0", "z1", "z2", "z3", "z4"):
        (folder / name).write_bytes(b"x" * (4 * 1024 * 1024))
    baseline = sash(*find, "--path", "race")
    require(baseline["files_read"] == 7 and baseline["total"] == 1, "concurrency fixture")
    pending = base / "pending"
    writes = {}
    with subprocess.Popen([exe, "verify", baseline["id"], "--expect", "present", "--json"],
                          **options) as proc:
        try:
            deadline = time.monotonic() + 5
            while proc.poll() is None and time.monotonic() < deadline:
                text = f"TOKEN {len(writes):08d}"
                pending.write_bytes((text + "\n").encode())
                try:
                    pending.replace(target)
                except PermissionError:
                    # Windows can deny replacement while the reader holds a handle.
                    pass
                else:
                    writes[text] = time.time_ns() // 1_000_000
                time.sleep(.002)
            stdout, stderr = proc.communicate(timeout=30)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    changed = reply(stdout, stderr, proc.returncode, 2)
    hit, = changed["hits"]
    require(changed["baseline_id"] == baseline["id"] and changed["observation"] == "rechecked"
            and changed["issues"] == [dict(path="race/a", reason="changed_during_verify")]
            and changed["verdict"] == "unknown" and changed["confirmed"] == 0
            and changed["counts"] == [1] and hit["path"] == "race/a"
            and hit["text"] in writes
            and hit["sha256"] == hashlib.sha256((hit["text"] + "\n").encode()).hexdigest()
            and any(max(changed["started_ms"], writes[hit["text"]]) < stamp < changed["ended_ms"]
                    for stamp in writes.values()), "no corroborated change between verification reads")
    checks["concurrent_change"] = (
        "The scan captured a uniquely hashed write followed by a second write during verification. "
        "It reported changed_during_verify and withheld presence confirmation.")
    return checks


def check(exe: Path) -> dict:
    try:
        with tempfile.TemporaryDirectory(prefix="sash-edges-") as temp:
            return exercise(exe.resolve(strict=True), Path(temp).resolve())
    except (OSError, subprocess.SubprocessError, KeyError, TypeError, IndexError) as exc:
        raise ValueError(f"Search edge check failed ({type(exc).__name__})") from exc


if __name__ == "__main__":
    print(json.dumps(check(Path(sys.argv[1])), indent=2))
