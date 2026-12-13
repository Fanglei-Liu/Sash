"""Exercise real failing tests and compare immediate and retrieved diagnostics."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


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
    if (work / "counter").read_bytes() != b"x":
        raise ValueError("a retrieval ran the test again")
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--with-pytest", action="store_true")
    parser.add_argument("--rustc-arg", action="append", default=[],
                        help="Repeat for a non-default test linker, e.g. --rustc-arg=-Clinker=rust-lld")
    options = parser.parse_args()
    exe = options.exe.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="sash-tests-") as folder:
        base = Path(folder).resolve()
        exercise(exe, base, "rust", options.rustc_arg)
        exercise(exe, base, "rust", options.rustc_arg, terse=True)
        if options.with_pytest:
            exercise(exe, base, "pytest")
            exercise(exe, base, "pytest", parametrized=True)
            exercise(exe, base, "pytest", gbk=True)
            exercise(exe, base, "pytest", conflict=True)


if __name__ == "__main__":
    main()
