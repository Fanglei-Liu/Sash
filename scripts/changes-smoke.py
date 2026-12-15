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

    def git(*args, cwd=root):
        subprocess.run(["git", *args], cwd=cwd, env=env, check=True,
                       capture_output=True, timeout=15)

    def commit_base(cwd=root):
        git("-c", "user.name=Sash Fixture", "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "--quiet", "-m", "Synthetic base", cwd=cwd)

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
    commit_base()
    if inventory()["clean"] is not True:
        raise ValueError("clean tree expected")
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, env=env).decode().strip()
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
    # Put the result store outside the bound checkout.
    with tempfile.TemporaryDirectory(prefix="sash-state-") as state:
        env["SASH_STATE_DIR"] = str(Path(state).resolve())

        def check(*args):
            raw = subprocess.check_output([exe, *args, "--json"], cwd=root, env=env, timeout=35)
            return json.loads(raw)

        def observer(cwd, index, files=()):
            before = index.read_bytes()
            contents = {p: p.read_bytes() for p in files}

            def observe(code, *cmd):
                proc = subprocess.run([exe, *cmd], cwd=cwd, env=env,
                                      capture_output=True, timeout=35)
                data = json.loads(proc.stdout)
                if "--page-bytes" in cmd:
                    cap = int(cmd[cmd.index("--page-bytes") + 1])
                    if len(proc.stdout.removesuffix(b"\n")) > cap:
                        raise ValueError(("page budget", cmd, len(proc.stdout)))
                if (proc.returncode != code or data["cli_exit"] != code or proc.stderr
                        or ("--ascii-json" in cmd and not proc.stdout.isascii())
                        or before != index.read_bytes()
                        or any(p.read_bytes() != data for p, data in contents.items())):
                    raise ValueError((cmd, proc, data))
                return data

            return observe

        def check_read(*args, read_code=0, changes_code=0, cwd=root, ascii_json=False,
                       index=root / ".git/index"):
            observe = observer(cwd, index)
            page = observe(read_code, "read", *args, "--json")
            changes = observe(changes_code, "changes", "--json")
            code = max(read_code, changes_code)
            # --changes implies JSON. Both observations survive either side failing.
            flags = ["--ascii-json"] if ascii_json else []
            combined = observe(code, "read", *args, "--changes", *flags)
            if combined != dict(schema_version=1, kind="read_changes", cli_exit=code,
                                complete=code == 0, read=page, changes=changes):
                raise ValueError(combined)
            return combined

        # Exercise the release command verbatim, substituting only the tested binary.
        paths = ("config/a.ini", "config/b.ini")
        notes = Path(__file__).resolve().parents[1] / "docs/releases/v0.25.0.md"
        commands = [line for line in notes.read_text("utf-8").splitlines()
                    if line.startswith("C:\\Tools\\Sash\\")]
        expected = " ".join((r"C:\Tools\Sash\sash.exe", "read", *paths, "--changes", "--ascii-json"))
        if commands != [expected]:
            raise ValueError(("unexpected release example", commands))
        with tempfile.TemporaryDirectory(prefix="sash-preview-") as folder:
            example = Path(folder).resolve()
            git("init", "--quiet", "--template=", cwd=example)
            (example / "config").mkdir()
            a, b = (example / name for name in paths)
            a.write_bytes(b"mode=dev\n")
            b.write_bytes("\ufeffname=old\r\n".encode("utf-16le"))
            git("add", "--", *paths, cwd=example)
            commit_base(example)
            a.write_bytes(b"mode=prod\n")
            git("add", "--", paths[0], cwd=example)
            b.write_bytes("\ufeffname=新\r\n".encode("utf-16le"))
            todo = example / "todo.txt"
            todo.write_bytes(b"untracked\n")
            files = {p: p.read_bytes() for p in (a, b, todo)}
            index = example / ".git/index"
            reply = check_read(*paths, cwd=example, index=index, ascii_json=True)
            items = [(i["path"], i["encoding"], i["text"], i["next_line"], i["issue"])
                     for i in reply["read"]["items"]]
            changes = reply["changes"]
            statuses = {i["path"]: i["xy"] for i in changes["changes"]}
            if (items != [(paths[0], "utf-8", "mode=prod\n", None, None),
                          (paths[1], "utf-16le", "name=新\r\n", None, None)]
                    or changes["clean"] is not False or changes["total"] != 3
                    or statuses != {paths[0]: "M.", paths[1]: ".M", "todo.txt": "??"}
                    or any(p.read_bytes() != data for p, data in files.items())):
                raise ValueError(reply)

            # Keep the caller's file order even though review rows are sorted.
            def check_review(*args, read_code=0, changes_code=0, refused=0, lines=None):
                observe = observer(example, index, files)
                query = ("find", *args, "--path", paths[1], "--path", paths[0], "--review")
                plain = observe(refused, *query, "--json")
                page = ["--lines", str(lines)] if lines is not None else []
                flags = ["--read-paths", *page] if read_code is not None else []
                if changes_code is not None:
                    flags.append("--changes")
                code = max(refused, read_code or 0, changes_code or 0)
                combined = observe(code, *query, *flags, "--ascii-json")
                proposal = combined if refused else combined["proposal"]
                # Two fresh reviews have distinct IDs and observation times.
                for field in ("id", "started_ms", "ended_ms"):
                    if field in plain:
                        plain[field] = proposal[field]
                if proposal != plain:
                    raise ValueError((plain, proposal))
                if refused:
                    return combined
                expected = dict(schema_version=1, kind="review_checks", cli_exit=code,
                                complete=code == 0, proposal=proposal)
                if read_code is not None:
                    expected["read"] = observe(read_code, "read", *reversed(paths), *page,
                                               "--if-unchanged", proposal["id"], "--json")
                if changes_code is not None:
                    expected["changes"] = observe(changes_code, "changes", "--json")
                if combined != expected:
                    raise ValueError(combined)
                return combined

            single = ("mode", "--also", "setting")
            pairs = ("--pair", "mode", "name", "--pair", "name", "key", "--brief")
            both = check_review(*pairs)
            if (both["proposal"]["kind"] != "brief_pair_review"
                    or both["read"]["items"] != list(reversed(reply["read"]["items"]))
                    or both["changes"] != changes):
                raise ValueError(both)
            check_review(*single, changes_code=None)
            check_review(*single, read_code=None)
            # A filtered-out explicit path rejects the review. Never expand it.
            blocked = check_review(*single, "-g", "a.ini", refused=2)
            if "name=新" in json.dumps(blocked, ensure_ascii=False):
                raise ValueError(blocked)
            # Page completion does not guarantee every line was returned.
            a.write_bytes(files[a] + b"# pad\n" * 100)
            page = check_review(*single, changes_code=None)
            if page["read"]["items"][1]["next_line"] != 101:
                raise ValueError(page)
            expanded = check_review(*pairs, lines=2000)
            item = expanded["read"]["items"][1]
            if item["next_line"] is not None or item["text"] != a.read_text(encoding="utf8"):
                raise ValueError(expanded)
            # Each line fits on its own. Both paths still share one text budget.
            a.write_bytes(files[a] + b"x" * 32750 + b"\n")
            limited = check_review(*single, lines=2000, read_code=2)
            if (limited["read"]["items"][1]["issue"] != "output_limit"
                    or limited["read"]["items"][1]["next_line"] != 2
                    or not limited["proposal"]["complete"] or not limited["changes"]["complete"]):
                raise ValueError(limited)
            print("PASS review page size, independent read parity and shared text budget")

            # Count escaped characters and the Git inventory in the same reply.
            body = "mode=prod\n" + "# 文🙂\r\n" * 160 + "freeze=true"
            a.write_bytes(body.encode())
            observe = observer(example, index, files)
            opts = ("--page-bytes", "3072", "--ascii-json")
            first = observe(0, "find", *pairs, "--path", paths[0], "--path", paths[1],
                            "--review", "--read-paths", "--changes", *opts)
            rid = first["proposal"]["id"]
            head, short = first["read"]["items"]
            if (not first["complete"] or first["changes"] != observe(0, "changes", "--json")
                    or first["read"]["baseline_id"] != rid or not head["next_line"]
                    or short["text"] != "name=新\r\n" or short["next_line"] is not None):
                raise ValueError(first)
            tail = observe(0, "read", paths[0], "--start", str(head["next_line"]),
                           "--if-unchanged", rid, *opts)
            last = tail["items"][0]
            if (tail["baseline_id"] != rid or last["sha256"] != head["sha256"]
                    or last["next_line"] is not None or head["text"] + last["text"] != body):
                raise ValueError(tail)
            print("PASS byte-bounded review, Git status and guarded continuation")
            # An oversized nonmatching line only affects the guarded read.
            a.write_bytes(files[a] + b"x" * 32769)
            partial = check_review(*single, read_code=2)
            if partial["read"]["items"][1]["issue"] != "line_too_long":
                raise ValueError(partial)
            a.write_bytes(files[a])
            git("update-index", "--assume-unchanged", "--", paths[1], cwd=example)
            check_review(*pairs, changes_code=2)
            git("config", "filter.sash invalid.required", "true", cwd=example)
            check_review(*pairs, changes_code=3)
            git("config", "--unset", "filter.sash invalid.required", cwd=example)

            # Only this disposable checkout gets an invalid index. Even if both
            # Git queries fail, keep the index error and the independent read.
            index.write_bytes(b"invalid test index")
            check_review(*single, refused=3)
            failed = check_read(*paths, cwd=example, index=index, ascii_json=True, changes_code=3)
            if (failed["changes"]["error"] != "git_ls-files_failed_with_external_filters_disabled"
                    or failed["read"] != reply["read"]
                    or any(p.read_bytes() != data for p, data in files.items())):
                raise ValueError(failed)
        print("PASS 0.25 release example, mixed encodings, Git status and index error priority")
        print("PASS review checks, guarded file order, independent Git failures and refused reviews")

        check_read("both", "新 name.txt")
        check_read("both", "old.txt", read_code=2, ascii_json=True)
        first = check("find", "moved", "--commit", commit)
        check_read("both", "--if-unchanged", first["id"], read_code=3)
        if first["observation"] != "fixed_commit":
            raise ValueError("expected a fixed observation")
        if first["total"] != 1 or first["hits"][0]["path"] != "old.txt":
            raise ValueError("fixed query followed a rename on disk")
        if check("show", first["id"])["stale_paths"] != ["old.txt"]:
            raise ValueError("historical path was not marked stale in this worktree")
        again = check("verify", first["id"], "--expect", "present")
        if again["confirmed"] != 1 or again["query"]["commit"] != commit:
            raise ValueError("the original commit was not preserved")
        multi = check("find", "changed", "--also", "base", "--commit", commit)
        pinned = check("verify", multi["id"], "--expect-all", "absent,present")
        if pinned["counts"] != [0, 1] or pinned["observation"] != "fixed_commit":
            raise ValueError("combined verification did not use the saved commit")
        if check("find", "moved", "--no-store")["hits"][0]["path"] != "新 name.txt":
            raise ValueError("current search ignored the worktree")
        print("PASS fixed tree and working tree diverge after a staged rename")

        # Compare staged entries across the whole checkout, even for a
        # filtered rename. The existing "both" path is outside the glob.
        hidden, fresh = root / ".config.env", root / "fresh.env"
        hidden.write_bytes(b"staged value\n")
        git("add", "--", hidden.name)
        hidden.write_bytes(b"OLD NEW\r\n")
        fresh.write_bytes(b"OLD\n")
        query = ("find", "OLD", "--also", "NEW", "-g", "*.env", "--scope")
        tracked = check(*query, "tracked")
        working = check(*query, "working")
        if tracked["counts"] != [1, 1] or working["counts"] != [2, 1]:
            raise ValueError("wrong filtered baseline for the index check")
        check_read("--range", ".config.env:1", "--range", "fresh.env:1",
                   "--if-unchanged", working["id"], ascii_json=True)

        def verify_index(base, replacement, index, verdict):
            before = (root / ".git/index").read_bytes()
            proc = subprocess.run([exe, "verify", base["id"], "--exact-replacement",
                                   "--same-index", "--json"], cwd=root, env=env,
                                  capture_output=True, timeout=35)
            data = json.loads(proc.stdout)
            code = ("passed", "failed", "unknown").index(verdict)
            if (proc.returncode != code or data["cli_exit"] != code or data["verdict"] != verdict
                    or data["replacement"]["verdict"] != replacement
                    or data["index_entries"]["verdict"] != index
                    or before != (root / ".git/index").read_bytes()):
                raise ValueError(data)

        hidden.write_bytes(b"NEW NEW\r\n")
        fresh.write_bytes(b"NEW\n")
        # A metadata-only index change leaves the staged paths and blobs intact.
        git("update-index", "--assume-unchanged", ".gitignore")
        check_read("both", changes_code=2)
        verify_index(working, "passed", "passed", "passed")
        extra = root / "later.env"
        extra.write_bytes(b"unrelated\n")
        verify_index(tracked, "passed", "passed", "passed")
        verify_index(working, "failed", "passed", "failed")
        extra.unlink()
        fresh.write_bytes(b"\xff")
        verify_index(working, "unknown", "passed", "unknown")
        git("add", "--", "both")
        path.write_bytes(b"still unstaged\n")  # Keep the same MM status with a different blob.
        verify_index(tracked, "passed", "failed", "failed")
        verify_index(working, "unknown", "failed", "failed")
        fresh.write_bytes(b"NEW\n")
        verify_index(working, "passed", "failed", "failed")
        print("PASS independent replacement and repository-wide staged entry checks")

        # Both Git inventories exceed the reader threshold. Two missing
        # tracked paths must remain visible alongside the surviving hits.
        batch = root / "batch"
        batch.mkdir()
        for i in reversed(range(48)):
            (batch / f"a{i:02}").write_bytes(b"needle")
        git("add", "--", "batch")
        for i in range(48):
            (batch / f"b{i:02}").write_bytes(b"needle")
        tracked = check("find", "needle", "--path", "batch")
        working = check("find", "needle", "--path", "batch", "--scope", "working")
        if tracked["total"] != 48 or working["total"] != 96:
            raise ValueError("tracked and untracked paths were mixed")
        for name in ["a31", "a05"]:
            (batch / name).unlink()
        check_read("a00", cwd=batch, changes_code=3)
        check_read("a00", "a05", cwd=batch, read_code=2, changes_code=3)
        print("PASS read --changes preserves both replies, guarded ranges and partial failures")
        rechecked = check("verify", working["id"], "--expect", "present")
        if (rechecked["complete"] or rechecked["confirmed"] != 94
                or [i["path"] for i in rechecked["issues"]] != ["batch/a05", "batch/a31"]
                or rechecked["hits"][5]["path"] != "batch/a06"):
            raise ValueError("wrong working-tree membership, coverage or order")
        print("PASS tracked and working inventories, missing paths and ordered evidence")

        # Only Git's tag separates a stage entry from a new filename.
        # Keep skip-worktree entries, conflict stages and ignored decoys.
        (root / "skipped").write_bytes(b"tag-test")
        git("add", "--", "skipped")
        git("update-index", "--skip-worktree", "skipped")
        oid = subprocess.check_output(["git", "hash-object", "skipped"], cwd=root,
                                      env=env, timeout=15).strip()
        stages = b"".join(b"100644 " + oid + b" " + stage + b"\tconflict\n"
                          for stage in (b"1", b"2", b"3"))
        subprocess.run(["git", "update-index", "--index-info"], input=stages, cwd=root,
                       env=env, check=True, capture_output=True, timeout=15)
        decoy = "H 100644 abc 0 fake" if os.name == "nt" else "100644 abc 0\tfake"
        (root / decoy).write_bytes(b"tag-test")
        (root / "ignored").write_bytes(b"tag-test")
        before = (root / ".git/index").read_bytes()
        probe = subprocess.run([exe, "find", "tag-test", "--scope", "working", "--no-store",
                                "--json"], cwd=root, env=env, capture_output=True, timeout=35)
        data = json.loads(probe.stdout)
        if (probe.returncode != 2 or data["complete"] or data["total"] != 2
                or [hit["path"] for hit in data["hits"]] != sorted([decoy, "skipped"])
                or [i for i in data["issues"] if i["path"] == "conflict"] != [
                    {"path": "conflict", "reason": "unmerged_index"}]
                or before != (root / ".git/index").read_bytes()):
            raise ValueError("incorrect identity or status in the tagged Git listing")
        print("PASS stage-shaped filenames, skip-worktree and unmerged stages")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sash-status-") as tmp:
        main(Path(sys.argv[1]).resolve(strict=True), Path(tmp).resolve())
