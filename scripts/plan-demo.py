"""Run python -B scripts/plan-demo.py PATH_TO_SASH with Python 3.9+ and Git.

Sash plans and verifies. Python writes only the fixed examples it creates.
Use trusted binaries. These writes assume a private, disposable directory
with no concurrent writers and provide no multi-file transaction.
"""
import argparse
import codecs
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile


OLD, NEW = "旧值", "新标识"
TARGETS = {
    "labels.txt": ("utf-8", codecs.BOM_UTF8),
    "forms.txt": ("utf-16le", codecs.BOM_UTF16_LE),
    "print.txt": ("utf-16be", codecs.BOM_UTF16_BE),
    "legacy.ini": ("gbk", b""),
}
EDITS = 2 * len(TARGETS)


def examples(term):
    text = f"名称={term}\r\n备用={term}\r\n"
    files = {name: bom + text.encode(codec) for name, (codec, bom) in TARGETS.items()}
    files["history.txt"] = f"{OLD}\n{NEW}\n".encode("utf-8")
    return files


def require(ok, message):
    if not ok:
        raise ValueError(message)


def project(item, source, codec):
    """Use offsets in the original bytes, even when the replacement is longer."""
    require(item["encoding"] == codec and item["before_sha256"] == sha256(source).hexdigest(),
            "unexpected encoding or source digest")
    replacement = bytes.fromhex(item["replacement_hex"])
    require(replacement == NEW.encode(codec) and len(item["ranges"]) == 2, "unexpected edits")
    result, cursor = bytearray(), 0
    for start, end in item["ranges"]:
        require(type(start) is type(end) is int and cursor <= start < end <= len(source)
                and source[start:end] == OLD.encode(codec), "invalid original byte range")
        result.extend(source[cursor:start])
        result.extend(replacement)
        cursor = end
    result.extend(source[cursor:])
    require(item["after_sha256"] == sha256(result).hexdigest(), "wrong target digest")
    return bytes(result)


def environment(folder, git):
    home = folder / "home"
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if k.upper() in
           {"PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PROGRAMFILES"}}
    env["PATH"] = str(git.parent) + os.pathsep + os.environ.get("PATH", "")
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME", "TMP", "TEMP", "TMPDIR"):
        env[key] = str(home)
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1",
               GIT_OPTIONAL_LOCKS="0", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0",
               GIT_CEILING_DIRECTORIES=str(folder), SASH_STATE_DIR=str(folder / "state"))
    return env


def demo(exe, git):
    with tempfile.TemporaryDirectory(prefix="sash-plan-") as tmp:
        folder = Path(tmp).resolve()
        repo = folder / "repo"
        repo.mkdir()
        options = dict(cwd=repo, env=environment(folder, git), stdin=subprocess.DEVNULL,
                       capture_output=True, timeout=30, check=True)

        def sash(*args):
            result = subprocess.run([exe, *args, "--ascii-json"], **options)
            doc = json.loads(result.stdout.decode("ascii"))
            require(not result.stderr and doc["cli_exit"] == 0 and doc["complete"] is True
                    and doc["boundary"] == "git_root" and doc["index_entries"]["verdict"] == "passed",
                    f"incomplete {args[0]} or index check")
            return doc

        before, after = examples(OLD), examples(NEW)
        subprocess.run([git, "init", "--quiet", "--template="], **options)
        for name, data in before.items():
            (repo / name).write_bytes(data)
        subprocess.run([git, "-c", "core.autocrlf=false", "add", "--", *before], **options)
        index = (repo / ".git/index").read_bytes()

        def inspect(expected):
            require({p.name for p in repo.iterdir()} == set(expected) | {".git"}, "unexpected files")
            require((repo / ".git/index").read_bytes() == index, "Git index changed")
            files = {}
            for name in expected:
                path = repo / name
                require(path.resolve(strict=True) == path and path.is_file() and path.stat().st_nlink == 1,
                        f"unsafe fixture path {name}")
                files[name] = path.read_bytes()
            require(files == expected, "unexpected working bytes")
            return files

        print("1. Plan changes in four encodings and preserve the first line of history.txt.")
        plan = sash("find", OLD, "--also", NEW, "--scope", "tracked", "--encoding", "legacy.ini=gbk",
                    "--keep-line", "history.txt:1", "--plan")
        saved = plan["baseline_id"]
        require(re.fullmatch(r"R[A-Za-z0-9]{24}", saved) and plan["kind"] == "replacement_plan"
                and plan["verdict"] == "observed" and plan["scope"] == "tracked"
                and (plan["old"], plan["new"]) == (OLD, NEW) and plan["counts"] == [EDITS + 1, 1]
                and plan["files_checked"] == len(before) and plan["planned_replacements"] == EDITS
                and plan["protected_occurrences"] == 1 and plan["verify_keep_lines"] == [], "wrong plan")
        items = {item["path"]: item for item in plan["files"]}
        require(items.keys() == TARGETS.keys() and len(plan["files"]) == len(TARGETS), "wrong targets")

        # Only fixed names enter filesystem calls. Check every image before the first write.
        sources = inspect(before)
        updates = {name: project(items[name], sources[name], codec)
                   for name, (codec, _) in TARGETS.items()}
        require({**sources, **updates} == after, "unexpected target bytes")
        print(f"2. Apply {EDITS} checked replacements in the temporary repository.")
        for name in TARGETS:
            data = updates[name]
            require((repo / name).write_bytes(data) == len(data), "short write")

        print("3. Verify against the original ID and independently check every file and the index.")
        check = sash("verify", saved, "--exact-replacement", "--same-index", "--compact")
        replacement, summary = check["replacement"], check["edit_summary"]
        require(check["baseline_id"] == saved and check["verdict"] == replacement["verdict"] == "passed"
                and replacement["complete"] is True and replacement["checked_files"] == len(after)
                and replacement["verified_replacements"] == EDITS and check["counts"] == [1, EDITS + 1]
                and not check["issues"] and summary["protected_occurrences"] == 1
                and not summary["changed_paths_truncated"] and summary["changed_paths"] == sorted(TARGETS)
                and not summary["old_locations_truncated"]
                and summary["old_locations"] == [{"path": "history.txt", "line": 1, "column": 1}],
                "unexpected verification result")
        inspect(after)
        print("Passed. One protected occurrence remains and the Git index is unchanged.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="path to the Sash executable")
    args = parser.parse_args()
    git_path = shutil.which("git")
    if not git_path or not args.exe.is_file():
        parser.error("provide a Sash executable with plan support and install Git on PATH")
    demo(args.exe.resolve(), Path(git_path).resolve())
