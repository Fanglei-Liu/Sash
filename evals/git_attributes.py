"""Check Git's NUL-separated filename handoff on Windows.

python -I -B evals/git_attributes.py PATH_TO_SASH NEW_RESULT.json

Use trusted executables on PATH for Git, Windows PowerShell 5.1 and PowerShell 7.
Each observation uses a new synthetic checkout, no profiles and default encodings.
The hash probe repeats the native pipe with a different receiver. No timing.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


LIST = ["ls-files", "-z", "--", "work/"]
ATTR = ["check-attr", "--cached", "--stdin", "-z", "eol"]
HASH = ["hash-object", "--stdin"]

# Serialize the observed strings after Git finishes. Neither pipe has a filter.
NATIVE = r"""
$ErrorActionPreference = 'Stop'
$g = $env:ATTR_GIT
$env:GIT_TRACE2_EVENT = $env:ATTR_TRACE
$rows = @(& $g ls-files -z -- work/ | & $g check-attr --cached --stdin -z eol)
$code = $LASTEXITCODE
$env:GIT_TRACE2_EVENT = $env:HASH_TRACE
$hash = & $g ls-files -z -- work/ | & $g hash-object --stdin
$result = [ordered]@{
    hash_exit = $LASTEXITCODE
    attr_exit = $code
    version = $PSVersionTable.PSVersion.ToString()
    output_cp = $OutputEncoding.CodePage
    console_cp = [Console]::OutputEncoding.CodePage
    lines = $rows
    object_id = $hash
}
$json = ConvertTo-Json -InputObject $result -Compress -Depth 4
[Console]::WriteLine([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($json)))
"""

SAVED = r"""
$ErrorActionPreference = 'Stop'
$g = $env:ATTR_GIT
$s = $env:ATTR_SASH
$src = & $s run --ascii-json -- $g ls-files -z -- work/
if ($LASTEXITCODE -ne 0) { throw 'Source failed' }
$id = ($src | ConvertFrom-Json).id
if ($id -cnotmatch '^R[A-Za-z0-9]{24}$') { throw 'Invalid source ID' }
$dst = & $s run --stdin-from $id --no-store --ascii-json -- $g check-attr --cached --stdin -z eol
if ($LASTEXITCODE -ne 0) { throw 'Receiver failed' }
[Console]::WriteLine($src)
[Console]::WriteLine($dst)
"""


def check(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def snapshot(root):
    return {p.relative_to(root): sha(p.read_bytes()) if p.is_file() else None
            for p in root.rglob("*")}


def trace(file, receiver, expected_exit):
    # LASTEXITCODE covers only the receiver. Check both processes by Git session ID.
    events = [json.loads(line) for line in file.read_bytes().splitlines()]
    starts = {e["sid"]: e["argv"][1:] for e in events if e["event"] == "start"}
    exits = {e["sid"]: e["code"] for e in events if e["event"] == "exit"}
    check(len(starts) == 2 and starts.keys() == exits.keys(), "missing Git process")
    check(sorted(starts.values()) == sorted([LIST, receiver]), "unexpected Git arguments")
    codes = {args[0]: exits[sid] for sid, args in starts.items()}
    check(codes[receiver[0]] == expected_exit, "receiver exit mismatch")
    return codes


def capture(record, expected):
    check(record["kind"] == "run" and record["status"] == "exited" and not record["timed_out"]
          and record["code"] == record["cli_exit"] == 0 and record["stdin_complete"]
          and record["stderr"]["complete"] and record["stderr"]["total"] == 0, "run failed")
    out = record["stdout"]
    check(out["complete"] and not out["preview_lossy"]
          and out["total"] == out["retained"] == out["preview_bytes"] == len(expected)
          and out["preview"].encode() == expected, "saved output mismatch")


def observe(root, git, cli, shell, unicode_paths, overrides):
    work, home, empty = root / "project", root / "home", root / "empty"
    for folder in (work, home, empty):
        folder.mkdir()
    keep = {"WINDIR", "SYSTEMROOT", "COMSPEC", "PATHEXT", "SYSTEMDRIVE"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    for key in ("HOME", "USERPROFILE", "TEMP", "TMP", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME"):
        env[key] = str(home)
    env.update(PATH=str(git.parent), ATTR_GIT=str(git), ATTR_SASH=str(cli),
               ATTR_TRACE=(root / "attrs.log").as_posix(), HASH_TRACE=(root / "hash.log").as_posix(),
               GIT_CONFIG_GLOBAL="NUL", GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1",
               GIT_ALLOW_PROTOCOL="", GIT_NO_LAZY_FETCH="1", GIT_OPTIONAL_LOCKS="0",
               GIT_TERMINAL_PROMPT="0", SASH_STATE_DIR=str(root / "state"),
               POWERSHELL_TELEMETRY_OPTOUT="1", POWERSHELL_UPDATECHECK="Off",
               PSModuleAnalysisCachePath=str(home / "module-cache"))

    def run(*args, data=b""):
        result = subprocess.run(args, cwd=work, env=env, input=data, capture_output=True, timeout=30)
        check(result.returncode == 0, f"{args[0].name} exit {result.returncode}")
        return result.stdout

    run(git, "init", "--quiet", "--object-format=sha1", "--template=" + str(empty))
    (work / "work").mkdir()
    rules = "*.sh text eol=lf\n*.cmd text eol=crlf\n"
    if overrides:
        rules += "work/start.sh text eol=crlf\nwork/启动.cmd text eol=lf\nwork/部署.sh text eol=crlf\n"
    (work / ".gitattributes").write_bytes(rules.encode())
    items = {"work/build file.cmd": "crlf", "work/start.sh": "crlf" if overrides else "lf"}
    if unicode_paths:
        items.update({"work/启动.cmd": "lf" if overrides else "crlf",
                      "work/部署.sh": "crlf" if overrides else "lf"})
    for name in items:
        (work / name).write_bytes(b"echo ok\n")
    run(git, "-c", "core.autocrlf=false", "add", "--", ".gitattributes", "work/")
    before = snapshot(work)
    check(Path(".git/index") in before, "missing index")
    paths = "".join(n + "\0" for n in sorted(items)).encode()
    answer = "".join(n + "\0eol\0" + items[n] + "\0" for n in sorted(items))
    expected_oid = hashlib.sha1(b"blob %d\0" % len(paths) + paths, usedforsecurity=False).hexdigest()
    check(run(git, *LIST) == paths and run(git, *ATTR, data=paths) == answer.encode()
          and run(git, *HASH, data=paths).decode().strip() == expected_oid, "invalid Git fixture")
    check(snapshot(work) == before, "fixture changed")

    ps = [shell, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]
    native = json.loads(base64.b64decode(run(*ps, NATIVE).strip(), validate=True))
    attr_codes = trace(root / "attrs.log", ATTR, native.pop("attr_exit"))
    hash_codes = trace(root / "hash.log", HASH, native.pop("hash_exit"))
    native.update(attr_codes=attr_codes, hash_codes=hash_codes,
                  hash_exact=not any(hash_codes.values()) and native["object_id"] == expected_oid,
                  answer_exact=not any(attr_codes.values()) and native["lines"] == [answer])
    check(snapshot(work) == before, "native pipeline changed the checkout")

    env["GIT_TRACE2_EVENT"] = (root / "saved.log").as_posix()
    src, dst = map(json.loads, run(*ps, SAVED).splitlines())
    capture(src, paths)
    capture(dst, answer.encode())
    codes = trace(root / "saved.log", ATTR, 0)
    source = dict(stream="stdout", bytes=len(paths), sha256=sha(paths))
    check(not any(codes.values()) and dst.get("id") is None
          and dst["stdin_source"] == dict(id=src["id"], **source), "input identity mismatch")
    check(snapshot(work) == before, "saved pipeline changed the checkout")
    return dict(unicode_paths=unicode_paths, overrides=overrides, expected=answer,
                expected_object_id=expected_oid, native=native, checkout_and_index_unchanged=True,
                saved=dict(codes=codes, source=source, answer=dst["stdout"]["preview"],
                           answer_exact=True, source_id_matches=True, stdin_complete=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if os.name != "nt" or not args.exe.is_file() or os.path.lexists(args.output):
        parser.error("Use Windows, a trusted Sash executable and a new output path")
    tools = {"sash": args.exe.resolve(strict=True), "script": Path(__file__).resolve(strict=True)}
    shells = {"powershell.exe": "5.1.", "pwsh.exe": "7."}
    for name in ("git.exe", *shells):
        location = shutil.which(name)
        check(location, "missing " + name)
        tools[name] = Path(location).resolve(strict=True)
    hashes = {k: sha(p.read_bytes()) for k, p in tools.items()}
    observations = {}
    for name, prefix in shells.items():
        rows = []
        for unicode_paths in (False, True):
            for overrides in (False, True):
                with tempfile.TemporaryDirectory(prefix="sash-attrs-") as temp:
                    row = observe(Path(temp).resolve(), tools["git.exe"], tools["sash"],
                                  tools[name], unicode_paths, overrides)
                check(row["native"]["version"].startswith(prefix), "unexpected shell version")
                rows.append(row)
        observations[name] = rows
        print(name, "native exact answers", sum(r["native"]["answer_exact"] for r in rows),
              "saved exact answers", sum(r["saved"]["answer_exact"] for r in rows))
    check(all(sha(p.read_bytes()) == hashes[k] for k, p in tools.items()), "tool changed")
    with args.output.open("x", encoding="utf8", newline="\n") as f:
        json.dump(dict(schema=1, sha256=hashes, observations=observations), f, indent=2)
        f.write("\n")


if __name__ == "__main__":
    main()
