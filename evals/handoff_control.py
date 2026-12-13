"""Check fixed literal lists through an isolated Windows Python echo program.

Run python -B evals/handoff_control.py PATH_TO_SASH PATH_TO_FASTSH.
Uses two trusted executables, Windows PowerShell, PowerShell 7 and CPython.
No install, shell hooks, agent settings, project files or model requests.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import random
import shlex
import shutil
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from shell_choice import fragile
from shell_handoff import CASES


ECHO = ["-I", "-S", "-B", "echo.py"]
ARMS = ("direct", "fastsh", "adjusted", "sash", "select_fastsh", "select_sash")
PATHS = ("HOME", "USERPROFILE", "APPDATA", "XDG_CONFIG_HOME", "LOCALAPPDATA", "TEMP",
         "TMP", "XDG_STATE_HOME", "XDG_CACHE_HOME")


def require(ok, error):
    if not ok:
        raise ValueError(error)


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def environment(home):
    keep = {"SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "PATHEXT", "PATH", "COMSPEC",
            "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    env.update({k: str(home) for k in PATHS})
    env.update(FASTSH_NO_METRICS="1", HOMEDRIVE=home.drive, HOMEPATH=str(home)[len(home.drive):],
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0")
    return env


def literal(value):
    return "'" + value.replace("'", "''") + "'"


def fastsh_args(values, adjusted):
    line = shlex.join([Path(sys.executable).as_posix(), *ECHO, *values])
    # These fixed cases have no backslash directly before a double quote.
    # This is not a general escaping routine for other input.
    if adjusted:
        require('\\"' not in line, "fixture needs a different quoting strategy")
        return line.replace('"', '\\"')
    return line


def observe(row, expected, exit_code):
    try:
        actual = json.loads(row)
    except (ValueError, UnicodeError):
        actual = None
    return "exit_error" if exit_code else "intact" if actual == expected else "changed_or_unreadable"


def check(route, shell, legacy, home, env):
    work = home / route
    work.mkdir()
    (work / "echo.py").write_bytes(
        b"import json,sys\nwith open('seen','ab') as f: f.write(bytes([int(sys.argv[1])]))\n"
        b"print(json.dumps(sys.argv[2:]))\n")
    lines = ["$ErrorActionPreference='Stop'", "$PSNativeCommandUseErrorActionPreference=$false",
             "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)"]
    if legacy:
        lines.append("$PSNativeCommandArgumentPassing='Legacy'")
    lines.append("Write-Output ($PSVersionTable.PSVersion.ToString() + '/' + $PSNativeCommandArgumentPassing)")
    # The only interpolated shell literals come from this fixed public fixture.
    old = legacy or Path(shell).stem.lower() == "powershell"
    wrappers = 0
    for i, values in enumerate(CASES.values()):
        path = route
        if route.startswith("select_"):
            path = "direct"
            if old and fragile(values):
                path = "adjusted" if route == "select_fastsh" else "sash"
        wrappers += int(path != "direct")
        values = [str(i), *values]
        array = ", ".join(map(literal, ECHO + values))
        if path in ("fastsh", "adjusted"):
            adjust = path == "adjusted" and old
            lines.append("& $env:TEST_FASTSH run -q " + literal(fastsh_args(values, adjust)))
        elif path == "direct":
            lines.extend([f"$items=@({array})", "& $env:TEST_PY @items"])
        else:
            lines.extend([f"$items=@({array})", "& {",
                          "  $OutputEncoding=[Text.UTF8Encoding]::new($true)",
                          "  ConvertTo-Json -InputObject $items -Compress | "
                          "& $env:TEST_SASH run --json --no-store --args-stdin -- $env:TEST_PY",
                          "}"])
        lines.append(f"Write-Output ('result-{i}:' + $LASTEXITCODE)")
    command = [shell, "-NoProfile", "-NonInteractive", "-Command", "\n".join(lines)]
    start = perf_counter_ns()
    process = subprocess.run(command,
                             env=env, cwd=work, stdin=subprocess.DEVNULL, capture_output=True,
                             timeout=90, creationflags=subprocess.CREATE_NO_WINDOW)
    elapsed = perf_counter_ns() - start
    require(not process.returncode, f"invalid {route} shell execution")
    raw = process.stdout.decode("utf-8").splitlines()
    mode = raw.pop(0)
    require(not legacy or mode.endswith("/Legacy"), "unexpected shell mode")
    result = {}
    for i, (name, expected) in enumerate(CASES.items()):
        prefix = f"result-{i}:"
        row = []
        while raw and not raw[0].startswith(prefix):
            row.append(raw.pop(0))
        require(raw, "missing exit")
        status = int(raw.pop(0)[len(prefix):])
        output = "\n".join(row)
        if route == "sash" or (route == "select_sash" and old and fragile(expected)):
            answer = json.loads(output)
            require(answer["cli_exit"] == status == answer["code"] == 0
                    and answer["stdout"]["complete"] and not answer["stdout"]["preview_lossy"]
                    and answer["id"] is None, "invalid Sash observation")
            output = answer["stdout"]["preview"]
        result[name] = observe(output, expected, status)
    calls = (work / "seen").read_bytes()
    require(not raw and list(calls) == sorted(set(calls)) and max(calls) < len(CASES),
            "unexpected execution count")
    for i, name in enumerate(CASES):
        if i not in calls:
            require(result[name] == "exit_error", "missing child without an error")
            result[name] = "not_started"
    require(not process.stderr or "not_started" in result.values(), "unexpected diagnostic")
    return mode, dict(wrapped=wrappers, outcomes=result), elapsed


def run(args):
    files = dict(sash=args.sash.resolve(strict=True), fastsh=args.fastsh.resolve(strict=True),
                 driver=Path(__file__), cases=Path(__file__).with_name("shell_handoff.py"),
                 policy=Path(__file__).with_name("shell_choice.py"))
    hashes = {k: digest(v) for k, v in files.items()}
    rows = []
    rng = random.Random(args.seed)
    for name, legacy in (("powershell.exe", False), ("pwsh.exe", False), ("pwsh.exe", True)):
        shell = shutil.which(name)
        require(shell, "missing PowerShell")
        row = dict(outcomes={}, sessions=[])
        order = list(ARMS)
        rng.shuffle(order)
        shifts = list(range(len(order)))
        rng.shuffle(shifts)
        for i, shift in enumerate([0] + shifts):
            for route in order[shift:] + order[:shift]:
                # A short path leaves space for nested package-specific shell caches.
                with tempfile.TemporaryDirectory(prefix="sash-literals-", dir=Path.cwd()) as folder:
                    home = Path(folder).resolve()
                    env = environment(home)
                    env.update(TEST_FASTSH=str(files["fastsh"]), TEST_SASH=str(files["sash"]),
                               TEST_PY=sys.executable)
                    mode, result, elapsed = check(route, shell, legacy, home, env)
                require(row.setdefault("shell", mode) == mode, "mode changed")
                require(row["outcomes"].setdefault(route, result) == result, "unstable outcomes")
                row["sessions"].append(dict(round=i, arm=route, ns=elapsed))
            if args.smoke:
                break
        rows.append(row)
    require(all(digest(path) == hashes[k] for k, path in files.items()), "input changed")
    return dict(schema=1, python=platform.python_version(), runs=rows, sha256=hashes,
                seed=args.seed, smoke=args.smoke, os=platform.system(), machine=platform.machine(),
                timing="Wall nanoseconds for one fresh PowerShell process and twelve commands. "
                       "Round zero is a warmup. Preparation and judging excluded.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path)
    parser.add_argument("fastsh", type=Path)
    parser.add_argument("--seed", type=int, default=417)
    parser.add_argument("--smoke", action="store_true", help="Only check correctness in round zero")
    parsed = parser.parse_args()
    if os.name != "nt":
        parser.error("Windows required")
    print(json.dumps(run(parsed), indent=2))
