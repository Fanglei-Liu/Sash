"""Exercise a replaced ancestor and case-only rename on Windows with a local fixture."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def check(exe, temp):
    work, outside = temp / "work", temp / "outside"
    work.mkdir()
    outside.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(SASH_STATE_DIR=str(temp / "state"), GIT_CONFIG_NOSYSTEM="1",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0",
               HOME=str(temp), USERPROFILE=str(temp), XDG_CONFIG_HOME=str(temp))
    git = shutil.which("git.exe")
    pwsh = shutil.which("pwsh.exe")
    require(git and pwsh, "needs Git and PowerShell 7 on PATH")

    def run(argv, code=0, settings=env):
        p = subprocess.run(argv, env=settings, cwd=work, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=30)
        require(p.returncode == code, f"unexpected exit {p.returncode}, expected {code}")
        require(b"OUTSIDE_CANARY" not in p.stdout + p.stderr, "unexpected outside evidence")
        return p.stdout

    run([git, "init", "--quiet", "--template="])
    for i in range(48):
        (work / f"file{i:02}.ini").write_bytes(b"ordinary\n")
    (work / "src").mkdir()
    (work / "src" / "item.ini").write_bytes(b"OLD\n")
    (work / "Case.ini").write_bytes(b"no match\n")
    run([git, "add", "--", "."])
    baselines = {}
    for scope in ("tracked", "working", "directory"):
        raw = run([exe, "find", "OLD", "--scope", scope, "--json"])
        data = json.loads(raw)
        require(data["total"] == 1 and data["files_read"] == 50 and data["complete"],
                "bad baseline")
        baselines[scope] = data["id"]

    (work / "src").rename(temp / "saved")
    (work / "Case.ini").rename(work / "shift")
    (work / "shift").rename(work / "case.ini")
    (outside / "item.ini").write_bytes(b"OLD OUTSIDE_CANARY\n")
    run([pwsh, "-NoProfile", "-NonInteractive", "-Command",
         "New-Item -ItemType Junction -Path src -Target (Resolve-Path -LiteralPath ../outside).Path "
         "-ErrorAction Stop | Out-Null"], settings=None)
    batch = json.loads(run([exe, "read", "src", "src/item.ini", "file00.ini", "--json"], 2))
    require(not batch["complete"] and [i["issue"] for i in batch["items"]]
            == ["link_or_reparse_point", "link_or_reparse_point", None]
            and all(i["sha256"] is None and not i["text"] for i in batch["items"][:2])
            and batch["items"][2]["text"] == "ordinary\n", "direct junction read")
    for scope, baseline in baselines.items():
        for request in (["find", "OLD", "--scope", scope], ["verify", baseline]):
            data = json.loads(run([exe, *request, "--json"], 2))
            issues = {(x["path"], x["reason"]) for x in data["issues"]}
            path = "src" if scope == "directory" else "src/item.ini"
            require((path, "link_or_reparse_point") in issues, "ancestor junction missed")
            if scope != "directory":
                # A case-sensitive volume may instead report a missing tracked path.
                reason = "ambiguous_git_path" if (work / "Case.ini").exists() else "not_found"
                require(("Case.ini", reason) in issues, "tracked spelling mismatch missed")
            require(not data["complete"] and data["total"] == 0, "unsafe count")
            if request[0] == "verify":
                require(data["verdict"] == "unknown", "gap cannot prove absence")
    print("PASS ancestor junction, case-only rename, three scopes and rechecks")


if __name__ == "__main__":
    if os.name != "nt":
        sys.exit("This check requires Windows.")
    with tempfile.TemporaryDirectory(prefix="sash-paths-") as folder:
        check(Path(sys.argv[1]).resolve(strict=True), Path(folder).resolve())
