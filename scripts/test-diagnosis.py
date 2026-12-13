"""Exercise real failing tests and compare immediate and retrieved diagnostics."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def exercise(exe, base, framework, rustc_args=()):
    work = base / framework
    work.mkdir()
    if framework == "pytest":
        source = work / "test_widget.py"
        source.write_text(
            'def test_widget():\n'
            '    with open("counter", "ab") as f:\n'
            '        f.write(b"x")\n'
            '    assert 2 == 3\n', encoding="utf-8")
        child = [sys.executable, "-I", "-m", "pytest", "--color=no", "-q", source.name]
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

    env = dict(os.environ, SASH_STATE_DIR=str(base / "state"), PYTEST_DISABLE_PLUGIN_AUTOLOAD="1")
    for key in ("PYTEST_ADDOPTS", "PYTEST_PLUGINS", "RUST_BACKTRACE"):
        env.pop(key, None)

    def invoke(*args, status=0):
        p = subprocess.run([exe, *args], env=env, cwd=work, capture_output=True, timeout=40)
        if p.returncode != status:
            raise ValueError(f"unexpected Sash exit {p.returncode}: {p.stdout[:800]!r}")
        return json.loads(p.stdout)

    result = invoke("run", "--json", "--framework", framework, "--", *child, status=1)
    evidence = result["diagnosis"]
    for _ in range(2):
        later = invoke("diagnose", result["id"], "--framework", framework, "--json")
        if later["diagnosis"] != evidence:
            raise ValueError("diagnostics changed between reads")
    if (work / "counter").read_bytes() != b"x":
        raise ValueError("a retrieval ran the test again")
    if (evidence["stage"] != "test" or evidence["outcome"] != "reported_failures"
            or not any("test_widget" in (f["name"] or "") for f in evidence["failures"])):
        raise ValueError(f"missing failure: {evidence} {result['stdout']['preview'][:800]!r}")
    print(framework, evidence["outcome"], evidence["failures"], "one invocation, two retrievals")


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
        if options.with_pytest:
            exercise(exe, base, "pytest")


if __name__ == "__main__":
    main()
