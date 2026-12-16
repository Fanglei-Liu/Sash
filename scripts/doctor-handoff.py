"""Run python -B scripts/doctor-handoff.py PATH_TO_SASH. One CLI invocation per sample."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

SAMPLE = r"""a '' b '{"x":"a b"}' c '中文' d 'path with space\'"""
EXPECTED = ["a", "", "b", '{"x":"a b"}', "c", "中文", "d", "path with space\\"]
KEYS = ["empty", "json", "unicode", "trailing_backslash"]


def require(condition):
    if not condition:
        raise ValueError("Unexpected CLI result")


def outcome(values):
    boundaries = [values.index(k) for k in "abcd"] + [len(values)]
    require(boundaries[0] == 0 and sorted(boundaries) == boundaries)
    return {k: values[i+1:j] == [v]
            for k, i, j, v in zip(KEYS, boundaries, boundaries[1:], EXPECTED[1::2])}


def validate(p, expected):
    data = json.loads(p.stdout)
    ok = all(expected.values())
    require(not p.stderr and p.returncode == data["cli_exit"] == (0 if ok else 2))
    require(data["ok"] is ok and data["handoff"] == dict(expected, ok=ok))
    require(data["parent_shell"] is None and data["native_probe"]["exit_code"] == 23)
    require(ok or "--args-file" in data["hint"])
    quoted_hint = sys.platform == "win32" and not expected["json"]
    for option in ("--terms-stdin", "--args-stdin"):
        require((option in data["hint"]) == quoted_hint)


def run(exe, work):
    env = dict(os.environ, SASH_TEST_EXE=str(exe), SASH_TEST_PY=sys.executable)

    def call(argv, **options):
        p = subprocess.run(argv, env=env, cwd=work, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=30, **options)
        require(b"redacted_test" not in p.stdout + p.stderr)
        return p

    doctor = [exe, "doctor", "--json"]
    plain = call(doctor)
    require(plain.returncode == 0 and "handoff" not in json.loads(plain.stdout))
    request = [*doctor, "--handoff"]
    validate(call([*request, "--", *EXPECTED]), outcome(EXPECTED))
    split = ["a", "b", "split", "redacted_test", *EXPECTED[4:]]
    validate(call([*request, "--", *split]), outcome(split))
    validate(call([*request, "--lang", "zh", "--", *split]), outcome(split))
    missing_empty = [EXPECTED[0], *EXPECTED[2:]]
    validate(call([*request, "--", *missing_empty]), outcome(missing_empty))
    for invalid in ([], ["redacted_test"], ["--", "redacted_test"], ["--", *EXPECTED, "d"]):
        error = call([*request, *invalid])
        require(error.returncode == 3 and json.loads(error.stdout)["error"] == "invalid_handoff_sample")
    zh = call([exe, "--json", "--lang", "zh", "doctor", "--handoff", "redacted_test"])
    require(zh.returncode == 3 and "固定示例" in json.loads(zh.stdout)["hint"])
    other = call([exe, "find", "doctor", "--json", "--handoff"])
    require(other.returncode == 3 and json.loads(other.stdout)["error"] != "invalid_handoff_sample")
    if sys.platform != "win32":
        return
    for name, legacy in (("powershell.exe", False), ("pwsh.exe", False), ("pwsh.exe", True)):
        lines = [
            "$ErrorActionPreference = 'Stop'",
            "$PSNativeCommandUseErrorActionPreference = $false",
            "[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)",
        ]
        if legacy:
            lines.append("$PSNativeCommandArgumentPassing = 'Legacy'")
        # Python observes the same source literals independently, with ASCII JSON output.
        lines += [
            "& $env:SASH_TEST_PY -I -S -B -c 'import sys,json;print(json.dumps(sys.argv[1:]))' -- " + SAMPLE,
            "if ($LASTEXITCODE -ne 0) { throw 'Control failed' }",
            "& $env:SASH_TEST_EXE doctor --json --handoff -- " + SAMPLE,
            "exit $LASTEXITCODE",
        ]
        shell = shutil.which(name)
        require(shell)
        p = call([shell, "-NoProfile", "-NonInteractive", "-Command", "\n".join(lines)],
                 creationflags=subprocess.CREATE_NO_WINDOW)
        raw, p.stdout = p.stdout.split(b"\n", 1)
        values = json.loads(raw)
        require(values[0] == "--")
        expected = outcome(values[1:])
        validate(p, expected)
        print(name, "Legacy" if legacy else "default", expected)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sash-handoff-") as work:
        run(Path(sys.argv[1]).resolve(strict=True), work)
    print("PASS fixed handoff, native control, malformed input and redaction")
