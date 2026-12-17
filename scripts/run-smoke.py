"""Exercise Sash run/output with an isolated Python child. Python 3.9+, no shell."""

import argparse
import codecs
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


PYTHON = Path(sys.executable).resolve()
ARGV = [
    "", "中文 café 🙂", "a\tb\nc", 'before"after', 'a\\"b', "space at end ",
    "folder with spaces\\", "two slashes \\\\", '{"key":"a b"}', "/api/v2",
    "%USERNAME%", "$env:PATH", "&|<>^*?", "--", "--json", "--timeout-ms", "-1",
]
VALUE = "新值 = a b & c=🙂"
INPUT = bytes(range(256)) * 3 + b"\x00\xff\r\n"
PROBE = """
import json, os, sys
with open("invocations.bin", "ab") as counter:
    counter.write(b"x")
data = [sys.argv[1:], os.environ["SASH_RUN_FIXTURE"]]
sys.stdout.buffer.write(json.dumps(data, ensure_ascii=False).encode())
sys.stderr.buffer.write(sys.stdin.buffer.read())
"""
FLOOD = """
import hashlib, sys
block = bytes(range(256))
sys.stdout.buffer.write(block * 1025 + b'out')
sys.stderr.buffer.write(block[::-1] * 1031 + b'error')
sys.exit(0 if hashlib.sha256(sys.stdin.buffer.read()).hexdigest() == sys.argv[1] else 17)
"""


def check(condition, message):
    if not condition:
        raise ValueError(message)


def fields(label, data, **expected):
    for key, wanted in expected.items():
        actual = data[key]
        check(type(actual) is type(wanted) and actual == wanted,
              f"{label}.{key}: got {actual!r}, expected {wanted!r}")


class Fixture:
    def __init__(self, exe, base):
        self.exe = exe
        self.root = base / "工作区 repo"
        self.cwd = self.root / "child cwd"
        self.other = base / "other"
        self.cwd.mkdir(parents=True)
        self.other.mkdir()
        self.env = dict(os.environ, SASH_STATE_DIR=str(base / "state"))
        self.ids = set()

    def invoke(self, *args, data=b"", expected=0, root=None):
        result = subprocess.run(
            [self.exe, *args], cwd=root or self.root, env=self.env,
            input=data, capture_output=True, timeout=30,
        )
        if expected is None:
            check(result.returncode > 0, f"{args[0]}: unexpected success outside workspace")
        else:
            check(result.returncode == expected,
                  f"{args[0]} exited {result.returncode}, expected {expected}. "
                  f"stdout={result.stdout[:240]!r} stderr={result.stderr[:240]!r}")
        return result.stdout

    def run(self, script, *args, code=0, timeout=15000, keep=4096, data=None,
            options=(), store=True):
        cmd = ["run", "--json", "--timeout-ms", str(timeout), "--keep-bytes", str(keep)]
        if data is not None:
            cmd.append("--stdin")
        if not store:
            cmd.append("--no-store")
        cmd.extend([*options, "--", PYTHON, "-I", "-S", "-c", script, *args])
        # Without --stdin the child should see EOF, even when Sash has input.
        source = b"not forwarded" if data is None else data
        expected = 2 if code is None else int(code != 0)
        result = json.loads(self.invoke(*cmd, data=source, expected=expected))
        fields("run", result, cli_exit=expected, code=code, timed_out=code is None, stdin_complete=True)
        elapsed = result["elapsed_ms"]
        check(type(elapsed) is int and elapsed >= 0, "invalid elapsed_ms")
        if code is None:
            check(elapsed >= timeout, "timeout reported before its deadline")
        if store:
            key = result["id"]
            check(isinstance(key, str) and key and key not in self.ids, "missing or reused run ID")
            self.ids.add(key)
        else:
            check(result.get("id") is None, "--no-store returned a saved ID")
            check("resume_offsets" not in result, "offered unsaved bytes")
        return result

    def stream(self, run, name, source, keep, page_size):
        saved = source[:keep]
        info = dict(total=len(source), retained=len(saved), complete=len(saved) == len(source))
        fields(name, run[name], **info)
        # Read by byte, including boundaries inside UTF-8 and the retained tail.
        for offset in range(0, len(saved), page_size):
            wanted = saved[offset:offset + page_size]
            end = offset + len(wanted)
            args = ["output", run["id"], "--stream", name, "--offset", str(offset),
                    "--length", str(page_size)]
            page = json.loads(self.invoke(*args, "--json"))
            fields(name, page, **info, offset=offset, next_offset=end if end < len(saved) else None)
            check(bytes.fromhex(page["hex"]) == wanted, f"{name}: bad hex page at {offset}")
            check(self.invoke(*args, "--raw") == wanted, f"{name}: bad raw page at {offset}")


def argument_pipe(f):
    # Launch one explicit program. The array is not a command line and
    # nothing in it reaches child stdin, including trailing CRLF.
    tail = [*ARGV, "-Clinker-flavor=ld.lld", "$(not-a-command)", "?", "\ufeffliteral"]
    args = ["-I", "-S", "-c", PROBE, *tail]
    raw = json.dumps(args, ensure_ascii=False, separators=(",", ":")).encode()
    payload = codecs.BOM_UTF8 + raw + b"\r\n"
    command = ["run", "--json", "--no-store", "--env", "SASH_RUN_FIXTURE=" + VALUE]
    counter = f.root / "invocations.bin"

    def pipe(data, *extra, expected=3, positional=()):
        return json.loads(f.invoke(*command, "--args-stdin", *extra, "--", PYTHON, *positional,
                                   data=data, expected=expected))

    first = pipe(payload, expected=0)
    fields("pipe status", first, id=None, code=0, stdin_complete=True)
    check(json.loads(first["stdout"]["preview"]) == [tail, VALUE], "argument array changed")
    fields("no forwarded data", first["stderr"], total=0, complete=True)
    repeated = pipe(codecs.BOM_UTF8 + payload, expected=0)
    check(repeated["stdout"] == first["stdout"], "repeated pipe preamble changed an argument")
    file = f.root / "args.json"
    file.write_bytes(raw)
    from_file = json.loads(f.invoke(*command, "--args-file", file, "--stdin", "--", PYTHON,
                                    data=b"input"))
    check(from_file["stdout"] == first["stdout"], "file and pipe argv differ")
    fields("file plus stdin", from_file["stderr"], total=5, preview="input")
    if os.name == "nt":
        check("requires_utf8_bom" in pipe(raw)["error"], "unmarked Windows pipe accepted")
    else:
        pipe(raw, expected=0)
    expected_runs = b"xxx" if os.name == "nt" else b"xxxx"
    check(counter.read_bytes() == expected_runs, "unexpected number of calls")
    for data in [b"", b"[1]", b'{"program":"bad"}', b'["x"] ["y"]', b'["\\u0000"]',
                 b'["private_argument",null]', b'["\xff"]', b"[]" + b" " * 1048576]:
        rejected = pipe(codecs.BOM_UTF8 + data)
        check("error" in rejected and "private_argument" not in rejected["error"],
              "malformed argv leaked data or was accepted")
    pipe(payload, "--args-file", file)
    pipe(payload, "--stdin")
    pipe(payload, positional=("-I", "-S", "-c", PROBE))
    check(counter.read_bytes() == expected_runs, "a rejected request invoked the probe")


def saved_stdout(f):
    # More than the preview, including invalid UTF-8, NUL and CRLF. The tail
    # exactly fills the portion beyond the prefix, so the full stream survives.
    payload = INPUT * 11
    producer = """
import sys
with open("producer.bin", "ab") as counter:
    counter.write(b"x")
sys.stdout.buffer.write(sys.stdin.buffer.read())
sys.stderr.buffer.write(b"not part of stdout")
"""
    source = f.run(producer, data=payload, keep=31, options=("--tail-bytes", str(len(payload) - 31)))
    fields("merged", source["stdout"], complete=True, prefix_bytes=len(payload), tail_bytes=0)
    receiver = """
import hashlib, json, sys
with open("receiver.bin", "ab") as counter:
    counter.write(b"x")
body = sys.stdin.buffer.read()
print(json.dumps([sys.argv[1:], len(body), hashlib.sha256(body).hexdigest()]))
"""
    digest = hashlib.sha256(payload).hexdigest()
    options = ["--stdin-from", source["id"]]
    args = ["-I", "-S", "-c", receiver, "child 参数"]
    direct = f.run(receiver, args[-1], options=options)
    # Sash's own stdin supplies argv while the saved stdout supplies child stdin.
    piped = json.loads(f.invoke("run", "--json", "--no-store", "--args-stdin", *options, "--", PYTHON,
                                data=codecs.BOM_UTF8 + json.dumps(args).encode()))
    for result in (direct, piped):
        fields("receiver", result, code=0, stdin_complete=True)
        fields("source", result["stdin_source"], id=source["id"], stream="stdout",
               bytes=len(payload), sha256=digest)
        check(json.loads(result["stdout"]["preview"]) == [args[-1:], len(payload), digest],
              "receiver observed different argv or bytes")

    def reject(key, *extra, root=None):
        result = json.loads(f.invoke("run", "--json", "--stdin-from", key, *extra, "--", PYTHON,
                                     *args, root=root, expected=3))
        check("error" in result and not result.get("id"), "rejected input returned a run")

    emit = "import sys; sys.stdout.buffer.write(b'abcd')"
    partial = f.run(emit, keep=1, options=("--tail-bytes", "2"))
    fields("omitted byte", partial["stdout"], complete=False, missing_range=[1, 2])
    reject(partial["id"])
    reject(f.run(emit + "; sys.exit(9)", code=9)["id"])
    # A zero exit and intact stdout alone cannot certify a producer that
    # exited without draining an input larger than the native pipe buffer.
    short = json.loads(f.invoke("run", "--json", "--stdin", "--", PYTHON, "-I", "-S", "-c", emit,
                                data=b"x" * (4 * 1024 * 1024), expected=2))
    fields("short input", short, code=0, cli_exit=2, stdin_complete=False)
    reject(short["id"])
    # A zero exit from a receiver that closes the pipe early is not enough
    # either. Preserve its actual exit code and refuse to forward it again.
    large = f.run("import sys; sys.stdout.buffer.write(b'x' * 1048576)", keep=1048576)
    closed = json.loads(f.invoke("run", "--json", "--framework", "pytest", "--stdin-from",
                                 large["id"], "--", PYTHON, "-I", "-S", "-c",
                                 "import os; os.close(0); print('1 passed in 0.01s')", expected=2))
    fields("closed stdin", closed, code=0, cli_exit=2, stdin_complete=False, timed_out=False)
    fields("closed stdin diagnosis", closed["diagnosis"], outcome="unknown", complete=False,
           unconfirmed=["incomplete_input"])
    reject(closed["id"])
    reject(source["id"], "--stdin")
    reject(source["id"], root=f.other)
    check((f.root / "producer.bin").read_bytes() == b"x", "producer was run again")
    check((f.root / "receiver.bin").read_bytes() == b"xx" and not (f.other / "receiver.bin").exists(),
          "rejected input launched a receiver")


def incomplete_input(f):
    data = b"x" * (4 * 1024 * 1024)
    for framework, summary in [
        ("pytest", "1 passed in 0.03s"),
        ("rust", "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s"),
    ]:
        marker = f.root / (framework + ".once")
        script = ("import os\nos.close(0)\n"
                  f"with open({marker.name!r}, 'xb') as record: record.write(b'1')\n"
                  f"print({summary!r})")
        result = json.loads(f.invoke("run", "--ascii-json", "--framework", framework, "--stdin",
                                     "--", PYTHON, "-I", "-S", "-c", script, data=data, expected=2))
        fields("short input", result, code=0, cli_exit=2, stdin_complete=False)
        fields("complete output", result["stdout"], complete=True)
        fields("incomplete diagnosis", result["diagnosis"], outcome="unknown", summary=summary,
               complete=False, stdin_complete=False, unconfirmed=["incomplete_input"])
        stored = json.loads(f.invoke("diagnose", result["id"], "--framework", framework, "--json"))
        check(stored["diagnosis"] == result["diagnosis"] and marker.read_bytes() == b"1",
              "saved diagnosis lost input status or reran the child")
        complete = f.run("import sys; sys.stdin.buffer.read(); print(" + repr(summary) + ")",
                         data=data, options=("--framework", framework))
        fields("full input", complete["diagnosis"], outcome="reported_passes", complete=True,
               stdin_complete=True, unconfirmed=[])

    early = "import os,sys; os.close(0); print('preview'*500); sys.exit(7)"
    text = f.invoke("run", "--no-store", "--stdin", "--", PYTHON, "-I", "-S", "-c", early,
                    data=data, expected=1)
    check(b"write incomplete" in text[:text.index(b"previewpreview")],
          "input warning must precede the preview even after a nonzero exit")
    partial = json.loads(f.invoke("run", "--json", "--stdin", "--framework", "pytest",
                                  "--keep-bytes", "4", "--tail-bytes", "48", "--", PYTHON,
                                  "-I", "-S", "-c",
                                  "import os; os.close(0); print('x'*200); print('1 passed in 0.01s')",
                                  data=data, expected=2))
    tail = partial["diagnosis"]["tail_evidence"]
    fields("separate input and output gaps", tail, outcome="unknown", complete=False,
           stdin_complete=False, unconfirmed=["incomplete_input", "incomplete_output"])


def exercise(f):
    argument_pipe(f)
    saved_stdout(f)
    incomplete_input(f)
    old = f.run(PROBE, *ARGV, data=INPUT, options=("--env", "SASH_RUN_FIXTURE=" + VALUE,
                                                 "--cwd", f.cwd))
    counter = f.cwd / "invocations.bin"
    check(counter.read_bytes() == b"x", "probe ran in the wrong directory or ran twice")
    encoded = json.dumps([ARGV, VALUE], ensure_ascii=False).encode()
    # Force the first page to end one byte into a multi-byte character.
    page_size = encoded.rindex("🙂".encode()) + 1
    f.stream(old, "stdout", encoded, 4096, page_size)
    f.stream(old, "stderr", INPUT, 4096, 251)

    # Both output pipes exceed their capacity before the child reads stdin.
    block = bytes(range(256))
    stdin = block * 1024 + b"\x00\r\n"
    limit = 4097
    bulk = f.run(FLOOD, hashlib.sha256(stdin).hexdigest(), data=stdin, keep=limit)
    check(bulk["resume_offsets"] == {"stdout": 2048, "stderr": 2048}, "wrong resume offsets")
    check(bulk["search_hint"] == f"sash output {bulk['id']} --find TEXT", "missing saved search")
    check("search_hint" not in old, "hint on a fully displayed result")
    f.stream(bulk, "stdout", block * 1025 + b"out", limit, 2048)
    f.stream(bulk, "stderr", block[::-1] * 1031 + b"error", limit, 2048)

    active = f.run("import sys; sys.stdout.buffer.write(sys.stdin.buffer.read()); sys.exit(124)",
                   code=124)
    fields("omitted stdin", active["stdout"], total=0, retained=0, complete=True)
    if os.name == "nt":
        f.run("import sys; sys.exit(3010)", code=3010)
    f.run("import time; time.sleep(20)", code=None, timeout=300)
    f.invoke("run", "--json", "--", f.root / "missing-program.exe", expected=3)

    discarded = f.run("import sys; sys.stdout.buffer.write(b'out'); sys.stderr.buffer.write(b'err')",
                      keep=0)
    check("resume_offsets" not in discarded, "offered discarded bytes")
    check("search_hint" not in discarded, "offered discarded search")
    for stream in ("stdout", "stderr"):
        fields(stream, discarded[stream], total=3, retained=0, complete=False)
    f.run("pass", store=False)

    # Fetching old data must use its original ID and never launch the child.
    args = ["output", old["id"], "--stream", "stdout", "--offset", "0",
            "--length", str(len(encoded)), "--raw"]
    for _ in range(2):
        check(f.invoke(*args) == encoded, "older retained output changed")
    denied = f.invoke(*args, expected=None, root=f.other)
    check(not denied, "cross-workspace raw request returned data")
    check(counter.read_bytes() == b"x", "retrieving output re-executed the child")

    # A rejected state directory must not mask a real exit or trigger a retry.
    f.env["SASH_STATE_DIR"] = str(f.root / ".." / "private-marker")
    raw = f.invoke("run", "--json", "--", sys.executable, "-I", "-S", "-B", "-c",
                   "with open('calls','ab') as stream: stream.write(b'x')\nraise SystemExit(7)",
                   expected=1)
    unsaved = json.loads(raw)
    fields("unsaved", unsaved, code=7, cli_exit=1, id=None, storage_error="unsafe_state_dir")
    check("search_hint" not in unsaved, "offered search without an ID")
    check("Do not automatically repeat" in unsaved["storage_hint"]
          and b"private-marker" not in raw and (f.root / "calls").read_bytes() == b"x",
          "save failure must keep the exit, redact the path and prevent an automatic retry")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="path to the Sash executable")
    exe = parser.parse_args().exe.resolve()
    if not exe.is_file():
        parser.error(f"missing executable: {exe}")
    with tempfile.TemporaryDirectory(prefix="sash-run-") as folder:
        exercise(Fixture(exe, Path(folder).resolve()))
    print("PASS native argv, argument pipe, stdin, saved stdout, dual-stream limits, exit codes, timeout and saved output")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError, LookupError, TypeError, ValueError) as exc:
        sys.exit(f"FAIL run/output: {exc}")
