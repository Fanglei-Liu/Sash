"""Verify a rename in a disposable Git worktree using a local Sash binary."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


WORKFLOW = ".github/workflows/ci.yml"
LEGACY = "legacy.ini"
BROKEN = "notes.txt"


def demo(exe, git, folder):
    repo = folder / "worktree"
    repo.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(
        GIT_CONFIG_NOSYSTEM="1",
        GIT_CONFIG_GLOBAL=os.devnull,
        GIT_TERMINAL_PROMPT="0",
        SASH_STATE_DIR=str(folder / "state"),
    )

    def run(*args):
        return subprocess.run(
            args, cwd=repo, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=30
        )

    def observe(args, code, verdict, hits, gaps):
        print("  sash", *args)
        result = run(exe, *args)
        if result.returncode != code:
            detail = (result.stderr or result.stdout).decode(errors="replace")
            raise RuntimeError(f"expected exit {code}, got {result.returncode}: {detail[:500]}")
        if not result.stdout.strip():
            detail = result.stderr.decode(errors="replace")
            raise RuntimeError(f"no JSON from sash {args[0]}: {detail[:500]}")
        report = json.loads(result.stdout.decode("utf-8"))
        actual = {
            "verdict": report["verdict"],
            "complete": report["complete"],
            "total": report["total"],
            "hits": sorted(hit["path"] for hit in report["hits"]),
            "gaps": sorted(issue["path"] for issue in report["issues"]),
        }
        print(f"  exit={result.returncode}", json.dumps(actual))
        expected = dict(
            verdict=verdict, complete=not gaps, total=len(hits), hits=sorted(hits), gaps=sorted(gaps)
        )
        if actual != expected or type(actual["complete"]) is not bool or type(actual["total"]) is not int:
            raise RuntimeError(f"expected {expected}")
        return report

    run(git, "init", "--quiet", "--template=").check_returncode()
    workflow = repo / WORKFLOW
    workflow.parent.mkdir(parents=True)
    workflow.write_bytes(b"env:\n  OLD_FLAG: '1'\n")
    legacy = repo / LEGACY
    legacy.write_bytes("配置项=OLD_FLAG\r\n".encode("gbk"))
    notes = repo / BROKEN
    notes.write_bytes(b"mode=\xff\x80\n")
    run(git, "add", "--force", "--", WORKFLOW, LEGACY, BROKEN).check_returncode()

    print("1. Find the old name in tracked files, including the .github workflow.")
    first = observe(
        ["find", "OLD_FLAG", "--encoding", "legacy.ini=gbk", "--json"],
        2, "observed", [WORKFLOW, LEGACY], [BROKEN],
    )
    if not isinstance(first["id"], str) or not first["id"].strip():
        raise RuntimeError("find did not return a usable result ID")
    verify = ["verify", first["id"], "--expect", "absent", "--json"]

    print("2. Update the workflow. The GBK file still contains the old name.")
    workflow.write_bytes(b"env:\n  NEW_FLAG: '1'\n")
    observe(verify, 1, "failed", [LEGACY], [BROKEN])

    print("3. Update the GBK file. The notes still cannot be decoded.")
    legacy.write_bytes("配置项=NEW_FLAG\r\n".encode("gbk"))
    observe(verify, 2, "unknown", [], [BROKEN])

    print("4. Restore the notes from known good UTF-8 content.")
    notes.write_bytes(b"mode=ready\n")
    observe(verify, 0, "passed", [], [])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="path to the Sash executable")
    exe = parser.parse_args().exe.resolve()
    if not exe.is_file():
        parser.error(f"no executable at {exe}")
    git = shutil.which("git")
    if not git:
        parser.error("Git is required on PATH")
    try:
        with tempfile.TemporaryDirectory(prefix="sash-demo-") as folder:
            demo(exe, Path(git).resolve(), Path(folder).resolve())
    except subprocess.CalledProcessError as error:
        parser.exit(1, f"Git failed: {error.stderr.decode(errors='replace')}\n")
    except (OSError, subprocess.TimeoutExpired, RuntimeError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"Demo failed: {error}\n")


if __name__ == "__main__":
    main()
