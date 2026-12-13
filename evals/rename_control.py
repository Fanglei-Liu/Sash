"""Compare clean UTF-8 rename workflows. Run with Python 3.9+, Git, rg and a Sash path."""
import hashlib
import json
from pathlib import Path
import platform
from statistics import median
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from paired_recheck import corpus, isolated_env, invoke, require


ARMS = ("git", "rg", "tracked", "directory")
NAMES = ("OLD_FLAG", "NEW_FLAG")


def run(exe, root, count):
    env = isolated_env(root)
    repo = root / "worktree"
    repo.mkdir()
    invoke(repo, env, ["git", "init", "--quiet", "--template="])
    edits, size = corpus(repo, count)
    original = {path: path.read_bytes() for path in edits}
    invoke(repo, env, ["git", "add", "--force", "--", "."])
    # The fixtures guarantee all sources are tracked, readable UTF-8, with
    # no other inputs, symlinks, concurrent writers or ignored source files.
    expected = [sorted((p.relative_to(repo).as_posix(), 3 * i + 1,
                        ("配置项 = " if i % 2 else "setting = ") + term)
                       for i, p in enumerate(edits)) for term in NAMES]
    commands = {
        "git": ["git", "-c", "core.quotePath=false", "grep", "--no-color", "--no-textconv",
                "-n", "-F", "-e", NAMES[0], "-e", NAMES[1], "--"],
        "rg": ["rg", "--no-config", "--no-heading", "--color", "never", "-n",
               "-F", "-e", NAMES[0], "-e", NAMES[1], "."],
    }

    def one(tool, previous=None):
        start = perf_counter_ns()
        if tool in commands:
            args = commands[tool]
        elif previous is None:
            args = [exe, "find", NAMES[0], "--also", NAMES[1], "--json", "--scope", tool]
        else:
            args = [exe, "verify", previous, "--expect-all", "absent,present", "--json", "--no-store"]
        proc = subprocess.run(args, cwd=repo, env=env, stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=30)
        require(proc.returncode == 0 and not proc.stderr, f"{tool} execution failure")
        raw = proc.stdout
        if tool in commands:
            rows = [line.split(":", 2) for line in raw.decode().splitlines()]
            actual = sorted((p.replace("\\", "/").removeprefix("./"), int(line), text)
                            for p, line, text in rows)
            key = "rescan"
        else:
            data = json.loads(raw)
            actual = sorted((h["path"], h["line"], h["text"]) for h in data["hits"])
            key = data["id"]
        elapsed = perf_counter_ns() - start
        require(actual == expected[int(previous is not None)], f"{tool} wrong matches")
        if tool not in commands:
            require(data["complete"] and data["files_read"] == count, "coverage")
            require(data["query"]["scope"] == tool, "scope")
            if previous is not None:
                require(data["verdict"] == "passed" and data["baseline_id"] == previous, "verdict")
            else:
                require(key, "missing ID")
        return elapsed, len(raw), key

    results = []
    # Negative rounds warm the filesystem. In the eight measured rounds
    # each tool occupies each slot and follows every other tool twice.
    for rnd in range(-2, 8):
        for n in (0, 1, 3, 2):
            tool = ARMS[(rnd + n) % 4]
            for p, raw in original.items():
                p.write_bytes(raw)
            first, b1, key = one(tool)
            for p, raw in edits.items():
                p.write_bytes(raw)
            second, b2, _ = one(tool, key)
            results.append(dict(round=rnd, tool=tool, first_ns=first, second_ns=second,
                                total_ns=first + second, bytes=b1 + b2))
    summary = {}
    for tool in ARMS:
        measured = [r for r in results if r["round"] >= 0 and r["tool"] == tool]
        summary[tool] = {f"{part}_ms": round(median(r[f"{part}_ns"] for r in measured) / 1e6, 2)
                         for part in ("first", "second", "total")}
        summary[tool]["bytes"] = median(r["bytes"] for r in measured)
    return dict(files=count, size=size, medians=summary, rounds=results)


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve(strict=True)
    report = dict(os=platform.system(), python=platform.python_version(),
                  sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                  versions=[subprocess.check_output([tool, "--version"]).decode().splitlines()[0]
                            for tool in (exe, "git", "rg")], runs=[])
    for count in (48, 768):
        with tempfile.TemporaryDirectory(prefix="sash-rename-") as folder:
            report["runs"].append(run(exe, Path(folder).resolve(), count))
    print(json.dumps(report, indent=2))
