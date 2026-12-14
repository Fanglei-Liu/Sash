"""Exercise the optional host editor in a private, disposable Git checkout."""
import argparse
import codecs
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


OLD, NEW = "旧值", "新标识"
TEXT = "src/设置 [test].txt"
FRESH = "unstaged.txt"

# Instrument only this child. Let Sash plan and verify the real checkout.
FAULT_DRIVER = """
import json, os, runpy, subprocess, sys
from pathlib import Path
phase = sys.argv[1]
del sys.argv[:2]
events, run, sync = [], subprocess.run, os.fsync

def record(argv, **kwargs):
    events.append(argv[1])
    result = run(argv, **kwargs)
    if phase == "plan" and argv[1] == "plan":
        doc = json.loads(result.stdout)
        del doc["supports_receipt"]
        result.stdout = json.dumps(doc).encode()
    if phase == "duplicate" and argv[1] == "verify":
        doc = json.loads(result.stdout)
        positions = doc["receipt"]["remaining"][-1]["positions"]
        positions[-1] = positions[0]
        result.stdout = json.dumps(doc).encode()
    return result

def inject(fd):
    events.append("sync")
    if phase == "write" and events.count("sync") == 2:
        raise OSError("simulated sync failure")
    sync(fd)
    if phase == "verify" and events.count("sync") == 4:
        Path("history.txt").write_bytes(b"external edit")

subprocess.run, os.fsync = record, inject
try:
    runpy.run_path(sys.argv[0], run_name="__main__")
finally:
    print(*events, file=sys.stderr)
"""


def images(value):
    text = f"标题={value}\r\n已有={NEW}\n重复={value}"
    return {
        TEXT: codecs.BOM_UTF8 + text.encode("utf-8"),
        "left.txt": codecs.BOM_UTF16_LE + text.encode("utf-16le"),
        "right.txt": codecs.BOM_UTF16_BE + text.encode("utf-16be"),
        "z.ini": text.encode("gbk"),
    }


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check(folder, git, exe, script):
    repo = folder / "project"
    (repo / "src").mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("GIT_", "SASH_"))}
    env.update(HOME=str(folder), USERPROFILE=str(folder), XDG_CONFIG_HOME=str(folder),
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1",
               GIT_OPTIONAL_LOCKS="0", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0",
               GIT_CEILING_DIRECTORIES=str(folder), SASH_STATE_DIR=str(folder / "state"))
    options = dict(env=env, cwd=repo, capture_output=True, timeout=40, stdin=subprocess.DEVNULL)

    def run_git(*args):
        subprocess.run([git, "-c", "core.autocrlf=false", *args], check=True, **options)

    def baseline(scope, *args, new=NEW):
        result = subprocess.run([exe, "find", OLD, "--also", new, "--scope", scope, *args,
                                 "--compact", "--ascii-json"], check=True, **options)
        doc = json.loads(result.stdout.decode("ascii"))
        require(doc["complete"] and doc["baseline"]["index_ready"] and doc["baseline"]["exact_ready"],
                f"unexpected baseline {doc}")
        return doc["id"]

    def contents():
        # Check every byte, including HEAD, staged entries, objects and untracked files.
        return {p.relative_to(repo).as_posix(): None if p.is_dir() else p.read_bytes()
                for p in repo.rglob("*")}

    def edit(saved, targets, *, scope="tracked", old=OLD, new=NEW, count=8, extra=(),
             expected=None, usage=False, flags=("-I", "-S"), fault=None):
        before = contents()
        driver = ["-c", FAULT_DRIVER, fault] if fault else []
        args = [sys.executable, *flags, "-B", *driver, script, saved, "--sash", exe,
                "--old", old, "--new", new, "--scope", scope, "--expect", str(count), *extra]
        if targets is not None:
            args.extend(["--write", *targets])
        result = subprocess.run(args, **options)
        require(contents() == {**before, **(expected or {})}, f"unexpected disk changes for {args}")
        if fault:
            phase = "verify" if fault in ("duplicate", "overflow") else fault
            events = {"plan": b"plan", "write": b"plan sync sync",
                      "verify": b"plan" + b" sync" * len(targets) + b" verify"}[phase]
            require(result.returncode == 1 and events in result.stderr.splitlines(),
                    f"unexpected calls {result.stderr!r} {result.stdout!r}")
            doc = json.loads(result.stdout.decode("ascii"))
            require(doc["verdict"] == "stopped" and doc["phase"] == phase
                    and doc["baseline_id"] == saved, f"wrong failure {doc}")
            return doc
        if expected is None:
            require(result.returncode != 0, f"accepted unsafe input {args}")
            if usage:
                require(result.returncode == 2 and b"usage:" in result.stderr, "expected usage error")
            else:
                doc = json.loads(result.stdout.decode("ascii"))
                require(doc["verdict"] != "passed" and doc["written"] == []
                        and doc["partial_path"] is None, f"wrong refusal {doc}")
            return

        require(result.returncode == 0, f"host edit failed {result.stdout!r} {result.stderr!r}")
        doc = json.loads(result.stdout.decode("ascii"))
        proof = doc["verification"]
        require(doc["verdict"] == proof["verdict"] == proof["replacement"]["verdict"] == "passed"
                and doc["baseline_id"] == proof["baseline_id"] == saved
                and sorted(doc["written"]) == sorted(expected) and proof["complete"]
                and proof["index_entries"]["verdict"] == "passed"
                and proof["replacement"]["verified_replacements"] == count
                and proof["edit_summary"]["protected_occurrences"] == 1,
                f"incomplete verification {doc}")
        require(("receipt" in proof) == ("--receipt" in extra), "wrong receipt mode")
        return proof

    run_git("init", "--quiet", "--template=")
    original = images(OLD)
    targets = list(original)
    for name, data in original.items():
        (repo / name).write_bytes(data)
    (repo / "history.txt").write_bytes(OLD.encode())
    run_git("add", "--", ".")
    run_git("-c", "user.name=Sash Fixture", "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "fixture")

    # Keep three distinct versions of a target in HEAD, the index and the worktree.
    (repo / TEXT).write_bytes(b"staged\r\n")
    run_git("add", "--", "src")
    (repo / TEXT).write_bytes(original[TEXT] + b"\r\nworking")
    (repo / FRESH).write_bytes(f"{OLD}\n{OLD}\r\n".encode())
    saved = baseline("tracked", "--encoding", "z.ini=gbk", "--keep-line", "history.txt:1")
    edit(saved, targets, flags=("-I",))
    edit(saved, targets, flags=("-S",))
    edit(saved, None, usage=True)
    edit(saved, targets, extra=("--write", "history.txt"), usage=True)
    edit(saved, targets, extra=("--expect", "7"), usage=True)
    edit(saved, targets[:-1])
    edit(saved, targets + ["history.txt"])
    edit(saved, targets + [targets[0]])
    edit(saved, ["src/../" + TEXT, *targets[1:]])
    edit(saved, targets, scope="working")
    edit(saved, targets, old=NEW + "x")
    edit(saved, targets, new=NEW + "x")
    edit(saved, targets, count=7)
    stopped = edit(saved, targets, extra=("--receipt",), fault="plan")
    require(stopped["reason"] == "receipt_unsupported" and not stopped["written"], stopped)

    # A bad last target must also block earlier files.
    last = repo / targets[-1]
    last.write_bytes(original[last.name] + b"!")
    edit(saved, targets)
    last.write_bytes(original[last.name])
    alias = folder / "alias"
    os.link(last, alias)
    edit(saved, targets)
    require(alias.read_bytes() == original[last.name], "changed an external hard link")
    alias.unlink()

    # Change only the index, restore the working bytes, then retry on a fresh ID.
    run_git("add", "--", "src")
    edit(saved, targets)
    print("PASS exact authorization, file drift, hard links and stage-only drift")
    (repo / TEXT).write_bytes(b"staged\r\n")
    run_git("add", "--", "src")
    (repo / TEXT).write_bytes(original[TEXT] + b"\r\nworking")
    saved = baseline("tracked", "--encoding", "z.ini=gbk", "--keep-line", "history.txt:1")
    expected = images(NEW)
    expected[TEXT] += b"\r\nworking"
    edit(saved, targets, expected=expected)
    edit(saved, targets)  # Replaying this same approval must stop.
    print("PASS four encodings, mixed newlines, saved exception and unchanged partial staging")

    saved = baseline("working", "--path", FRESH)
    edit(saved, [FRESH], scope="working", count=1, extra=("--keep-line", FRESH + ":1"),
         expected={FRESH: f"{OLD}\n{NEW}\r\n".encode()})
    # Use one native review for 101 matches, then pass its unchanged ID
    # to the packaged writer. Only the line under [archive] stays intact.
    name = "panel.ini"
    panel = f"[live]\n{OLD}\n" * 100 + f"[archive]\n# {OLD}\n"
    (repo / name).write_bytes(panel.encode())
    before = contents()
    result = subprocess.run([exe, "find", OLD, "--also", NEW, "--scope", "working",
                             "--path", name, "--limit", "100", "--context", "1",
                             "--review", "--preview-keep-prefix", "#", "--ascii-json"],
                            check=True, **options)
    review = json.loads(result.stdout.decode("ascii"))
    file, = review["review"]["files"]
    require(review["cli_exit"] == 0 and review["verdict"] == "observed"
            and review["counts"] == [101, 0] and review["complete"]
            and review["baseline"]["keep_on_verify"] and file["path"] == name
            and file["rows"] == [[i, [1], OLD] for i in range(2, 201, 2)] + [[202, [3], "# " + OLD]]
            and file["nearby"] == [[i, "[live]"] for i in range(1, 201, 2)] + [[201, "[archive]"]]
            and contents() == before, "incomplete or mutating native review")
    require(review["preview"] == {"rule": {"keep_prefix": "#"}, "expect": 100,
                                  "write": [name], "keep_lines": [name + ":202"]}, review["preview"])
    # The saved ID must not inherit the suggestion. Without the independent
    # line selection, the plan still has 101 edits and must refuse a count of 100.
    edit(review["id"], [name], scope="working", count=100, extra=("--receipt",))
    proof = edit(review["id"], [name], scope="working", count=100,
                 extra=("--keep-line", name + ":202", "--receipt"),
                 expected={name: panel.replace(OLD, NEW, 100).encode()})
    require(proof["counts"] == [1, 100] and proof["receipt"] == {
        "changed": [name], "remaining": [{"path": name, "positions": [[202, 3]]}]}, proof)
    print("PASS native review and 100 edits with one protected line")
    print("PASS packaged CLI rule preview and receipt after independent selection")

    # Both summary arrays truncate at 20. NEW contains OLD, so two positions
    # on each edited UTF-16 line remain, plus a wholly protected file.
    folder_name = "panels"
    (repo / folder_name).mkdir()
    names = [f"{folder_name}/温度-{i:02}.ini" for i in range(21)]
    kept = f"{folder_name}/保留.ini"
    (repo / kept).write_bytes(OLD.encode())
    nested = "新" + OLD
    before = codecs.BOM_UTF16_LE + ("🚢=" + OLD * 2).encode("utf-16le")
    after = codecs.BOM_UTF16_LE + ("🚢=" + nested * 2).encode("utf-16le")
    for name in names:
        (repo / name).write_bytes(before)
    saved = baseline("working", "--path", folder_name, "--limit", "1", "--hit-pattern", "0",
                     "--keep-line", kept + ":1", new=nested)
    proof = edit(saved, names[::-1], scope="working", new=nested, count=42,
                 extra=("--receipt",), expected=dict.fromkeys(names, after))
    groups = [{"path": path, "positions": [[1, 4], [1, 7]]} for path in names]
    groups.insert(0, {"path": kept, "positions": [[1, 1]]})
    require(proof["edit_summary"]["changed_paths_truncated"] and proof["edit_summary"]["old_locations_truncated"]
            and proof["counts"] == [43, 42] and proof["id"] != saved
            and proof["receipt"] == {"changed": names, "remaining": groups}, proof)

    # Alter only a position beyond the visible prefix. A malformed receipt
    # cannot invalidate the byte proof or trigger a second write.
    (repo / names[0]).write_bytes(codecs.BOM_UTF16_LE + (OLD * 22).encode("utf-16le"))
    saved = baseline("working", "--path", names[0], "--hit-pattern", "0", new=nested)
    stopped = edit(saved, [names[0]], scope="working", new=nested, count=22,
                   extra=("--receipt",), fault="duplicate",
                   expected={names[0]: codecs.BOM_UTF16_LE + (nested * 22).encode("utf-16le")})
    require(stopped["reason"] == "receipt_position" and "receipt" not in stopped["verification"]
            and stopped["written"] == [names[0]], stopped)

    # A successful edit can exceed hit retention. Keep the two independent
    # verdicts but do not offer an incomplete list as a receipt.
    triple = OLD * 3
    (repo / names[0]).write_bytes((OLD + "\n").encode() * 683)
    saved = baseline("working", "--path", names[0], "--hit-pattern", "0", new=triple)
    stopped = edit(saved, [names[0]], scope="working", new=triple, count=683,
                   extra=("--receipt",), fault="overflow", expected={names[0]: (triple + "\n").encode() * 683})
    proof = stopped["verification"]
    require(stopped["sash"]["reason"] == "receipt_incomplete_locations" and stopped["written"] == [names[0]]
            and proof["replacement"]["verdict"] == proof["index_entries"]["verdict"] == "passed"
            and proof["verdict"] == "unknown" and "receipt" not in proof, stopped)
    print("PASS complete edit receipt, capability check and no retries on unavailable positions")

    (repo / ".gitignore").write_bytes(f"# {OLD}\n".encode())
    saved = baseline("working", "--path", ".gitignore")
    edit(saved, [".gitignore"], scope="working", count=1)
    print("PASS untracked edit, late line exception and refusal to edit working ignore rules")

    for name, data in original.items():
        (repo / name).write_bytes(data)
    saved = baseline("tracked", "--encoding", "z.ini=gbk", "--keep-line", "history.txt:1")
    ordered = sorted(targets)
    after = images(NEW)
    partial = {name: after[name] for name in ordered[:2]}
    doc = edit(saved, targets, fault="write", expected=partial)
    require(doc["reason"] == "OSError" and doc["written"] == ordered[:1]
            and doc["partial_path"] == ordered[1] and "verification" not in doc, doc)
    for name in partial:
        (repo / name).write_bytes(original[name])
    saved = baseline("tracked", "--encoding", "z.ini=gbk", "--keep-line", "history.txt:1")
    doc = edit(saved, targets, fault="verify", expected={**after, "history.txt": b"external edit"})
    proof = doc["verification"]
    require(doc["reason"] == "verify_refused" and doc["written"] == ordered
            and doc["partial_path"] is None and proof["baseline_id"] == saved
            and proof["verdict"] == proof["replacement"]["verdict"] == "failed"
            and proof["index_entries"]["verdict"] == "passed", doc)
    print("PASS sync failure and post-write verification refusal without retries")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("script", type=Path, nargs="?", default=Path(__file__).with_name("sash-edit.py"))
    args = parser.parse_args()
    git_path = shutil.which("git")
    if not git_path or not args.exe.is_file() or not args.script.is_file():
        parser.error("provide a trusted Sash binary and editor script, and install Git on PATH")
    with tempfile.TemporaryDirectory(prefix="sash-edit-") as temp:
        check(Path(temp).resolve(), Path(git_path).resolve(), args.exe.resolve(), args.script.resolve())
