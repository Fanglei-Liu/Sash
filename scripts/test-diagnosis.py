"""Exercise real failing tests and compare immediate and retrieved diagnostics."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def check_once(work, name="counter"):
    # Check after the last read too. A replay could produce identical bytes.
    if (work / name).read_bytes() != b"x":
        raise ValueError(f"{work.name}/{name}: expected one test invocation")


def exercise(exe, base, framework, rustc_args=(), *, gbk=False, conflict=False,
             terse=False, parametrized=False):
    suffix = ("-gbk" if gbk else "-conflict" if conflict else "-terse" if terse
              else "-parametrized" if parametrized else "")
    work = base / (framework + suffix)
    work.mkdir()
    expected_detail = None
    if parametrized:
        source = work / "data - tests" / "test_many.py"
        source.parent.mkdir()
        (work / "pytest.ini").write_text("[pytest]\n", encoding="utf-8")
        source.write_text(
            'import pytest\n'
            '@pytest.mark.parametrize("number", [5], ids=["a - b"])\n'
            'def test_demo(number):\n'
            '    with open("counter", "ab") as f: f.write(b"x")\n'
            '    assert number == 4\n', encoding="utf-8")
        child = [sys.executable, "-I", "-B", "-m", "pytest", "-c", "pytest.ini",
                 "--noconftest", "-p", "no:cacheprovider", "--color=no", "--tb=short",
                 "-q", source.parent.name]
        path = source.relative_to(work).as_posix()
        expected_detail = (path + "::test_demo[a - b]", path, 5)
    elif framework == "pytest":
        source = work / "test_widget.py"
        output = '    print("\\u4e2d\\u6587")\n' if gbk else ""
        source.write_text(
            'def test_widget():\n'
            '    with open("counter", "ab") as f:\n'
            '        f.write(b"x")\n'
            f'{output}'
            f'    assert 2 == {2 if conflict else 3}\n', encoding="utf-8")
        # Isolated Python ignores PYTHONIOENCODING. Set only the fixture's
        # stdout codec, keeping the ASCII pytest summary and the raw GBK line.
        launch = ["-c", "import sys\nsys.stdout.reconfigure(encoding='gbk', errors='backslashreplace')\n"
                  "import pytest\nraise SystemExit(pytest.main())", "-s"] if gbk else ["-m", "pytest"]
        child = [sys.executable, "-I", *launch, "--color=no", "-q", source.name]
        if conflict:
            # Reproduce a wrapper that returns only the final command's status.
            wrapper = (
                "import subprocess,sys\n"
                "cmd=[sys.executable,'-I','-m','pytest','--color=no','-q']\n"
                "if subprocess.call([*cmd,'--missing-option','test_widget.py'])!=4: sys.exit(9)\n"
                "sys.exit(subprocess.call([*cmd,'test_widget.py']))"
            )
            child = [sys.executable, "-I", "-c", wrapper]
    else:
        source = work / "widget.rs"
        source.write_text(
            '#[test]\nfn test_widget() {\n'
            '    use std::io::Write;\n'
            '    std::fs::OpenOptions::new().create(true).append(true).open("counter")'
            '.unwrap().write_all(b"x").unwrap();\n'
            '    assert_eq!(2,3);\n}\n', encoding="utf-8")
        binary = work / ("widget.exe" if os.name == "nt" else "widget")
        subprocess.run(["rustc", *rustc_args, "--test", source.name, "-o", binary],
                       check=True, cwd=work)
        child = [binary, "--color", "never"]
        if terse:
            child.append("-q")
            expected_detail = ("test_widget", source.name, 5)

    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"), PYTEST_DISABLE_PLUGIN_AUTOLOAD="1",
               COLUMNS="160")
    for key in ("PYTEST_ADDOPTS", "PYTEST_PLUGINS", "RUST_BACKTRACE", "RUST_TEST_NOCAPTURE"):
        env.pop(key, None)

    def invoke(*args, status=0):
        p = subprocess.run([exe, *args], env=env, cwd=work, capture_output=True, timeout=40)
        if p.returncode != status:
            raise ValueError(f"unexpected Sash exit {p.returncode}: {p.stdout[:800]!r}")
        return json.loads(p.stdout)

    result = invoke("run", "--json", "--framework", framework, "--", *child,
                    status=0 if conflict else 1)
    evidence = result["diagnosis"]
    for _ in range(2):
        later = invoke("diagnose", result["id"], "--framework", framework, "--json")
        if later["diagnosis"] != evidence:
            raise ValueError("diagnostics changed between reads")
    if gbk:
        page = invoke("output", result["id"], "--stream", "stdout", "--length", "65536", "--json")
        if ("中文".encode("gbk") not in bytes.fromhex(page["hex"])
                or "invalid_utf8" not in evidence["unconfirmed"]
                or "1 failed" not in (evidence["summary"] or "")):
            raise ValueError(f"missing GBK output or intact pytest summary: {evidence}")
    check_once(work)
    if not evidence.get("evidence"):
        raise ValueError(f"no source excerpt for {work.name}")
    for item in evidence["evidence"]:
        page = invoke("output", result["id"], "--stream", item["stream"],
                      "--offset", str(item["offset"]), "--length", str(item["length"]), "--json")
        if bytes.fromhex(page["hex"]) != item["text"].encode("utf-8"):
            raise ValueError("failure excerpt disagrees with the saved bytes")
    check_once(work)
    if conflict:
        if (evidence["stage"] != "invocation" or evidence["code"] != 0
                or evidence["outcome"] != "unknown"
                or "conflicting_evidence" not in evidence["unconfirmed"]
                or "1 passed" not in (evidence["summary"] or "")
                or "ERROR: usage:" not in evidence.get("diagnostic", "")):
            raise ValueError(f"previous command failure was lost: {evidence}")
        print(work.name, "unknown, one wrapper invocation, two diagnoses")
        return
    expected = "unknown" if gbk else "reported_failures"
    if evidence["stage"] != "test" or evidence["outcome"] != expected:
        raise ValueError(f"unexpected diagnosis: {evidence}")
    if expected_detail:
        name = expected_detail[0]
        marker = f"{name} --- FAILED" if terse else f"FAILED {name} - "
        details = [((f["name"] or "").replace("\\", "/"),
                    (f["file"] or "").replace("\\", "/"), f["line"]) for f in evidence["failures"]]
        if (marker not in result["stdout"]["preview"].replace("\\", "/")
                or details != [expected_detail]):
            raise ValueError(f"missing {marker!r} or wrong location: {details!r}")
    elif not any("test_widget" in (f["name"] or "") for f in evidence["failures"]):
        raise ValueError(f"missing failure: {evidence} {result['stdout']['preview'][:800]!r}")
    print(work.name, evidence["outcome"], evidence["failures"], "one invocation, two diagnoses")


def check_offsets(exe, base):
    """A gap, damaged lines and multibyte text must not shift either pipe."""
    work = base / "offsets"
    work.mkdir()
    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"))
    first = "E   assert 红 == 蓝\r\n\r\ntest_color.py:9: AssertionError".encode()
    last = "FAILED 测试.py::test_last - assert 22 == 44".encode()
    head = b"X" * 3000 + b"\r\n\xff\n" + first + b"\r\n"
    tail = b"FAILED cut.py::bad\n\xff\n" + last + b"\nE   unfinished"
    child = (
        "import sys\n"
        "with open('counter','ab') as f: f.write(b'x')\n"
        f"sys.stdout.buffer.write({head!r}+b'x'*9000+{tail!r})\n"
        f"sys.stderr.buffer.write(b'\\xff\\n'+{last!r}+b'\\n')\n"
        "raise SystemExit(1)\n"
    )

    def invoke(*args, code=0):
        p = subprocess.run([exe, *args], cwd=work, env=env, capture_output=True, timeout=30)
        if p.returncode != code or p.stderr:
            raise ValueError((p.returncode, p.stderr[:200], p.stdout[:200]))
        return p.stdout

    reply = invoke("run", "--json", "--framework", "pytest", "--keep-bytes",
                   str(len(head)), "--tail-bytes", str(len(tail)), "--",
                   sys.executable, "-I", "-S", "-c", child, code=1)
    if not reply.index(b'"outcome"') < reply.index(b'"unconfirmed"') < reply.index(b'"evidence"'):
        raise ValueError("failure text appeared before the incomplete verdict")
    run = json.loads(reply)
    diag = run["diagnosis"]
    if (diag["outcome"] != "unknown" or "incomplete_output" not in diag["unconfirmed"]
            or "invalid_utf8" not in diag["unconfirmed"] or not (work / "counter").exists()
            or json.loads(invoke("diagnose", run["id"], "--framework", "pytest", "--json"))["diagnosis"] != diag):
        raise ValueError("a clipped stream was trusted or changed on readback")
    expected = [("stdout", head.index(first), first), ("stderr", 2, last),
                ("stdout", len(head) + 9000 + tail.index(last), last)]
    observed = []
    for row in [*diag["evidence"], *diag["tail_evidence"]["evidence"]]:
        raw = invoke("output", run["id"], "--stream", row["stream"], "--offset", str(row["offset"]),
                     "--length", str(row["length"]), "--raw")
        if raw != row["text"].encode("utf-8") or len(raw) != row["length"]:
            raise ValueError("wrong excerpt bytes")
        observed.append((row["stream"], row["offset"], raw))
    if observed != expected:
        raise ValueError(observed)
    check_once(work)
    print("PASS exact failure excerpts on both streams and across a saved gap")


def check_focus(exe, base):
    """Exercise an actual middle gap, retrieval links, limits and refusal to replay."""
    work = base / "long"
    work.mkdir()
    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"))

    def read(*args, code=0):
        p = subprocess.run([exe, *args], cwd=work, env=env, capture_output=True, timeout=30)
        if p.returncode != code or p.stderr:
            raise ValueError((p.returncode, p.stderr[:200], p.stdout[:200]))
        return p.stdout

    msg = "E   assert 151 == 152\r\n\r\nsrc/中文.py:7: AssertionError".encode()
    name = "FAILED src/中文.py::test_sum - assert 151 == 152".encode()
    body = (
        "import sys\nwith open('counter','ab') as f: f.write(b'x')\n"
        f"sys.stdout.buffer.write(b'x'*4095+b'\\nnoise\\n'+{msg!r}+b'\\r\\n'+b'y'*20000+b'\\n'+{name!r}+b'\\nend\\n')\n"
        "raise SystemExit(1)\n"
    )
    opts = ["run", "--focus", "--framework", "pytest", "--json", "--keep-bytes"]
    child = ["--", sys.executable, "-I", "-S", "-c", body]
    rejected = read(*opts, "1048576", *child, code=3)
    if json.loads(rejected)["error"] != "invalid_run_limits" or (work / "counter").exists():
        raise ValueError("the extra focus budget must be checked before launch")
    first = read(*opts, "4096", *child, code=1)
    r = json.loads(first)
    d = r["diagnosis"]
    if (b"151 == 152" not in first[:2048] or d["outcome"] != "unknown"
            or not r.get("previews_omitted") or "preview" in r["stdout"]
            or r["stdout"]["retained"] != 4096 + len(msg) + len(name)
            or len(r["stdout"]["missing_ranges"]) != 3 or not (work / "counter").exists()):
        raise ValueError("missing focused diagnostic or incorrect stream accounting")
    ident = r["id"]
    if json.loads(read("diagnose", ident, "--framework", "pytest", "--json"))["diagnosis"] != d:
        raise ValueError("a saved diagnosis changed")
    for fmt in ["--json", "--ascii-json"]:
        page = read("output", ident, "--length", "65536", fmt)
        if (b'"next_range"' not in page[:512] or json.loads(page)["next_range"] != 4102
                or json.loads(page)["next_offset"] is not None):
            raise ValueError("middle range is not discoverable before the long prefix")
    raw = [read("output", ident, "--offset", str(q["offset"]), "--length", "65536", "--raw")
           for q in d["focus_evidence"]]
    if raw != [msg, name]:
        raise ValueError("a page crossed a gap or lost an original byte")
    for start, end in r["stdout"]["missing_ranges"]:
        for offset in [start, end - 1]:
            problem = read("output", ident, "--offset", str(offset), "--json", code=3)
            if json.loads(problem)["error"] != "offset_not_retained":
                raise ValueError("missing byte was returned")
    for tail in (0, 9, 19, 20):
        out = json.loads(read(*opts, "0", "--no-store", "--tail-bytes", str(tail),
                              "--", sys.executable, "-I", "-S", "-c",
                              "import sys;sys.stdout.buffer.write(b'noise\\nE   critical\\nnotes\\n');sys.exit(1)", code=1))
        if out["id"] or out.get("previews_omitted") or "critical" not in json.dumps(out["diagnosis"]):
            raise ValueError("a tail boundary hid the first error or an unsaved preview")
    zero = read(*opts, "0", "--", sys.executable, "-I", "-S", "-c", "print('E   private example')")
    if b"private example" in zero or json.loads(zero)["stdout"]["retained"] != 0:
        raise ValueError("an ordinary successful run saved extra text")
    check_once(work)
    print("PASS focused failure in a middle gap, early navigation and zero-exit limits")

    short = b"test_invoice.py:8: in test_invoice\r\n    assert actual == wanted\r\nE   assert 40091 == 40062"
    line = r"D:\项目 folder\test_invoice.py:8: assert 40091 == 40062".encode()
    source = (
        "import sys\nwith open('pytest-counter','ab') as f: f.write(b'x')\n"
        "gap = b'\\n' + b'x' * 16000 + b'\\n'\n"
        f"sys.stdout.buffer.write(gap + {short!r} + gap + {line!r} + gap)\n"
        "raise SystemExit(1)\n"
    )
    out = json.loads(read(*opts, "2048", "--tail-bytes", "2048", "--", sys.executable,
                          "-I", "-S", "-c", source, code=1))
    diag = out["diagnosis"]
    if (diag["outcome"] != "unknown" or diag["failures"] or "incomplete_output" not in diag["unconfirmed"]
            or len(diag["focus_evidence"]) != 2 or not (work / "pytest-counter").exists()
            or json.loads(read("diagnose", out["id"], "--framework", "pytest", "--json"))["diagnosis"] != diag):
        raise ValueError("short and line tracebacks changed the verdict or lost their evidence")
    for q, expected, offset in zip(diag["focus_evidence"], (short, line), (16002, 32004 + len(short))):
        if (q["stream"] != "stdout" or q["kind"] != "pytest_message" or q["offset"] != offset
                or q["length"] != len(expected) or q["text"].encode() != expected
                or read("output", out["id"], "--offset", str(offset), "--length", "65536", "--raw") != expected):
            raise ValueError("wrong pytest traceback position or bytes")
        problem = read("output", out["id"], "--offset", str(offset + len(expected)), "--json", code=3)
        if json.loads(problem)["error"] != "offset_not_retained":
            raise ValueError("traceback included unretained bytes")
    check_once(work, "pytest-counter")
    print("PASS pytest short and line assertions inside a gap, exact bytes and saved diagnosis")

    # Put an exception on either side of the assertion and a second copy on
    # the other pipe. Never infer which test owns a location from its name.
    lookup = b"test_cache.py:3: in test_get\r\n    row['id']\r\nE   KeyError: 'id'"
    cleanup = r"D:\project path\test_cache.py:12: RuntimeError: cleanup".encode()
    source = (
        "import sys\nwith open('exception-counter','ab') as f: f.write(b'x')\n"
        "gap = b'\\n' + b'x' * 16000 + b'\\n'\n"
        f"sys.stdout.buffer.write(gap + {lookup!r} + gap + {short!r} + gap + {cleanup!r} + gap)\n"
        f"sys.stderr.buffer.write(gap + {lookup!r} + gap)\n"
        "raise SystemExit(1)\n"
    )
    out = json.loads(read(*opts, "2048", "--tail-bytes", "2048", "--", sys.executable,
                          "-I", "-S", "-c", source, code=1))
    diag = out["diagnosis"]
    if (diag["outcome"] != "unknown" or diag["failures"] or not (work / "exception-counter").exists()
            or json.loads(read("diagnose", out["id"], "--framework", "pytest", "--json"))["diagnosis"] != diag):
        raise ValueError("exception evidence changed the verdict or saved diagnosis")
    wanted = []
    for pipe, fragments in (("stdout", [lookup, short, cleanup]), ("stderr", [lookup])):
        offset = 16002
        for raw in fragments:
            wanted.append(dict(stream=pipe, kind="pytest_message", offset=offset,
                               length=len(raw), text=raw.decode()))
            if read("output", out["id"], "--stream", pipe, "--offset", str(offset),
                    "--length", "65536", "--raw") != raw:
                raise ValueError("wrong exception bytes or gap boundary")
            offset += len(raw) + 16002
    if diag["focus_evidence"] != wanted:
        raise ValueError("exception location or assertion missing from first reply")
    check_once(work, "exception-counter")
    print("PASS pytest exception frames and assertions in both saved streams")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--excerpts-only", action="store_true",
                        help="Check saved byte ranges and focus without building test projects")
    parser.add_argument("--with-pytest", action="store_true")
    parser.add_argument("--rustc-arg", action="append", default=[],
                        help="Repeat for a non-default test linker, e.g. --rustc-arg=-Clinker=rust-lld")
    options = parser.parse_args()
    if options.excerpts_only and (options.with_pytest or options.rustc_arg):
        parser.error("--excerpts-only cannot run framework projects")
    exe = options.exe.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="sash-tests-") as folder:
        base = Path(folder).resolve()
        check_offsets(exe, base)
        check_focus(exe, base)
        if options.excerpts_only:
            return
        exercise(exe, base, "rust", options.rustc_arg)
        exercise(exe, base, "rust", options.rustc_arg, terse=True)
        if options.with_pytest:
            exercise(exe, base, "pytest")
            exercise(exe, base, "pytest", parametrized=True)
            exercise(exe, base, "pytest", gbk=True)
            exercise(exe, base, "pytest", conflict=True)


if __name__ == "__main__":
    main()
