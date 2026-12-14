"""Check native byte pipelines and Sash retained stdout on Windows.

Run python -B evals/byte_handoff.py target/release/sash.exe NEW_OUTPUT.json
Requires Windows PowerShell 5.1 and PowerShell 7. Both run without profiles.
All payloads are synthetic. The receiver only counts and hashes its stdin.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile


CASES = {
    "ascii_no_newline": b"one record without a line terminator",
    "lf": b"one\ntwo\n\n",
    "crlf": b"one\r\ntwo\r\n",
    "mixed_endings": b"one\r\ntwo\nthree\rfour",
    "utf8": '中文 🦀 café e\u0301 "quotes" \\path\\end\n'.encode(),
    "gbk": "名称=北站\r\n".encode("gbk"),
    "utf16le": b"\xff\xfe" + "列=甲🦀\r\n".encode("utf-16-le"),
    "utf16be": b"\xfe\xff" + "列=乙🦀\n".encode("utf-16-be"),
    "nul": b"first\x00second\0\x00last",
    "binary": bytes(range(256)),
    "long": bytes(range(256)) * 33 + b"past the preview",
    "patch_like": ("diff --git a/sample.txt b/sample.txt\n--- a/sample.txt\n+++ b/sample.txt\n"
                   "@@ -1,2 +1,2 @@\n label=站点\r\n-value=old\r\n+value=new\r\n").encode(),
}

# Fixed shell source. All executable paths come from the harness. The only
# value reused from a Sash report is a validated ID passed as one argument.
SCRIPT = r"""
$ErrorActionPreference = 'Stop'
[Console]::WriteLine($PSVersionTable.PSVersion.ToString())
[Console]::WriteLine([Console]::OutputEncoding.CodePage)
[Console]::WriteLine($OutputEncoding.CodePage)
for ($i = 0; $i -lt [int]$env:HANDOFF_COUNT; $i++) {
    & $env:HANDOFF_PY -I -B -S $env:HANDOFF_SCRIPT --emit $i | & $env:HANDOFF_PY -I -B -S $env:HANDOFF_SCRIPT --receive
    if ($LASTEXITCODE -ne 0) { throw 'Pipeline receiver failed' }
    $sent = & $env:HANDOFF_SASH run --ascii-json -- $env:HANDOFF_PY -I -B -S $env:HANDOFF_SCRIPT --emit $i
    if ($LASTEXITCODE -ne 0) { throw 'Source run failed' }
    $sourceId = ($sent | ConvertFrom-Json).id
    if ($sourceId -cnotmatch '^R[A-Za-z0-9]{24}$') { throw 'Invalid source ID' }
    [Console]::WriteLine($sent)
    $result = & $env:HANDOFF_SASH run --stdin-from $sourceId --no-store --ascii-json -- $env:HANDOFF_PY -I -B -S $env:HANDOFF_SCRIPT --receive
    if ($LASTEXITCODE -ne 0) { throw 'Destination run failed' }
    [Console]::WriteLine($result)
}
"""


def check(ok, why):
    if not ok:
        raise ValueError(why)


def fingerprint(raw):
    return dict(bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest())


def receipt(data):
    check(set(data) == {"bytes", "sha256"} and type(data["bytes"]) is int and data["bytes"] >= 0
          and isinstance(data["sha256"], str) and len(data["sha256"]) == 64
          and all(ch in "0123456789abcdef" for ch in data["sha256"]), "invalid receiver digest")
    return data


def stdout(run):
    check(run["kind"] == "run" and run["status"] == "exited" and not run["timed_out"]
          and run["code"] == run["cli_exit"] == 0 and run["stdin_complete"] is True
          and run["stderr"]["complete"] and run["stderr"]["total"] == 0, "child failed")
    stream = run["stdout"]
    check(stream["complete"] is True and stream["total"] == stream["retained"], "incomplete capture")
    return stream


def observe(shell, exe, root):
    home, work = root / "profile", root / "work"
    home.mkdir(parents=True)
    work.mkdir()
    keep = {"PATH", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PATHEXT",
            "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMW6432", "PROGRAMDATA",
            "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "XDG_CONFIG_HOME"):
        env[key] = str(home)
    env.update(HANDOFF_PY=str(Path(sys.executable).resolve(strict=True)),
               HANDOFF_SCRIPT=str(Path(__file__).resolve(strict=True)), HANDOFF_SASH=str(exe),
               HANDOFF_COUNT=str(len(CASES)), SASH_STATE_DIR=str(root / "state"),
               POWERSHELL_TELEMETRY_OPTOUT="1", POWERSHELL_UPDATECHECK="Off",
               PSModuleAnalysisCachePath=str(home / "module-cache"))
    p = subprocess.run([shell, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", SCRIPT],
                       cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True,
                       timeout=120, creationflags=subprocess.CREATE_NO_WINDOW)
    check(p.returncode == 0 and not p.stderr, f"shell exit {p.returncode}, stderr bytes {len(p.stderr)}")
    lines = p.stdout.decode("ascii").splitlines()
    check(len(lines) == 3 + 3 * len(CASES), "unexpected record count")
    rows = []
    for i, (name, payload) in enumerate(CASES.items()):
        direct, sent, result = map(json.loads, lines[3 + 3*i:6 + 3*i])
        expected = fingerprint(payload)
        receipt(direct)
        source, received = stdout(sent), stdout(result)
        check(source["total"] == len(payload) and sent["id"] and result.get("id") is None,
              f"{name} capture identity")
        link = result["stdin_source"]
        check(link == dict(id=sent["id"], stream="stdout", **expected), f"{name} source mismatch")
        check(received["preview_lossy"] is False and received["preview_bytes"] == received["total"]
              == len(received["preview"].encode("ascii")), f"{name} incomplete receiver output")
        actual = receipt(json.loads(received["preview"]))
        check(actual == expected, f"{name} Sash did not preserve the payload")
        # Keep transport evidence without local run IDs or file contents.
        rows.append(dict(case=name, expected=expected, direct=direct, direct_exact=direct == expected,
                         sash=actual, sash_exact=actual == expected, stdin_complete=result["stdin_complete"],
                         source_id_matches=link["id"] == sent["id"],
                         stdin_source={k: link[k] for k in ("stream", "bytes", "sha256")}))
    summary = dict(samples=len(rows), direct_exact=sum(r["direct_exact"] for r in rows),
                   sash_exact=sum(r["sash_exact"] for r in rows))
    return dict(version=lines[0], console_output_code_page=int(lines[1]),
                output_encoding_code_page=int(lines[2]), summary=summary, rows=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if os.name != "nt" or not args.exe.is_file() or args.output.exists():
        parser.error("need Windows, a Sash executable and a new output path")
    exe = args.exe.resolve(strict=True)
    hashes = {p: hashlib.sha256(p.read_bytes()).hexdigest() for p in (exe, Path(__file__))}
    results = {}
    with tempfile.TemporaryDirectory(prefix="byte-handoff-") as temp:
        for name, prefix in (("powershell.exe", "5.1."), ("pwsh.exe", "7.")):
            shell = shutil.which(name)
            check(shell, "missing " + name)
            row = observe(shell, exe, Path(temp).resolve() / prefix.rstrip("."))
            check(row["version"].startswith(prefix), "unexpected version for " + name)
            results[name] = row
    check(all(hashlib.sha256(p.read_bytes()).hexdigest() == v for p, v in hashes.items()),
          "executable or script changed")
    report = dict(schema=1, executable_sha256=hashes[exe], script_sha256=hashes[Path(__file__)],
                  python=platform.python_version(), windows=platform.version(), shells=results,
                  method="One isolated shell per version with default encodings. Native Python pipeline "
                         "and two Sash runs use identical binary emitters and digest receivers.",
                  scope="Only these payloads and shell configurations. No patch application or timing.")
    with args.output.open("x", encoding="utf8", newline="\n") as f:
        json.dump(report, f, indent=2)
        f.write("\n")
    print(json.dumps({name: row["summary"] for name, row in results.items()}))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--emit":
        sys.stdout.buffer.write(tuple(CASES.values())[int(sys.argv[2])])
    elif sys.argv[1:] == ["--receive"]:
        sys.stdout.buffer.write((json.dumps(fingerprint(sys.stdin.buffer.read())) + "\n").encode("ascii"))
    else:
        main()
