"""Compare tracked edits, rename and ignore handling in a disposable repository."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main(exe, root):
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_OPTIONAL_LOCKS="0")

    def git(*args):
        subprocess.run(["git", *args], cwd=root, env=env, check=True,
                       capture_output=True, timeout=15)

    def inventory():
        before = (root / ".git/index").read_bytes()
        data = subprocess.check_output([exe, "changes", "--json"], cwd=root, env=env, timeout=35)
        if before != (root / ".git/index").read_bytes():
            raise ValueError("index changed")
        return json.loads(data)

    git("init", "--quiet", "--template=")
    (root / ".gitignore").write_bytes(b"ignored\n")
    (root / "old.txt").write_bytes(b"moved\n")
    path = root / "both"
    path.write_bytes(b"base\n")
    git("add", "--", ".gitignore", "old.txt", "both")
    git("-c", "user.name=Sash Fixture", "-c", "user.email=fixture@example.invalid",
        "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "Synthetic base")
    if inventory()["clean"] is not True:
        raise ValueError("clean tree expected")
    git("mv", "old.txt", "新 name.txt")
    path.write_bytes(b"changed in index\n")
    git("add", "--", "both")
    path.write_bytes(b"changed again\n")
    (root / "untracked").write_bytes(b"new")
    (root / "ignored").write_bytes(b"ignored")
    report = inventory()
    rows = {c["path"]: c for c in report["changes"]}
    if (report["clean"] is not False or report["complete"] is not True or len(rows) != 3
            or rows["both"]["xy"] != "MM" or rows["新 name.txt"]["source"] != "old.txt"
            or rows["untracked"]["kind"] != "untracked"):
        raise ValueError(report)
    print("PASS changes, rename, mixed stage, ignored and untracked names, unchanged index")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sash-status-") as tmp:
        main(Path(sys.argv[1]).resolve(strict=True), Path(tmp).resolve())
