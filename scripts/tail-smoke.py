"""Check disjoint output ranges and synthetic pytest evidence. Python 3.9+."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


PREFIX, TAIL = 128, 1024
TEST = "test_widget.py::test_bad"
STREAMS = {
    "stdout": (b"out\r\n", b"o", b"\nFAILED test_widget.py::test_bad - assert 1 == 2\n1 failed in 0.10s\n"),
    "stderr": (b"err\x00\r\n", b"e", "\n日志末尾\r\n".encode()),
}
CHILD = f"""
import sys
with open("invocations", "ab") as counter:
    counter.write(b"x")
for pipe, (header, fill, footer) in zip((sys.stdout.buffer, sys.stderr.buffer), {list(STREAMS.values())!r}):
    pipe.write(header)
    block = fill * 65536
    for _ in range(256):
        pipe.write(block)
    pipe.write(footer)
    pipe.flush()
sys.exit(1)
"""


def check(ok, message):
    if not ok:
        raise ValueError(message)


def fields(data, **expected):
    for key, value in expected.items():
        actual = data[key]
        check(type(actual) is type(value) and actual == value,
              f"{key}: got {actual!r}, expected {value!r}")


def exercise(exe, base):
    work = base / "workspace"
    work.mkdir()
    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"))

    def invoke(*args, status=0):
        result = subprocess.run([exe, *args], cwd=work, env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=150)
        check(result.returncode == status,
              f"{args[0]} exited {result.returncode}, expected {status}: "
              f"{result.stdout[:200]!r} {result.stderr[:200]!r}")
        return result.stdout

    run = json.loads(invoke(
        "run", "--json", "--keep-bytes", str(PREFIX), "--tail-bytes", str(TAIL),
        "--framework", "pytest", "--", sys.executable, "-I", "-S", "-c", CHILD, status=1,
    ))
    fields(run, code=1, timed_out=False)
    key = run["id"]
    check(isinstance(key, str) and key, "missing run ID")
    counter = work / "invocations"
    check(counter.read_bytes() == b"x", "expected exactly one child")

    for name, (header, fill, footer) in STREAMS.items():
        total = len(header) + 16 * 1024 * 1024 + len(footer)
        start = total - TAIL
        head = header.ljust(PREFIX, fill)
        tail = footer.rjust(TAIL, fill)
        info = dict(total=total, retained=PREFIX + TAIL, prefix_bytes=PREFIX, missing_range=[PREFIX, start],
                    tail_bytes=TAIL, tail_offset=start, complete=False)
        fields(run[name], **info)
        args = ["output", key, "--stream", name]

        # Offsets are absolute. A read at the prefix end cannot jump to the tail.
        for offset, length, wanted, following in [
            (0, PREFIX + 1, head, None),
            (PREFIX - 1, 20, head[-1:], None),
            (start, TAIL, tail, None),
            (start + 7, 33, tail[7:40], start + 40),
            (total - 3, 16, tail[-3:], None),
        ]:
            request = [*args, "--offset", str(offset), "--length", str(length)]
            page = json.loads(invoke(*request, "--json"))
            fields(page, **info, offset=offset, next_offset=following, stream=name, id=key)
            check(bytes.fromhex(page["hex"]) == wanted, f"{name} bad hex at {offset}")
            check(invoke(*request, "--raw") == wanted, f"{name} bad raw bytes at {offset}")
        for offset in (PREFIX, total // 2, start - 1):
            request = [*args, "--offset", str(offset), "--length", "16"]
            error = json.loads(invoke(*request, "--json", status=3))
            check(error.get("error"), f"{name} missing gap error at {offset}")
            check(not invoke(*request, "--raw", status=3), f"{name} leaked gap bytes")
        for _ in range(2):
            saved = invoke(*args, "--offset", str(start), "--length", str(TAIL), "--raw")
            check(saved == tail, f"{name} replay changed")

    evidence = run["diagnosis"]
    fields(evidence, outcome="unknown")
    fields(evidence["tail_evidence"], outcome="unknown")
    check(any(f["name"] == TEST for f in evidence["tail_evidence"]["failures"]),
          "missing tail failure")
    check(all(f["name"] != TEST for f in evidence["failures"]), "tail merged into prefix")
    for _ in range(2):
        later = json.loads(invoke("diagnose", key, "--framework", "pytest", "--json"))
        fields(later, id=key, diagnosis=evidence)
    check(counter.read_bytes() == b"x", "a retrieval ran the child again")
    invoke("run", "--json", "--keep-bytes", "1048576", "--tail-bytes", "1",
           "--", sys.executable, "-I", "-S", "-c", CHILD, status=3)
    check(counter.read_bytes() == b"x", "over-budget launch started a process")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="path to the Sash executable")
    binary = parser.parse_args().exe.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="sash-tail-") as folder:
        exercise(binary, Path(folder).resolve())
    print("Checked both streams, absolute offsets, gaps and tail evidence. One child invocation.")
