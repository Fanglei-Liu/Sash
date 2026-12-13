"""Windows-only check of fixed first-choice commands, separate from model behavior.

Run with Python 3.9+ and an absolute or relative Sash executable. All probes,
inputs and PowerShell source fragments are fixed by Sash's own fixtures.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


from shell_handoff import CASES


def fragile(args):
    """Route on literal values, independently of the case name and outcome."""
    return any(not s or '"' in s or (s.endswith("\\") and any(c.isspace() for c in s))
               for s in args)


FILES = ["docs/agent-cli.txt", "docs/agent-mcp.txt"]
PROBE = (
    "import json,os,sys;f=open('calls.bin','ab');"
    "f.write(bytes([int(os.environ['SASH_CHOICE_SLOT'])]));f.close();"
    "print(json.dumps(sys.argv[1:]))"
)


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def literal(string):
    return "'" + string.replace("'", "''") + "'"


def commands(legacy, rg):
    # Never interpolate user input or executable paths into PowerShell source.
    lines = ["$ErrorActionPreference = 'Stop'", "$initial = $OutputEncoding",
             "$probe = " + literal(PROBE)]
    if legacy:
        lines.append("$PSNativeCommandArgumentPassing = 'Legacy'")
    lines.extend([
        "Write-Output ($PSVersionTable.PSVersion.ToString() + '/' + $PSNativeCommandArgumentPassing)",
        "$all = @(Get-Command sash-choice-test.exe -CommandType Application -All)",
        "$chosen = @(Get-Command sash-choice-test.exe -CommandType Application)[0].Source",
        "if ($all.Count -ne 2 -or $chosen -isnot [string] -or "
        "$chosen -ne $env:SASH_CHOICE_FIRST) { throw 'unexpected command resolution' }",
        "Write-Output ('selected/' + $all.Count)",
        "$legacy = $PSVersionTable.PSVersion.Major -lt 7 -or "
        "$PSNativeCommandArgumentPassing -notin @('Standard','Windows')",
    ])
    # All selected calls precede the independent controls. No retry on failure.
    tests = [("selected", name) for name in CASES]
    tests += [("control", name) for name, args in CASES.items() if fragile(args)]
    tests.append(("unquoted", "compiler"))
    for slot, (kind, name) in enumerate(tests):
        lines.append(f"$env:SASH_CHOICE_SLOT = '{slot}'")
        args = [literal(v) for v in CASES[name]]
        direct = " ".join(args) if kind != "unquoted" else "-Clinker-flavor=ld.lld"
        use_rule = kind == "selected" and fragile(CASES[name])
        if use_rule:
            lines.extend([
                "if ($legacy) {",
                "  & {",
                "    $OutputEncoding = [Text.UTF8Encoding]::new($true)",
                "    $items = @('-I','-S','-B','-c',$probe," + ",".join(args) + ")",
                "    ConvertTo-Json -InputObject $items -Compress | "
                "& $env:SASH_CHOICE_EXE run --no-store --json --args-stdin -- $env:SASH_CHOICE_PY",
                "    Write-Output ('pipe/' + $LASTEXITCODE)",
                "  }",
                "} else {",
            ])
        # Literal tokens in the command itself. No pre-built array or splatting.
        lines.extend([
            "& $env:SASH_CHOICE_PY -I -S -B -c $probe " + direct,
            "Write-Output ('direct/' + $LASTEXITCODE)",
        ])
        if use_rule:
            lines.append("}")
    lines.append("if (![Object]::ReferenceEquals($initial,$OutputEncoding)) { throw 'encoding leaked' }")
    lines.extend([
        "& $env:SASH_CHOICE_EXE find TEST_NEEDLE --scope directory "
        "-g 'docs/agent*.txt' --no-store --json",
        "Write-Output ('sash-glob/' + $LASTEXITCODE)",
        "& $env:SASH_CHOICE_EXE find TEST_NEEDLE --scope directory "
        "--path 'docs/absent.txt' --no-store --json",
        "Write-Output ('sash-gap/' + $LASTEXITCODE)",
    ])
    if rg:
        lines.extend([
            "& $env:SASH_CHOICE_RG --no-config -l TEST_NEEDLE docs/agent*.txt",
            "Write-Output ('rg-literal/' + $LASTEXITCODE)",
            "& $env:SASH_CHOICE_RG --no-config -l -g 'agent*.txt' TEST_NEEDLE docs",
            "Write-Output ('rg-glob/' + $LASTEXITCODE)",
        ])
    return "\n".join(lines), tests


def measure(shell, legacy, folder, env):
    work = folder / ("legacy" if legacy else Path(shell).stem)
    (work / "docs").mkdir(parents=True)
    for name in FILES + ["docs/unrelated.txt"]:
        (work / name).write_bytes(b"TEST_NEEDLE\n")
    script, tests = commands(legacy, env.get("SASH_CHOICE_RG"))
    result = subprocess.run(
        [shell, "-NoProfile", "-NonInteractive", "-Command", script],
        cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=90,
    )
    require(result.returncode == 0, f"shell exited {result.returncode}: {result.stderr[:240]!r}")
    marks = (work / "calls.bin").read_bytes()
    require(marks == bytes(range(len(tests))), "missing, repeated or reordered Python invocations")
    lines = [v for v in result.stdout.decode("ascii").splitlines() if v]
    version, mode = lines.pop(0).split("/")
    require(lines.pop(0) == "selected/2", "expected one path from two installations")
    require(not legacy or mode == "Legacy", "Legacy mode not active")
    old = int(version.split(".")[0]) < 7 or mode not in ("Standard", "Windows")
    pipes, altered = [], []
    for kind, name in tests:
        raw, status = lines.pop(0), lines.pop(0)
        via_pipe = kind == "selected" and fragile(CASES[name]) and old
        route = "pipe" if via_pipe else "direct"
        require(status == route + "/0", f"{version} {kind} {name}: {status}")
        actual = json.loads(raw)
        if via_pipe:
            pipes.append(name)
            require(actual["code"] == actual["cli_exit"] == 0 and actual["status"] == "exited"
                    and actual["stdout"]["complete"] and not actual["stdout"]["preview_lossy"]
                    and actual["id"] is None, f"bad run record for {name}")
            actual = json.loads(actual["stdout"]["preview"])
        if kind == "unquoted":
            unquoted = actual
        elif kind == "control":
            if actual != CASES[name]:
                altered.append(name)
        else:
            require(actual == CASES[name], f"{version} {mode} changed {name} on {route}")

    data = json.loads(lines.pop(0))
    require(lines.pop(0) == "sash-glob/0" and data["complete"] is True and data["cli_exit"] == 0
            and data["files_read"] == data["total"] == len(FILES)
            and sorted(h["path"] for h in data["hits"]) == FILES, "incorrect Sash glob")
    gap = json.loads(lines.pop(0))
    require(lines.pop(0) == "sash-gap/2" and gap["cli_exit"] == 2
            and gap["complete"] is False and gap["issue_count"] == 1, "missing native status")
    raw_glob = "unavailable"
    if env.get("SASH_CHOICE_RG"):
        # The direct control may change with shell or tool versions.
        end = next(i for i, line in enumerate(lines) if line.startswith("rg-literal/"))
        raw_glob = lines[end]
        lines = lines[end+1:]
        require(lines.pop() == "rg-glob/0", "rg glob did not succeed")
        require(sorted(p.replace("\\", "/") for p in lines) == FILES, "incorrect rg glob")
    else:
        require(not lines, "unexpected shell output")
    return dict(
        shell=version, mode=mode or "Windows PowerShell", selected_exact=len(CASES),
        selected_direct=len(CASES) - len(pipes), selected_pipe=pipes,
        controls_changed_with_exit_zero=altered, unquoted_compiler_argv=unquoted,
        selected_probe_calls=len(CASES), control_probe_calls=len(marks) - len(CASES),
        each_probe_once=True, sash_glob="passed", gap_exit=gap["cli_exit"], rg_control=raw_glob,
        duplicate_executable="first of two",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sash", type=Path)
    args = parser.parse_args()
    exe = args.sash.resolve(strict=True)
    shells = [shutil.which(name) for name in ("powershell.exe", "pwsh.exe")]
    if os.name != "nt" or not all(shells):
        parser.error("Windows PowerShell 5.1 and PowerShell 7 are required")
    with tempfile.TemporaryDirectory(prefix="sash-choice-") as temp:
        base = Path(temp).resolve()
        # Only the test shells see these two candidates. Inspect their
        # resolution without launching either copy or editing the parent PATH.
        roots = [base / name for name in ("first tools", "second tools")]
        for root in roots:
            root.mkdir()
            shutil.copyfile(exe, root / "sash-choice-test.exe")
        env = dict(os.environ, SASH_CHOICE_PY=sys.executable, SASH_CHOICE_EXE=str(exe),
                   SASH_CHOICE_RG=shutil.which("rg.exe") or "", SASH_STATE_DIR=str(base / "state"))
        env.update(PATH=os.pathsep.join([*map(str, roots), env["PATH"]]),
                   SASH_CHOICE_FIRST=str(roots[0] / "sash-choice-test.exe"))
        results = [measure(shell, legacy, base, env)
                   for shell, legacy in [(shells[0], False), (shells[1], False), (shells[1], True)]]
    print(json.dumps(dict(fixture="fixed_synthetic_commands", cases=len(CASES), results=results),
                     indent=2))


if __name__ == "__main__":
    main()
