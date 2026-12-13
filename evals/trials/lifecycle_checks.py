"""Windows CPython checks for host cancellation and inherited output pipes."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


# Both workers exit independently after eight seconds even if the test fails.
WORKER = """import os, subprocess, sys, time
role = sys.argv[1]
if role == "child":
    leaf = subprocess.Popen([sys.executable, "-I", "-S", "-B", __file__, "leaf"],
                            stdin=subprocess.DEVNULL, stdout=sys.stdout, stderr=sys.stderr,
                            creationflags=subprocess.CREATE_NO_WINDOW)
else:
    for stream, tag in [(sys.stdout, b"leaf-out"), (sys.stderr, b"leaf-err")]:
        stream.buffer.write(tag)
        stream.buffer.flush()
with open(role + ".pending", "x") as f:
    f.write(str(os.getpid()))
os.rename(role + ".pending", role + ".ready")
end = time.monotonic() + 8
while time.monotonic() < end and not os.path.exists("stop"):
    if os.path.exists("release") and role == "child":
        sys.exit(17)
    time.sleep(0.01)
sys.exit(91)
"""


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def exercise(exe, work, cancel):
    import _winapi as win

    work.mkdir()
    (work / "worker.py").write_text(WORKER, encoding="utf8")
    limit = 10000 if cancel else 2500
    command = [exe, "run", "--json", "--no-store", "--timeout-ms", str(limit),
               "--", sys.executable, "-I", "-S", "-B", "worker.py", "child"]
    handles = []
    start = time.monotonic()
    with subprocess.Popen(command, cwd=work, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW) as sash:
        try:
            # Readiness files are published after the leaf flushes both markers.
            # These handles grant waiting only. No signal is ever sent by PID.
            for role in ("child", "leaf"):
                path = work / (role + ".ready")
                while not path.exists():
                    require(sash.poll() is None and time.monotonic() - start < 1.5,
                            "workers did not reach the ready state")
                    time.sleep(0.01)
                handles.append(win.OpenProcess(win.SYNCHRONIZE, False, int(path.read_text())))
            child, leaf = handles
            require(sash.poll() is None and all(
                win.WaitForSingleObject(h, 0) == win.WAIT_TIMEOUT for h in handles
            ), "worker exited before the check")
            if cancel:
                # Terminate only the Sash process created by this Popen handle.
                sash.terminate()
            else:
                (work / "release").touch()
                require(win.WaitForSingleObject(child, 700) == win.WAIT_OBJECT_0
                        and win.WaitForSingleObject(leaf, 0) == win.WAIT_TIMEOUT
                        and sash.poll() is None, "leaf did not outlive the direct child")
            out, err = sash.communicate(timeout=4)
            require(all(win.WaitForSingleObject(h, 1000) == win.WAIT_OBJECT_0 for h in handles)
                    and time.monotonic() - start < 6, "workers did not stop before their watchdog")
            if cancel:
                require(sash.returncode != 0 and not out and not err, "unexpected cancellation result")
                return "The host terminated only Sash. Both live worker handles signaled before their watchdog."
            data = json.loads(out)
            require(not err and sash.returncode == data["cli_exit"] == 2
                    and data["timed_out"] is True and data["status"] == "timed_out"
                    and data["code"] == data["windows_exit_code"] == 17
                    and data["elapsed_ms"] >= limit, "lost deadline or direct child status")
            for name, tag in [("stdout", "leaf-out"), ("stderr", "leaf-err")]:
                stream = data[name]
                require(stream["complete"] is True and stream["total"] == len(tag)
                        and stream["preview"] == tag, "missing leaf markers or pipe EOF")
            return "Direct child exited 17. Both inherited streams reached EOF after a descendant timeout, CLI 2."
        finally:
            (work / "stop").touch()
            if sash.poll() is None:
                sash.terminate()
            for handle in handles:
                win.WaitForSingleObject(handle, 1000)
                win.CloseHandle(handle)


def check(exe: Path) -> dict:
    if os.name != "nt":
        raise ValueError("Requires Windows CPython")
    try:
        exe = exe.resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="sash-lifecycle-") as folder:
            base = Path(folder).resolve()
            return dict(cancellation=exercise(exe, base / "cancel", True),
                        descendant_pipe=exercise(exe, base / "pipes", False))
    except (OSError, subprocess.SubprocessError, LookupError, TypeError, ImportError,
            AttributeError) as error:
        raise ValueError(f"Windows lifecycle check failed ({type(error).__name__})") from error


if __name__ == "__main__":
    print(json.dumps(check(Path(sys.argv[1])), indent=2))
