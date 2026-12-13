"""Check a supplied Sash executable against isolated, generated pytest cases."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from xml.etree import ElementTree


# Disable optional interactive readline in these noninteractive children.
# An older Windows pyreadline can emit warnings before collection begins.
PYTEST = ["-I", "-B", "-c",
          "import sys; sys.modules['readline']=None; import pytest; sys.exit(pytest.main())",
          "-c", "pytest.ini", "--noconftest",
          "-p", "no:cacheprovider", "--capture=no", "--color=no", "--tb=short", "-q"]
WRAPPER = f"""import subprocess, sys, time
cmd = [sys.executable, *{PYTEST!r}]
def step(expected, *args, **options):
    proc = subprocess.run([*cmd, *args], **options)
    if proc.returncode != expected:
        raise SystemExit(90)
    return proc
"""


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def exercise(exe, base):
    work = base / "cases"
    work.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("PYTEST_")}
    env.update(PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", SASH_STATE_DIR=str(base / "state"))
    samples = {
        "pytest.ini": "[pytest]\n",
        "test_empty.py": "",
        "test_skip.py": "import pytest\ndef test_skip(): pytest.skip('fixture')\n",
        "test_ok.py": "def test_ok(): pass\n",
        "test_bad.py": "def test_bad(): assert False\n",
        "test_both.py": """import pytest
@pytest.fixture
def broken():
    yield
    raise RuntimeError("teardown failed")
def test_both(broken):
    assert False
""",
        "test_collection.py": "raise RuntimeError('stop collection')\n",
        "test_witness.py": "def test_witness(): open('unexpected', 'x').close()\n",
    }
    for name, source in samples.items():
        (work / name).write_text(source, encoding="utf8")

    def run(code, stage, outcome, *args, script=None):
        command = [*PYTEST, *args] if script is None else ["-I", "-B", "-c", WRAPPER + script]
        timed_out = code is None
        status = 2 if timed_out else int(code != 0)
        proc = subprocess.run(
            [exe, "run", "--framework", "pytest", "--json", "--timeout-ms",
             "4000" if timed_out else "20000", "--", sys.executable, *command],
            env=env, cwd=work, stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
        )
        record = json.loads(proc.stdout)
        require(proc.returncode == record["cli_exit"] == status and record["code"] == code
                and record["timed_out"] is timed_out and record["id"], f"expected child code {code}")
        d = record["diagnosis"]
        require(d["code"] == code and d["timed_out"] is timed_out
                and d["complete"] is not timed_out and d["stage"] == stage
                and d["outcome"] == outcome, f"expected {stage} and {outcome}")
        return d

    checks = {}
    d = run(5, "collection", "no_tests", "test_empty.py")
    require("no tests ran" in d["summary"] and not d["failures"], "no_tests")
    checks["no_tests"] = "Empty pytest file returned 5 and a no_tests collection outcome."
    d = run(0, "test", "skipped", "test_skip.py")
    require("1 skipped" in d["summary"] and not d["failures"], "all_skipped")
    checks["all_skipped"] = "One skipped test returned 0 with outcome skipped."
    d = run(1, "mixed", "reported_failures", "test_both.py")
    require("1 failed" in d["summary"] and "1 error" in d["summary"]
            and any(f["name"] == "test_both.py::test_both" for f in d["failures"]),
            "failure_and_teardown")
    checks["failure_and_teardown"] = "One assertion failure and one teardown error gave stage mixed."
    d = run(2, "collection", "reported_failures", "test_collection.py", "test_witness.py")
    require(not (work / "unexpected").exists()
            and any(f["file"] == "test_collection.py" for f in d["failures"]),
            "collection_interrupted")
    checks["collection_interrupted"] = "A collection error identified its file and prevented a witness test."

    # The checker reads JUnit XML independently. Sash sees only the process streams and status.
    report = work / "results.xml"
    run(0, "test", "reported_passes", "test_ok.py", "--junitxml=results.xml")
    stale = report.read_bytes()
    require(ElementTree.fromstring(stale).find(".//testcase").get("name") == "test_ok", "stale XML")
    d = run(1, "test", "reported_failures", "test_bad.py")
    require(report.read_bytes() == stale
            and any(f["name"] == "test_bad.py::test_bad" for f in d["failures"]), "stale_report")
    checks["stale_report"] = "A previous passing JUnit file stayed unchanged. The current failure was named."

    d = run(0, "invocation", "unknown", script="""
step(4, "--invalid-sample-option", "test_ok.py")
step(0, "test_ok.py")
""")
    require("conflicting_evidence" in d["unconfirmed"] and "1 passed" in d["summary"]
            and "ERROR: usage:" in d["diagnostic"], "earlier_failure")
    checks["earlier_failure"] = "A pytest usage error survived a later success and wrapper exit 0."
    d = run(0, "test", "unknown", script="""
step(1, "test_bad.py", "--junitxml=results.xml")
step(0, "test_ok.py")
""")
    require(ElementTree.parse(report).find(".//testcase/failure") is not None
            and {"multiple_summaries", "conflicting_evidence"} <= set(d["unconfirmed"])
            and "1 failed" in d["summary"], "conflicting_reports")
    checks["conflicting_reports"] = (
        "The checker found a JUnit failure. Conflicting console summaries and wrapper exit 0 gave unknown.")

    d = run(0, "unknown", "unknown", script="""
raw = step(0, "test_ok.py", stdout=subprocess.PIPE).stdout
prefix, marker, tail = raw.partition(b"1 passed")
if not prefix or not marker or not tail:
    raise SystemExit(91)
sys.stdout.buffer.write(prefix + marker[:4])
""")
    require("no_recognized_summary" in d["unconfirmed"] and d["summary"] is None, "upstream_truncation")
    checks["upstream_truncation"] = "A wrapper cut a real pass summary mid-word. Exit 0 still gave unknown."
    d = run(None, "test", "unknown", script="""
step(1, "test_bad.py")
time.sleep(20)
""")
    require("incomplete_output" in d["unconfirmed"] and "missing_exit_code" in d["unconfirmed"]
            and any(f["name"] == "test_bad.py::test_bad" for f in d["failures"]),
            "failure_before_timeout")
    checks["failure_before_timeout"] = "The test failure remained named after wrapper timeout. Outcome unknown."
    return checks


def check(exe: Path) -> dict:
    try:
        with tempfile.TemporaryDirectory(prefix="sash-diagnosis-") as folder:
            return exercise(exe.resolve(strict=True), Path(folder).resolve())
    except (OSError, subprocess.SubprocessError, LookupError, TypeError, AttributeError,
            ElementTree.ParseError) as error:
        raise ValueError(f"diagnosis check failed ({type(error).__name__})") from error


if __name__ == "__main__":
    print(json.dumps(check(Path(sys.argv[1])), indent=2))
