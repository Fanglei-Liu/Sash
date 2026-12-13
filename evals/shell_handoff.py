"""Check independent native invocations from Windows PowerShell, pwsh, zsh or Bash."""

import json
import os
from pathlib import Path
import platform
import shlex
import subprocess
import sys
import tempfile


# Fixed synthetic literals only. Never interpolate user input into shell code.
CASES = {
    "plain": ["--version"],
    "space": ["--file", "folder with spaces/application.py"],
    "unicode": ["--label", "中文 café 🦀"],
    "literal-path": ["--path", "docs/[v2] O'Reilly.md"],
    "compiler": ["-Clinker-flavor=ld.lld"],
    "url-path": ["/api/v2/orders"],
    "metacharacters": ["$env:PATH", "%PATH%", "a&b|c", "*.txt"],
    "regex": [r"^(old|new)\s*=\s*(.*)$"],
    "empty": ["--value", "", "--check"],
    "json": ["--config", '{"name":"test one","active":true}'],
    "inline-code": ["-c", 'print("hello world")'],
    "trailing-slash": ["--dir", "build output\\", "--check"],
}
ECHO = ["-I", "-S", "-c", "import sys,json;print(json.dumps(sys.argv[1:]))"]


def windows():
    # One session per shell. Give each route the same array of quoted strings.
    script = [
        "$ErrorActionPreference = 'Stop'",
        "Write-Output ($PSVersionTable.PSVersion.ToString() + '/' + $PSNativeCommandArgumentPassing)",
    ]
    for args in CASES.values():
        items = ", ".join("'" + s.replace("'", "''") + "'" for s in ECHO + args)
        script.extend([
            f"$items = @({items})",
            "& $env:SASH_TEST_PYTHON @items",
            "Write-Output $LASTEXITCODE",
            "& {",
            "  $OutputEncoding = [Text.UTF8Encoding]::new($true)",
            "  ConvertTo-Json -InputObject $items -Compress | "
            "& $env:SASH_TEST_EXE run --no-store --json --args-stdin -- $env:SASH_TEST_PYTHON",
            "  Write-Output $LASTEXITCODE",
            "}",
        ])
    for shell in ("powershell.exe", "pwsh.exe"):
        yield [shell, "-NoProfile", "-NonInteractive", "-Command", "\n".join(script)]


def unix():
    mac = sys.platform == "darwin"
    shell = ["/bin/zsh", "-f"] if mac else ["/bin/bash", "--noprofile", "--norc"]
    script = ['echo "$ZSH_VERSION$BASH_VERSION"']
    for args in CASES.values():
        payload = shlex.quote(json.dumps(ECHO + args, ensure_ascii=False))
        script.extend([
            '"$SASH_TEST_PYTHON" ' + shlex.join(ECHO + args),
            'echo "$?"',
            f"""printf '%s\\n' {payload} | "$SASH_TEST_EXE" run --no-store --json """
            '--args-stdin -- "$SASH_TEST_PYTHON"',
            'echo "$?"',
        ])
    yield shell + ["-c", "\n".join(script)]


def measure(cmd, env, cwd):
    result = subprocess.run(
        cmd, capture_output=True, stdin=subprocess.DEVNULL, cwd=cwd, env=env, timeout=90,
    )
    lines = result.stdout.decode("ascii").splitlines()
    if result.returncode != 0 or len(lines) != 1 + len(CASES) * 4:
        raise ValueError(f"shell failed: {cmd[0]}, exit {result.returncode}, "
                         f"{len(lines)} output lines, stderr {result.stderr[:300]!r}")
    altered = []
    for i, (name, expected) in enumerate(CASES.items()):
        raw, status, wrapped, outer = lines[1 + i * 4:5 + i * 4]
        if status != "0" or outer != "0":
            raise ValueError(f"{name}: direct exit {status}, Sash exit {outer}")
        if json.loads(raw) != expected:
            altered.append(name)
        run = json.loads(wrapped)
        if (run["code"] != 0 or not run["stdout"]["complete"]
                or json.loads(run["stdout"]["preview"]) != expected):
            raise ValueError(f"{name}: argument pipe mismatch")
    print(f"HANDOFF {platform.system()} {cmd[0]} {lines[0]} Python {platform.python_version()} "
          f"direct={len(CASES)-len(altered)}/{len(CASES)} pipe={len(CASES)}/{len(CASES)} "
          f"changed_with_exit_0={','.join(altered) or 'none'}")


def main(exe):
    env = dict(os.environ, SASH_TEST_PYTHON=sys.executable, SASH_TEST_EXE=str(exe))
    env.pop("BASH_ENV", None)
    with tempfile.TemporaryDirectory(prefix="sash-handoff-") as folder:
        for cmd in windows() if os.name == "nt" else unix():
            measure(cmd, env, folder)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
