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
                   APPDATA=str(home), LOCALAPPDATA=str(home), XDG_CONFIG_HOME=str(home))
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
            if ("directory" not in server["tools"]["sash_find"]["description"]
                    or "globs" not in server["tools"]["sash_find"]["inputSchema"]["properties"]
                    or "same_index" not in server["tools"]["sash_verify"]["inputSchema"]["properties"]
                    or "expect_all" not in server["tools"]["sash_verify"]["description"]):
                raise ValueError("scope or verification guidance missing from Codex")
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
