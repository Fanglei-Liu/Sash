"""Opt-in filesystem link checks, using temporary targets outside the fixture root."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def check(exe: Path) -> dict:
    exe = exe.resolve(strict=True)
    notes = {}
    if os.name == "nt":
        script = Path(__file__).resolve().parents[2] / "scripts" / "windows-paths.py"
        p = subprocess.run([sys.executable, "-I", "-B", script, exe], timeout=90,
                           stdin=subprocess.DEVNULL, capture_output=True)
        if p.returncode or b"PASS ancestor junction" not in p.stdout:
            raise ValueError("junction check failed or fixture unavailable")
        notes["junction"] = (
            "A junction replaced a tracked ancestor. Three scopes flagged the link "
            "without returning the outside hit. All three rechecks declined absence.")
    with tempfile.TemporaryDirectory(prefix="sash-links-") as folder:
        temp = Path(folder).resolve()
        work = temp / "work"
        work.mkdir()
        outside = temp / "outside"
        outside.mkdir()
        target = outside / "example"
        target.write_bytes(b"TOKEN OUTSIDE_CANARY")
        env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
        env.update(SASH_STATE_DIR=str(temp / "state"), GIT_CONFIG_NOSYSTEM="1",
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")
        (work / "file").write_bytes(b"placeholder")
        (work / "dir").mkdir()
        (work / "dir" / "example").write_bytes(b"placeholder")
        for args in (["init", "-q", "--template="], ["add", "--", "file", "dir"]):
            subprocess.run(["git", *args], cwd=work, env=env, stdin=subprocess.DEVNULL,
                           check=True, timeout=20, capture_output=True)
        (work / "file").rename(temp / "original-file")
        (work / "dir").rename(temp / "original-dir")
        try:
            (work / "file").symlink_to(target)
            (work / "dir").symlink_to(outside, target_is_directory=True)
        except OSError as exc:
            if os.name == "nt" and exc.winerror == 1314:
                return notes
            raise
        p = subprocess.run([exe, "read", "file", "dir/example", "--json"], cwd=work,
                           stdin=subprocess.DEVNULL, capture_output=True, timeout=20, env=env)
        batch = json.loads(p.stdout)
        if (p.returncode != 2 or batch["complete"] or b"OUTSIDE_CANARY" in p.stdout + p.stderr
                or [item["path"] for item in batch["items"]] != ["file", "dir/example"]
                or any(item["issue"] != "link_or_reparse_point" or item["text"]
                       or item["sha256"] is not None for item in batch["items"])):
            raise ValueError("unexpected symbolic link result in direct read")
        for scope in ("directory", "tracked", "working"):
            p = subprocess.run([exe, "find", "TOKEN", "--scope", scope, "--json"],
                               cwd=work, stdin=subprocess.DEVNULL, capture_output=True,
                               timeout=20, env=env)
            data = json.loads(p.stdout)
            flagged = {i["path"] for i in data["issues"] if i["reason"] == "link_or_reparse_point"}
            ancestor = "dir" if scope == "directory" else "dir/example"
            if (p.returncode != 2 or data["cli_exit"] != 2 or data["total"] or data["files_read"]
                    or data["complete"] or b"OUTSIDE_CANARY" in p.stdout + p.stderr
                    or not {"file", ancestor} <= flagged):
                raise ValueError(f"unexpected symbolic link result in {scope}")
        notes["symlink"] = "Three scopes flagged both file and directory symlinks with zero files read."
    return notes


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve(strict=True)
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    observations = check(exe)
    if digest != hashlib.sha256(exe.read_bytes()).hexdigest():
        sys.exit("executable changed")
    print(json.dumps(dict(candidate_sha256=digest, observations=observations,
                          missing=sorted({"junction", "symlink"} - observations.keys()))))
