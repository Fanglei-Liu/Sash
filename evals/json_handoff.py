"""Check Sash read JSON in isolated Windows PowerShell and pwsh pipelines.

Use python -B json_handoff.py PATH_TO_SASH [--ascii-json] on Windows.
The default records ordinary JSON behavior. The alternative requires every
case to match the direct UTF-8 control and the selected output to be ASCII.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


CASES = {
    "mixed": ("中文文档.txt", '中文🦀\\folder\\child "literal" café e\u0301 €\t\\u4e2d\r\n'),
    "quote": ("路径样本.txt", '中"文"🦀\\test\\\r\n'),
}
PAGES = (936, 1252, 65001)
SHELLS = ("powershell.exe", "pwsh.exe")

# Only fixed source is interpreted. The executable and fixture names are data.
SCRIPT = r"""
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$saved = [Console]::OutputEncoding
$utf8 = [Text.UTF8Encoding]::new($false, $true)
try {
    foreach ($cp in @(936,1252,65001)) {
        [Console]::OutputEncoding = [Text.Encoding]::GetEncoding($cp)
        if ([Console]::OutputEncoding.CodePage -ne $cp) { throw 'Wrong code page' }
        foreach ($fixture in @('mixed','quote')) {
            $name = [Environment]::GetEnvironmentVariable('SASH_READ_NAME_' + $fixture)
            $sha = [Environment]::GetEnvironmentVariable('SASH_READ_SHA_' + $fixture)
            $expected = [IO.File]::ReadAllText((Join-Path $PWD.Path $name), $utf8)
            $pathOk = $textOk = $hashOk = $false
            $LASTEXITCODE = -1
            try {
                $data = & $env:SASH_READ_EXE read $name $env:SASH_READ_FLAG | ConvertFrom-Json
            } catch {
                if ($_.FullyQualifiedErrorId -notlike '*ConvertFromJsonCommand*') { throw }
                [Console]::WriteLine("$($PSVersionTable.PSVersion) $cp $fixture parse_error $LASTEXITCODE - - -")
                continue
            }
            if ($LASTEXITCODE -ne 0 -or $data.cli_exit -ne 0 -or $data.complete -ne $true -or
                @($data.items).Count -ne 1) { throw 'Sash read did not complete' }
            $item = $data.items[0]
            $pathOk = [string]::Equals($name, $item.path, [StringComparison]::Ordinal)
            $textOk = [string]::Equals($expected, $item.text, [StringComparison]::Ordinal)
            $hashOk = [string]::Equals($sha, $item.sha256, [StringComparison]::Ordinal)
            $status = if ($pathOk -and $textOk -and $hashOk) { 'exact' } else { 'silent_damage' }
            [Console]::WriteLine("$($PSVersionTable.PSVersion) $cp $fixture $status $LASTEXITCODE $pathOk $textOk $hashOk")
        }
    }
} finally {
    [Console]::OutputEncoding = $saved
}
if ([Console]::OutputEncoding.CodePage -ne $saved.CodePage) { throw 'Encoding not restored' }
"""


def check(ok, message):
    if not ok:
        raise ValueError(message)


def measure(exe, root, ascii_json):
    flag = "--ascii-json" if ascii_json else "--json"
    env = dict(os.environ, SASH_READ_EXE=str(exe), SASH_READ_FLAG=flag,
               SASH_STATE_DIR=str(root / "state"))

    def run(argv):
        p = subprocess.run(argv, cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True,
                           timeout=60, creationflags=subprocess.CREATE_NO_WINDOW)
        check(p.returncode == 0 and not p.stderr,
              f"Unexpected subprocess status {p.returncode} and stderr {p.stderr[:320]!r}")
        return p.stdout

    print("exe_sha256", hashlib.sha256(exe.read_bytes()).hexdigest(), "mode", flag)
    for case, (name, content) in CASES.items():
        raw = content.encode("utf-8")
        sha = hashlib.sha256(raw).hexdigest()
        (root / name).write_bytes(raw)
        env["SASH_READ_NAME_" + case] = name
        env["SASH_READ_SHA_" + case] = sha
        control = run([exe, "read", name, "--json"])
        data = json.loads(control.decode("utf-8"))
        item, = data["items"]
        check(data["cli_exit"] == 0 and data["complete"] is True and item["issue"] is None
              and (item["path"], item["text"], item["sha256"]) == (name, content, sha),
              "Direct UTF-8 JSON control failed")
        candidate = run([exe, "read", name, flag]) if ascii_json else control
        if ascii_json:
            check(candidate.isascii() and json.loads(candidate) == data, "ASCII JSON mismatch")
        print("direct", case, "exact", "utf8_bytes", len(control), "selected_bytes", len(candidate))

    counts = dict(exact=0, silent_damage=0, parse_error=0)
    print("shell version codepage fixture status native_exit path_equal text_equal sha_equal")
    for name in SHELLS:
        shell = shutil.which(name)
        check(shell, "Missing " + name)
        output = run([shell, "-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        rows = output.decode("utf-8-sig").splitlines()
        check(rows and all(row.isascii() for row in rows), "Expected ASCII measurements")
        observed = []
        for row in rows:
            version, cp, case, status, code, path, text, digest = row.split()
            print(name, row)
            observed.append((int(cp), case))
            counts[status] += 1
            if status != "parse_error":
                check(code == "0" and digest == "True", "Unexpected CLI exit or SHA mismatch")
            if int(cp) == 65001:
                check(status == "exact", "PowerShell UTF-8 control failed")
        check(observed == [(cp, case) for cp in PAGES for case in CASES], "Incomplete matrix")
    print("total", sum(counts.values()), *(f"{k}={v}" for k, v in counts.items()))
    if ascii_json:
        check(counts["exact"] == sum(counts.values()), "Incomplete ASCII handoff")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--ascii-json", action="store_true")
    options = parser.parse_args()
    if os.name != "nt":
        parser.error("Windows required")
    with tempfile.TemporaryDirectory(prefix="json-handoff-") as tmp:
        measure(options.exe.resolve(strict=True), Path(tmp).resolve(), options.ascii_json)
