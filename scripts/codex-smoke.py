"""Discover Sash through an isolated local Codex app server. No model turn."""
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
        (root / "sample.txt").write_text("OLD_FLAG\n", encoding="utf-8")
        env = {k: v for k, v in os.environ.items()
               if k.upper() in {"PATH", "PATHEXT", "SYSTEMROOT", "TEMP", "TMP", "WINDIR",
                                "COMSPEC", "HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA"}}
        env["CODEX_HOME"] = str(home)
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
            print("PASS Codex isolated discovery", ", ".join(names))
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
