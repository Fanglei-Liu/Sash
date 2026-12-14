"""Compare two Git for Windows entry points in a synthetic Sash edit loop.

Run python -B evals/git_entry.py SASH_EXE DIRECT_GIT_EXE NEW_REPORT.json
with Python 3.9+, a release build and a trusted absolute mingw64/bin/git.exe
from the same installation as cmd/git.exe on PATH. No model or network.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns

import plan_pages as pages
from plan_pages import OLD, NEW, SOURCES, environment, fixture, require, sha


PAIRS, HITS = 12, 48
ARMS = ("path", "direct")
FIND = ("find", OLD, "--also", NEW, "--scope", "working", "--encoding", "*.ini=gbk",
        "--hit-pattern", "0", "--limit", "100", "--ascii-json")


def prepare(root, opts, git, extra):
    def setup(*args):
        p = subprocess.run([git, "-c", "core.autocrlf=false", "-c", "core.hooksPath=/dev/null",
                            *args], **opts)
        require(p.returncode == 0 and not p.stderr, "Git setup failed")
        return p.stdout

    setup("init", "-q", "--template=", "--object-format=sha1")
    info = root / ".git/info"
    info.mkdir(exist_ok=True)
    (info / "exclude").write_bytes(b"/ignored.txt\n")
    before, after, expected = fixture(HITS)
    before["ignored.txt"] = after["ignored.txt"] = OLD.encode()
    for i in range(extra):
        name = f"extra{i:04d}.rs"
        before[name] = after[name] = f"// entry {i}\r\n".encode()
    # Stage three sources plus filler. One tracked file then gets an
    # unstaged change. Leave the GBK source untracked and a decoy ignored.
    staged = {n: data for n, data in before.items() if n != "ignored.txt" and not n.endswith(".ini")}
    staged["a.txt"] = b"staged only\n"
    for name, data in staged.items():
        (root / name).write_bytes(data)
    setup("add", "--", ".")
    for name, data in before.items():
        if staged.get(name) != data:
            (root / name).write_bytes(data)
    entries = []
    for name, data in sorted(staged.items()):
        oid = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
        entries.append(f"100644 {oid} 0\t{name}\0".encode())
    require(setup("ls-files", "-z", "--stage") == b"".join(entries), "wrong staged data")
    return before, after, expected


def edit(root, hits):
    """Apply returned original byte ranges in descending order per file."""
    buffers = {}
    for hit in reversed(hits):
        name = hit["path"]
        if name not in buffers:
            buffers[name] = bytearray((root / name).read_bytes())
        buffers[name][hit["byte_start"]:hit["byte_end"]] = NEW.encode(hit["encoding"])
    for name, buf in buffers.items():
        (root / name).write_bytes(buf)


def run(folder, exe, git, direct, extra, arm):
    root = folder / "repo"
    root.mkdir()
    env = environment(folder, git)
    env["PATH"] = os.environ["PATH"]
    opts = dict(cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    before, after, expected = prepare(root, opts, git, extra)
    if arm == "negative":
        env["SASH_GIT_EXE"] = str(folder / "missing" / "git.exe")
        p = subprocess.run([exe, *FIND], **opts)
        require(p.returncode == 3 and json.loads(p.stdout)["error"] == "invalid_git_executable",
                "Sash must reject a missing Git override")
        return
    if arm == "direct":
        env["SASH_GIT_EXE"] = str(direct)
    index = root / ".git/index"
    saved = index.read_bytes()
    times = {}

    def check_disk(image):
        files = {p.name: p.read_bytes() for p in root.iterdir() if p.name != ".git"}
        require(files == image and index.read_bytes() == saved, "worktree or index mismatch")

    def cli(*args):
        start = perf_counter_ns()
        p = subprocess.run([exe, *args], **opts)
        times[args[0]] = perf_counter_ns() - start
        require(p.returncode == 0 and not p.stderr, f"{args[0]} failed")
        doc = json.loads(p.stdout.decode("ascii"))
        require(doc["cli_exit"] == 0 and doc["complete"] and not doc["issues"]
                and doc["boundary"] == "git_root" and doc["files_read"] == len(before) - 1
                and doc["query"]["scope"] == "working", "wrong scope or coverage")
        return doc

    first = cli(*FIND)
    require(first["verdict"] == "observed" and first["counts"] == [HITS, len(SOURCES)]
            and first["baseline"]["index_ready"] and first["baseline"]["exact_ready"]
            and first["hit_capture_complete"] and not first["has_more"], "incomplete baseline")
    hits = first["hits"]
    coords = [(name, a, b) for name in sorted(expected) for a, b in expected[name]]
    require([(h["path"], h["byte_start"], h["byte_end"]) for h in hits] == coords
            and all(h["pattern"] == 0 and h["encoding"] == SOURCES[h["path"]][0]
                    and h["sha256"] == sha(before[h["path"]]) for h in hits), "wrong ranges")
    check_disk(before)
    start = perf_counter_ns()
    edit(root, hits)
    times["edit"] = perf_counter_ns() - start
    result = cli("verify", first["id"], "--exact-replacement", "--same-index", "--compact", "--ascii-json")
    require(result["verdict"] == "passed" and result["compact"]
            and result["counts"] == [0, HITS + len(SOURCES)]
            and result["index_entries"]["verdict"] == "passed"
            and result["replacement"]["verified_replacements"] == HITS, "wrong verification")
    check_disk(after)
    times["total"] = sum(times.values())
    return times


def compare(exe, git, direct, extra):
    def once(arm):
        with tempfile.TemporaryDirectory(prefix="sash-entry-") as folder:
            return run(Path(folder).resolve(), exe, git, direct, extra, arm)

    if not extra:
        once("negative")
    for arm in ARMS:
        once(arm)
    rows = []
    for i in range(PAIRS):
        order = ARMS if i % 2 == 0 else ARMS[::-1]
        rows.append(dict(first=order[0], **{arm: once(arm) for arm in order}))
    summary = {}
    for stage in rows[0]["path"]:
        diff = [r["path"][stage] - r["direct"][stage] for r in rows]
        summary[stage] = dict(median_ns={a: median(r[a][stage] for r in rows) for a in ARMS},
                              median_path_minus_direct_ns=median(diff),
                              direct_faster=sum(d > 0 for d in diff))
    return dict(files_in_scope=5 + extra, tracked=4 + extra, untracked=1, ignored=1,
                old_hits=HITS, summary=summary, pairs_ns=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("exe", "direct", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    # Match Sash's absolute PATH search. Never try the current directory.
    found = next((Path(p) / "git.exe" for p in os.get_exec_path()
                  if Path(p).is_absolute() and (Path(p) / "git.exe").is_file()), None)
    if os.name != "nt" or not found or not args.direct.is_absolute() or args.output.exists():
        parser.error("need Windows, Git on PATH, absolute direct Git and a fresh output file")
    git = found.resolve(strict=True)
    direct = args.direct.resolve(strict=True)
    exe = args.exe.resolve(strict=True)
    require(git.parent.name.lower() == "cmd" and direct == git.parents[1] / "mingw64/bin/git.exe",
            "expected cmd and mingw64 entries in the same installation")
    programs = dict(sash=exe, path=git, direct=direct)

    def hashes():
        paths = dict(**programs, script=Path(__file__), fixture=Path(pages.__file__))
        return {k: sha(p.read_bytes()) for k, p in paths.items()}

    start = hashes()
    versions = {}
    for arm, path in programs.items():
        v = subprocess.check_output([path, "--version"], timeout=20).decode("ascii").strip()
        require(re.fullmatch(r"(?:sash|git version) [0-9][a-zA-Z0-9.+-]*", v), "unexpected version")
        versions[arm] = v
    require(versions["path"] == versions["direct"], "Git version mismatch")
    cases = [compare(exe, git, direct, extra) for extra in (0, 1024)]
    require(start == hashes(), "input drift")
    report = dict(schema=1, synthetic=True, model_sessions=0, python=platform.python_version(),
                  versions=versions, sha256=start, warmups_per_arm=1, cases=cases,
                  scope="Fresh equivalent Windows fixtures. PATH cmd wrapper versus SASH_GIT_EXE "
                  "mingw64 entry. CLI times include launch through captured output and exit. Total "
                  "sums full find, Python byte edits and compact exact verification with same index. "
                  "Excludes setup, parsing and external grading. Positive paired deltas favor direct.")
    with args.output.open("x", encoding="utf8", newline="\n") as stream:
        json.dump(report, stream, indent=2)
        stream.write("\n")


if __name__ == "__main__":
    main()
