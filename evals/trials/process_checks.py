"""Observe native runs and retained output in one disposable workspace. Python 3.9+."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


ARGS = ["", r'{"label":"say \"hello\""}', "folder with spaces\\", "/api/v2"]
ECHO = "import sys,json; print(json.dumps(sys.argv[1:])); sys.exit(124)"
KEEP = 256
TEST = "test_fixture.py::test_long"
STREAMS = {
    "stdout": (b"out:", b"a", f"\nFAILED {TEST} - mismatch\n1 failed in 0.12s\n".encode()),
    "stderr": (b"err:", b"b", b"\nend of stderr\n"),
}
FLOOD = f"""
import sys
with open("runs.bin", "ab") as f:
    f.write(b"x")
for stream, (tag, fill, end) in zip((sys.stdout.buffer, sys.stderr.buffer), {list(STREAMS.values())!r}):
    stream.write(tag + "🙂".encode())
    chunk = fill * 65536
    for _ in range(128):
        stream.write(chunk)
    stream.write(tag + b"middle")
    for _ in range(128):
        stream.write(chunk)
    stream.write(end)
    stream.flush()
sys.exit(1)
"""


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def fields(data, **expected):
    for key, value in expected.items():
        require(type(data[key]) is type(value) and data[key] == value, f"unexpected {key}")


def exercise(exe, base):
    work = base / "work"
    work.mkdir()
    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"))
    observations = {}

    def invoke(*args, status=0, raw=False):
        p = subprocess.run([exe, *args], env=env, cwd=work, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=40)
        require(p.returncode == status, f"{args[0]} returned {p.returncode}, expected {status}")
        if raw:
            return p.stdout
        data = json.loads(p.stdout)
        fields(data, cli_exit=status)
        return data

    def run(script, code, *args, timeout=25000, options=("--no-store",)):
        status = 2 if code is None else 1
        data = invoke("run", "--json", "--timeout-ms", str(timeout), *options, "--",
                      sys.executable, "-I", "-S", "-B", "-c", script, *args, status=status)
        fields(data, code=code, timed_out=code is None, status="timed_out" if code is None else "exited")
        if os.name == "nt":
            fields(data, windows_exit_code=code)
        return data

    echo = run(ECHO, 124, *ARGS)
    fields(echo["stdout"], complete=True, preview_lossy=False)
    require(json.loads(echo["stdout"]["preview"]) == ARGS, "native argument array changed")
    observations.update(
        empty_argument="The child received an empty first argument followed by three more values.",
        nested_quotes="The second argument preserved JSON quotes and escaped quotes byte for byte.",
        trailing_backslash="A path with spaces retained its final backslash as one argument.",
        api_path="The child received /api/v2 unchanged as the fourth argument.",
    )
    expired = run("import time; print('ready',flush=True); time.sleep(15)", None, timeout=1000)
    require(expired["stdout"]["preview"].strip() == "ready" and expired["elapsed_ms"] >= 1000,
            "could not verify the child started and reached its deadline")
    observations["exit_124_vs_timeout"] = (
        f"Child exit 124 gave CLI 1. A live child timed out after {expired['elapsed_ms']} ms "
        "with no exit code and CLI 2.")
    if os.name == "nt":
        for code in (256, 3010):
            result = run(f"import sys; sys.exit({code})", code)
            observations[f"exit_{code}"] = f"Windows exit {result['windows_exit_code']}, CLI 1."

    record = run(FLOOD, 1, options=("--keep-bytes", str(KEEP), "--tail-bytes", str(KEEP),
                                    "--framework", "pytest"))
    key = record["id"]
    require(isinstance(key, str) and key, "run not saved")
    counter = work / "runs.bin"
    require(counter.read_bytes() == b"x", "expected one log producer")
    for name, (tag, fill, footer) in STREAMS.items():
        head = tag + "🙂".encode()
        middle = len(head) + 8 * 1024 * 1024
        total = 16 * 1024 * 1024 + len(head) + len(tag + b"middle") + len(footer)
        tail = total - KEEP
        fields(record[name], total=total, complete=False, retained=2 * KEEP,
               missing_range=[KEEP, tail], tail_offset=tail)
        output = ("output", key, "--stream", name)
        split = len(tag) + 1
        left = invoke(*output, "--length", str(split), "--json")
        right = invoke(*output, "--offset", str(split), "--length", str(KEEP - split), "--json")
        fields(left, offset=0, next_offset=split, lossy=True)
        fields(right, offset=split, next_offset=None, lossy=True)
        require(bytes.fromhex(left["hex"] + right["hex"]) == head.ljust(KEEP, fill),
                f"{name} changed across the UTF-8 split")
        gap = invoke(*output, "--offset", str(middle), "--json", status=3)
        fields(gap, error="offset_not_retained")
        request = (*output, "--offset", str(tail), "--length", str(KEEP))
        page = invoke(*request, "--json")
        fields(page, id=key, stream=name, offset=tail, next_offset=None, complete=False)
        require(page == invoke(*request, "--json"), f"{name} page changed")
        require(bytes.fromhex(page["hex"]) == invoke(*request, "--raw", raw=True)
                == footer.rjust(KEEP, fill), f"{name} tail changed")
    for flag in ("--json", "--ascii-json"):
        for args in [(flag, "output", key, "--raw"), ("output", key, "--raw", flag)]:
            error = invoke(*args, status=3)
            require("--raw" in error["error"] and "hex" not in error and "id" not in error,
                    "mixed a raw page with JSON")
    observations["raw_format_conflict"] = (
        "A valid saved run rejected raw output with either JSON flag before or after "
        "the subcommand. Each response was a single JSON error with exit 3.")
    evidence = record["diagnosis"]
    fields(evidence, outcome="unknown")
    require(any(f["name"] == TEST for f in evidence["tail_evidence"]["failures"]),
            "missing failure from the tail")
    later = invoke("diagnose", key, "--framework", "pytest", "--json")
    fields(later, id=key, diagnosis=evidence)
    require(counter.read_bytes() == b"x", "retrieving evidence restarted the child")
    observations.update(
        dual_stream_16mib=(f"Observed {record['stdout']['total']} stdout and "
                           f"{record['stderr']['total']} stderr bytes. Both middle reads refused."),
        utf8_boundary="Both streams flagged split UTF-8 as lossy. Hex pages restored all prefix bytes.",
        repeat_page=f"Both {KEEP}-byte tail pages repeated identically and matched raw output.",
        no_rerun="One counter byte before and after page retrieval and a matching pytest diagnosis.",
    )
    return observations


def check(exe: Path) -> dict:
    try:
        with tempfile.TemporaryDirectory(prefix="sash-process-") as folder:
            return exercise(exe.resolve(strict=True), Path(folder).resolve())
    except (OSError, subprocess.SubprocessError, LookupError, TypeError, AttributeError) as error:
        raise ValueError(f"native process check failed: {error}") from error


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    print(json.dumps(check(parser.parse_args().exe), indent=2))
