"""Use Sash via an isolated Codex app server. No model turn or user profile."""
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time


def review_receipt(call, root, env):
    # Start a fresh index. The earlier directory fixtures stay untracked.
    def git(*args):
        subprocess.run(["git", "-c", "core.autocrlf=false", *args], cwd=root, env=env,
                       check=True, stdin=subprocess.DEVNULL, timeout=20)

    git("init", "--quiet", "--template=")
    a, b, other = "a.ini", "b [设置].ini", "untouched.ini"
    original = {a: "🚢 OLD OLD\r\n# OLD OLD\r\n".encode(), b: b"x=OLD\n", other: b"unchanged\n"}
    for name, data in original.items():
        (root / name).write_bytes(data)
    # The worktree and the original staged version intentionally differ.
    (root / a).write_bytes(b"staged only\n")
    git("add", "--", a, b, other)
    (root / a).write_bytes(original[a])
    index = root / ".git/index"
    staged = index.read_bytes()

    def unchanged(expected):
        if index.read_bytes() != staged or any((root / p).read_bytes() != v for p, v in expected.items()):
            raise ValueError("read-only RPC changed fixture bytes or the index")

    search = dict(query="OLD", also=["NEW_OLD"], review=True, limit=1)
    full = call(13, "sash_find", **search, preview_all=True)
    selected = call(14, "sash_find", **search, preview_keep_prefix="#")
    rows = [
        dict(path=a, encoding="utf-8", count=4, rows=[
            [1, [3, 7], "🚢 OLD OLD"], [2, [3, 7], "# OLD OLD"]]),
        dict(path=b, encoding="utf-8", count=1, rows=[[1, [3], "x=OLD"]]),
    ]
    for result in (full, selected):
        if (result["verdict"] != "observed" or result["boundary"] != "git_root"
                or not result["complete"] or not result["id"] or result["files_read"] != 3
                or not result["baseline"]["exact_ready"] or not result["baseline"]["index_ready"]
                or result["counts"] != [5, 0] or result["review"]["files"] != rows):
            raise ValueError("incomplete multi-page review through Codex")
    keep = [a + ":2"]
    if (full["preview"] != dict(rule={"all": True}, expect=5, write=[a, b], keep_lines=[])
            or not selected["baseline"]["keep_on_verify"]
            or selected["preview"] != dict(rule={"keep_prefix": "#"}, expect=3,
                                           write=[a, b], keep_lines=keep)):
        raise ValueError("incorrect count, paths or protected line in Codex preview")
    unchanged(original)

    # The fixture authorizes its own changes independently of either suggestion.
    edited = {a: "🚢 NEW_OLD NEW_OLD\r\n# OLD OLD\r\n".encode(), b: b"x=NEW_OLD\n", other: original[other]}
    for name in (a, b):
        (root / name).write_bytes(edited[name])
    verify = dict(id=selected["id"], receipt=True, keep_lines=keep)
    proof = call(15, "sash_verify", **verify)
    remaining = [dict(path=a, positions=[[1, 7], [1, 15], [2, 3], [2, 7]]),
                 dict(path=b, positions=[[1, 7]])]
    if (proof["verdict"] != "passed" or not proof["complete"] or not proof["compact"]
            or proof["baseline_id"] != selected["id"] or proof["counts"] != [5, 3]
            or proof["replacement"]["verdict"] != "passed" or proof["index_entries"]["verdict"] != "passed"
            or proof["replacement"]["verified_replacements"] != 3
            or proof["edit_summary"]["protected_occurrences"] != 2
            or proof["receipt"] != dict(changed=[a, b], remaining=remaining)):
        raise ValueError("Codex receipt missed the actual OLD positions or verification evidence")
    unchanged(edited)

    # A previously unmatched file is still part of both coverage checks.
    (root / other).write_bytes(b"\xff")
    gap = call(16, "sash_find", **search, preview_all=True)
    recheck = call(17, "sash_verify", **verify)
    for result in (gap, recheck):
        if (result["verdict"] != "unknown" or result["complete"] or not result["issues"]
                or not {"review", "preview", "receipt"}.isdisjoint(result)):
            raise ValueError("incomplete coverage produced a suggestion or receipt through Codex")
    unchanged({**edited, other: b"\xff"})
    print("PASS Codex RPC review, both previews, protected line, exact receipt and incomplete coverage")


def main(executable):
    codex = shutil.which("codex")
    if not codex:
        raise SystemExit("Install Codex CLI to run this optional check")
    with tempfile.TemporaryDirectory(prefix="sash-codex-") as folder:
        base = Path(folder).resolve()
        root, home = base / "repo", base / "home"
        root.mkdir()
        home.mkdir()
        sample = root / "设置 [1].txt"
        sample.write_bytes(b"OLD_FLAG\nOLD_FLAG\n")
        (root / "outside.md").write_bytes(b"OLD_FLAG\n")
        env = {k: v for k, v in os.environ.items()
               if k.upper() in {"PATH", "PATHEXT", "SYSTEMROOT", "TEMP", "TMP", "WINDIR",
                                "COMSPEC", "HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA"}}
        env.update(CODEX_HOME=str(home), HOME=str(home), USERPROFILE=str(home),
                   APPDATA=str(home), LOCALAPPDATA=str(home), XDG_CONFIG_HOME=str(home),
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1",
                   GIT_OPTIONAL_LOCKS="0", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0")
        command = [codex, "mcp", "add", "sash", "--env", f"SASH_STATE_DIR={base / 'state'}",
                   "--", str(executable), "mcp", "--root", str(root)]
        subprocess.run(command, cwd=base, env=env, check=True, timeout=20)
        proc = subprocess.Popen([codex, "app-server", "--listen", "stdio://"],
                                cwd=base, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, env=env)
        out = queue.Queue()

        def listen():
            for line in proc.stdout:
                out.put(json.loads(line))
            out.put(None)

        def request(method, params, number=None):
            message = dict(method=method, params=params)
            if number is not None:
                message["id"] = number
            proc.stdin.write(json.dumps(message).encode() + b"\n")
            proc.stdin.flush()
            if number is None:
                return None
            deadline = time.monotonic() + 30
            while True:
                msg = out.get(timeout=max(0, deadline-time.monotonic()))
                if msg is None:
                    raise SystemExit("Codex closed the connection")
                if msg.get("id") == number:
                    if "error" in msg:
                        raise SystemExit(str(msg["error"]))
                    return msg["result"]

        threading.Thread(target=listen, daemon=True).start()
        try:
            request("initialize", {"clientInfo": {"name": "sash_check", "version": "1.0.0"},
                                   "capabilities": {"experimentalApi": True}}, 1)
            request("initialized", {})
            data = request("mcpServerStatus/list", {"serverName": "sash", "detail": "full"}, 2)
            server = next(s for s in data["data"] if s["name"] == "sash")
            names = sorted(server["tools"])
            if names != ["sash_find", "sash_read", "sash_show", "sash_verify"]:
                raise SystemExit(f"Unexpected tools {names}. {server.get('toolsError')}")
            for name in names:
                tool = server["tools"][name]
                hints = tool["annotations"]
                if (hints.get("readOnlyHint") is not True or hints.get("destructiveHint") is not False
                        or hints.get("openWorldHint") is not False or not tool["description"]
                        or tool["inputSchema"].get("additionalProperties") is not False):
                    raise ValueError(f"{name} missing read-only hints, description or strict schema")
            find = server["tools"]["sash_find"]["inputSchema"]["properties"]
            verify_args = server["tools"]["sash_verify"]["inputSchema"]["properties"]
            if ("directory" not in server["tools"]["sash_find"]["description"]
                    or "globs" not in find or "string" not in find["preview_keep_prefix"]["type"]
                    or not {"same_index", "keep_lines"} <= verify_args.keys()
                    or "expect_all" not in server["tools"]["sash_verify"]["description"]):
                raise ValueError("scope or verification guidance missing from Codex")
            for option in (find["review"], find["preview_all"], find["preview_keep_new"], verify_args["receipt"]):
                if option["type"] != "boolean" or option.get("default") is not False:
                    raise ValueError("Codex did not expose the opt-in review and receipt schema")
            print("PASS Codex isolated discovery, descriptions, schemas and hints", ", ".join(names))
            thread = request("thread/start", dict(cwd=str(root), ephemeral=True,
                                                   sandbox="read-only"), 3)["thread"]["id"]

            def call(seq, tool, **args):
                result = request("mcpServer/tool/call", dict(
                    threadId=thread, server="sash", tool=tool, arguments=args,
                ), seq)
                if result.get("isError"):
                    raise ValueError(f"{tool} returned an error")
                value = result["structuredContent"]
                if json.loads(result["content"][0]["text"]) != value:
                    raise ValueError(f"{tool} content differs in Codex")
                return value

            first = call(4, "sash_find", query="OLD_FLAG", also=["NEW_FLAG"],
                         scope="directory", globs=["*.txt"], limit=1, compact=True)
            if (first["counts"] != [2, 0] or not first["complete"] or not first["id"]
                    or first["files_read"] != 1 or first["query"]["globs"] != ["*.txt"]):
                raise ValueError("missing filtered two-term baseline")
            if not first["compact"] or "sha256" in first["hits"][0]:
                raise ValueError("expected compact hits through Codex")
            batch = call(104, "sash_read", if_unchanged=first["id"],
                         ranges=[dict(path=sample.name, start=2), dict(path=sample.name, start=1)])
            if (not batch["complete"] or batch["baseline_id"] != first["id"]
                    or [(i["start"], i["end"], i["text"]) for i in batch["items"]]
                    != [(2, 2, "OLD_FLAG\n"), (1, 1, "OLD_FLAG\n")]
                    or batch["items"][0]["sha256"] != batch["items"][1]["sha256"]):
                raise ValueError("out-of-order ranges lost the search guard through Codex RPC")
            print("PASS two guarded ranges in one Codex RPC")
            sample.write_bytes(b"NEW_FLAG\nNEW_FLAG\n")
            page = call(5, "sash_show", id=first["id"], page=2)
            if page["stale_paths"] != [sample.name] or page["hits"][0]["text"] != "OLD_FLAG":
                raise ValueError("stale page confused with current content")
            current = call(6, "sash_read", paths=[sample.name])
            if current["items"][0]["text"] != "NEW_FLAG\nNEW_FLAG\n":
                raise ValueError("batch read missed the edit")

            def verify(seq, verdict, counts):
                result = call(seq, "sash_verify", id=first["id"], expect_all=["absent", "present"])
                if (result["verdict"] != verdict or result["baseline_id"] != first["id"]
                        or [c["confirmed"] for c in result["checks"]] != counts):
                    raise ValueError(f"expected {verdict} with {counts}")

            verify(7, "passed", [0, 2])
            exact = call(8, "sash_verify", id=first["id"], exact_replacement=True, compact=True)
            if exact["verdict"] != "passed" or exact["replacement"]["verified_replacements"] != 2:
                raise ValueError("exact replacement failed through Codex")
            if not exact["compact"] or exact["hits"] or exact["omitted_hits"] != 1:
                raise ValueError("unexpected compact recheck through Codex")
            if "index_entries" in exact or "verdict" in exact["replacement"]:
                raise ValueError("unexpected index fields on a byte-only check")
            combined = call(9, "sash_verify", id=first["id"], exact_replacement=True,
                            same_index=True, compact=True)
            if (combined["verdict"] != "unknown" or combined["compact"]
                    or combined["index_entries"]["verdict"] != "unknown"
                    or combined["replacement"]["verdict"] != "passed"):
                raise ValueError("directory scope cannot confirm an unchanged Git index")
            (root / "gap.txt").write_bytes(b"\xff")
            verify(10, "unknown", [0, 2])
            sample.write_bytes(b"NEW_FLAG\nOLD_FLAG\n")
            verify(11, "failed", [1, 1])
            selected = call(12, "sash_find", query="OLD_FLAG", also=["NEW_FLAG"],
                            hit_pattern=0, paths=[sample.name], scope="directory", compact=True)
            if (selected["counts"] != [1, 1] or selected["hit_pattern"] != 0
                    or not selected["hit_capture_complete"] or selected["capture_complete"]
                    or len(selected["hits"]) != 1 or selected["hits"][0]["line"] != 2):
                raise ValueError("selected pattern did not survive Codex RPC")
            print("PASS Codex RPC, stale page, current read and three recheck verdicts. No model turn.")
            review_receipt(call, root, env)
        finally:
            proc.stdin.close()
            try:
                proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
            subprocess.run([codex, "mcp", "remove", "sash"], cwd=base,
                           env=env, check=True, timeout=20)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
