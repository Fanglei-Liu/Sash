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
        try:
            (work / "file").symlink_to(target)
            (work / "dir").symlink_to(outside, target_is_directory=True)
        except OSError as exc:
            if os.name == "nt" and exc.winerror == 1314:
                return notes
            raise
        p = subprocess.run([exe, "find", "TOKEN", "--scope", "directory", "--json"],
                           cwd=work, stdin=subprocess.DEVNULL, capture_output=True, timeout=20,
                           env=dict(os.environ, SASH_STATE_DIR=str(temp / "state")))
        data = json.loads(p.stdout)
        if (p.returncode != 2 or data["cli_exit"] != 2 or data["total"] or data["files_read"]
                or data["complete"] or b"OUTSIDE_CANARY" in p.stdout + p.stderr
                or {(i["path"], i["reason"]) for i in data["issues"]} !=
                {("file", "link_or_reparse_point"), ("dir", "link_or_reparse_point")}):
            raise ValueError("unexpected symbolic link result")
        notes["symlink"] = "Both file and directory symlinks were reported with zero files read."
    return notes


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve(strict=True)
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    observations = check(exe)
    if digest != hashlib.sha256(exe.read_bytes()).hexdigest():
        sys.exit("executable changed")
    print(json.dumps(dict(candidate_sha256=digest, observations=observations,
                          missing=sorted({"junction", "symlink"} - observations.keys()))))
