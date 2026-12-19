"""Check exact edit and index verdicts on a disposable working tree."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from paired_recheck import CHANGED, invoke, require
from strict_recheck import Fixture, canonical


def run(fixture, exe, args, expected=0):
    proc = subprocess.run([exe, *args], cwd=fixture.repo, env=fixture.env,
                          stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    require(proc.returncode == expected and not proc.stderr, "wrong exit or diagnostic")
    data = json.loads(proc.stdout)
    require(data["id"] and data["complete"] is True and not data["issues"]
            and data["files_read"] == fixture.files and data["cli_exit"] == expected
            and data.get("compact", False) == (expected == 0), "incomplete result")
    return data


def check(fixture, exe, git):
    def staged():
        return invoke(fixture.repo, fixture.env, [git, "ls-files", "--stage", "-z"])[1]

    def location(hit):
        return [hit[key] for key in ("path", "line", "column", "pattern", "text")]

    original_index = staged()
    data = run(fixture, exe, ["find", "OLD_FLAG", "--also", "NEW_FLAG",
                              "--scope", "working", "--compact"])
    key = data["id"]
    require(isinstance(key, str) and data["verdict"] == "observed"
            and data["query"]["scope"] == "working" and data["boundary"] == "git_root"
            and data["capture_complete"] and not data["has_more"]
            and data["counts"] == [CHANGED, 0], "incorrect coverage or counts")
    expected = sorted(map(location, fixture.hits[0].values()))
    require(canonical(list(map(location, data["hits"]))) == canonical(expected),
            "incorrect edit locations")

    def verify(content="passed", index="passed", lost=0):
        failure = int("failed" in (content, index))
        result = run(fixture, exe, ["verify", key, "--exact-replacement", "--same-index",
                                    "--compact"], failure)
        edits = result["replacement"]
        require(result["baseline_id"] == key and result["observation"] == "rechecked"
                and result["verdict"] == ("failed" if failure else "passed")
                and result["index_entries"]["verdict"] == index
                and result["counts"] == [0, CHANGED], "wrong staged or combined verdict")
        require(edits["checked_files"] == edits["baseline_files_read"] == fixture.files
                and edits["complete"] and edits["unavailable_count"] == 0
                and edits["mismatch_count"] == int(content == "failed")
                and edits["confirmed_counts"] == [0, CHANGED]
                and edits["original_occurrences"] == CHANGED
                and edits["verified_replacements"] == CHANGED - lost
                and edits["verdict"] == content, "wrong exact coverage")

    for path, raw in fixture.edited.items():
        path.write_bytes(raw)
    verify()
    require(staged() == original_index, "clean verification altered staging")

    # Each fault keeps the literal counts unchanged.
    other = fixture.repo / "src" / "module 08.txt"
    clean = other.read_bytes()
    other.write_bytes(clean.replace(b"\r\n", b"\n", 1))
    verify(content="failed")
    other.write_bytes(clean)

    changed = fixture.repo / "src" / "module 04.txt"
    edited = fixture.edited[changed]
    moved = edited.replace(b"NEW_FLAG", b"value_00").replace(b"value_00", b"NEW_FLAG", 1)
    require(moved != edited and moved.count(b"NEW_FLAG") == 1, "wrong fault mutation")
    changed.write_bytes(moved)
    verify(content="failed", lost=1)
    changed.write_bytes(edited)
    require(staged() == original_index, "content checks altered staging")

    invoke(fixture.repo, fixture.env, [git, "add", "--", "src/module 00.txt"])
    modified = staged()
    require(modified != original_index, "missing index change")
    verify(index="failed")
    require(staged() == modified, "verification changed the index")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path)
    args = parser.parse_args()
    exe = args.sash.resolve(strict=True)
    path = shutil.which("git")
    if not path:
        parser.error("Git required")
    git = Path(path).resolve()
    with tempfile.TemporaryDirectory(prefix="sash-faults-") as folder:
        fixture = Fixture(Path(folder).resolve() / "sample", git, 48, "working")
        fixture.env["PATH"] = str(git.parent) + os.pathsep + fixture.env.get("PATH", "")
        fixture.env["SASH_STATE_DIR"] = str(Path(folder) / "state")
        check(fixture, exe, git)
    print("PASS exact edit, line-ending drift, moved match and independent index drift")


if __name__ == "__main__":
    main()
