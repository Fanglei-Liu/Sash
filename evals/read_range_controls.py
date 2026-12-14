"""Compare prepared readers for fixed ranges on Windows. Python 3.9+.

python -I -B -S evals/read_range_controls.py PATH_TO_SASH NEW_OUTPUT.json

This is a prepared-script comparison. Every arm knows all requested ranges
and encodings. No agent, live repository, service, network or model calls.
"""
from contextlib import contextmanager
import argparse
import json
import os
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Timer
from time import perf_counter_ns

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE))
import read_ranges as reference

require, sha = reference.require, reference.sha
SEED = 421
FRESH = ("sash", "python", "pwsh")
ARMS = (*FRESH, "resident_python", "resident_mcp")
# Each entry gives a normalized result label and a .NET code page.
CODECS = {"notes.txt": ("utf-8", 65001), "旧 [2].ini": ("gbk", 936), "wide.txt": ("utf-16le", 1200)}

# This fixed helper receives no reference bytes, answers, digests or caller input.
# Only the known request list and decoder table survive between resident calls.
PYTHON = r'''
import hashlib
import json
import sys

def read():
    files = {}
    items = []
    for name, start, end in requests:
        codec = codecs[name][0]
        if name not in files:
            with open(name, "rb") as f:
                raw = f.read()
            text = raw.decode(codec).removeprefix("\ufeff")
            files[name] = (text.splitlines(keepends=True), hashlib.sha256(raw).hexdigest())
        rows, digest = files[name]
        items.append(dict(path=name, encoding=codec, start=start, end=end, issue=None,
                          next_line=end+1 if end < len(rows) else None, sha256=digest,
                          text="".join(rows[start-1:end])))
    reply = dict(schema_version=1, complete=True, verdict="observed", cli_exit=0, items=items)
    sys.stdout.buffer.write(json.dumps(reply, separators=(",", ":")).encode("ascii") + b"\n")
    sys.stdout.buffer.flush()

if len(sys.argv) == 1:
    read()
else:
    print("ready", flush=True)
    for line in sys.stdin.buffer:
        if line != b"go\n":
            raise ValueError("unknown trigger")
        read()
'''

# The script runs directly in a fresh pwsh. File names and codecs come
# exclusively from the synthetic case. No shell interpolation of file content.
POWERSHELL = r'''
$files = @{}
$hash = [Security.Cryptography.SHA256]::Create()
[Text.Encoding]::RegisterProvider([Text.CodePagesEncodingProvider]::Instance)
$items = @(foreach ($r in $requests) {
    $name,$start,$end,$codec,$cp = $r
    if (!$files.ContainsKey($name)) {
        $raw = [IO.File]::ReadAllBytes([IO.Path]::Combine($PWD.Path,$name))
        $digest = [BitConverter]::ToString($hash.ComputeHash($raw)).Replace('-','').ToLowerInvariant()
        $decoder = [Text.Encoding]::GetEncoding($cp, [Text.EncoderFallback]::ExceptionFallback,
                                                 [Text.DecoderFallback]::ExceptionFallback)
        $text = $decoder.GetString($raw)
        if ($text[0] -eq [char]0xfeff) { $text = $text.Substring(1) }
        $rows = [regex]::Split($text, '(?<=\n)')
        $count = $rows.Length
        if ($rows[-1] -eq '') { $count-- }
        $files[$name] = @{ lines=$rows; size=$count; sha=$digest }
    }
    $file = $files[$name]
    $next = if ($end -lt $file.size) { $end+1 } else { $null }
    @{ path=$name; encoding=$codec; start=$start; end=$end; next_line=$next
       text=($file.lines[($start-1)..($end-1)] -join ''); sha256=$file.sha; issue=$null }
})
$hash.Dispose()
$report = @{ schema_version=1; complete=$true; verdict='observed'; cli_exit=0; items=$items }
[Console]::WriteLine((ConvertTo-Json -InputObject $report -Depth 4 -Compress -EscapeHandling EscapeNonAscii))
'''


def prepared(folder, exe, pwsh):
    helper = folder / "probe.py"
    header = f"requests = {reference.REQUESTS!r}\ncodecs = {CODECS!r}\n"
    helper.write_bytes((header + PYTHON).encode("utf8"))
    rows = []
    for path, start, end in reference.REQUESTS:
        codec, cp = CODECS[path]
        literal = path.replace("'", "''")
        rows.append(f"@('{literal}',{start},{end},'{codec}',{cp})")
    source = "$ErrorActionPreference='Stop'\n$requests = @(" + ", ".join(rows) + ")\n" + POWERSHELL
    programs = {
        "sash": reference.commands(exe, pwsh)["direct_batch"][0],
        "python": [sys.executable, "-I", "-S", "-B", helper],
        "pwsh": [pwsh, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", source],
    }
    return programs, dict(python=sha(helper.read_bytes()), pwsh=sha(source.encode("utf8")))


def rpc(method, seq=None, params=None):
    request = dict(jsonrpc="2.0", method=method)
    if seq is not None:
        request.update(id=seq, params=params)
    return (json.dumps(request, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf8")


def result(raw, seq):
    require(raw.endswith(b"\n") and len(raw) <= 131072, "missing or oversized RPC reply")
    envelope = json.loads(raw.decode("utf8"))
    require(envelope["jsonrpc"] == "2.0" and envelope["id"] == seq and "error" not in envelope,
            "unexpected RPC response")
    return envelope["result"]


def initialize(mcp):
    body = dict(protocolVersion="2025-11-25", capabilities={},
                clientInfo=dict(name="range-controls", version="1"))
    info = result(mcp(rpc("initialize", 1, body)), 1)
    require(info["protocolVersion"] in ("2025-11-25", "2025-06-18")
            and "tools" in info["capabilities"], "MCP negotiation")
    mcp(rpc("notifications/initialized"), notification=True)
    discovery = perf_counter_ns()
    tools = result(mcp(rpc("tools/list", 2, {})), 2)["tools"]
    reads = [t for t in tools if t["name"] == "sash_read"]
    require(len(reads) == 1 and reads[0]["annotations"]["readOnlyHint"] is True
            and "ranges" in reads[0]["inputSchema"]["properties"], "missing read-only range support")
    return dict(protocol=info["protocolVersion"], discovery_ns=perf_counter_ns()-discovery)


@contextmanager
def resident(argv, common, is_mcp=False):
    # A single watchdog covers the whole session, outside individual timings.
    start = perf_counter_ns()
    with subprocess.Popen(argv, **common, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        timer = Timer(120, proc.kill)
        timer.start()
        try:
            def request(payload, notification=False):
                proc.stdin.write(payload)
                proc.stdin.flush()
                if not notification:
                    return proc.stdout.readline(131073)

            details = {}
            if is_mcp:
                details = initialize(request)
            else:
                require(proc.stdout.readline(32).strip() == b"ready", "resident startup")
            details["startup_ns"] = perf_counter_ns() - start
            yield request, details
            proc.stdin.close()
            require(proc.wait(timeout=10) == 0 and not proc.stderr.read() and not proc.stdout.read(),
                    "resident shutdown or stray output")
        finally:
            if proc.poll() is None:
                proc.kill()
            timer.cancel()
            timer.join()


def schedule():
    # A five-arm Williams design. Each arm appears twice in every position
    # and every ordered pair is adjacent exactly twice across the ten rows.
    rng = random.Random(SEED)
    names = list(ARMS)
    rng.shuffle(names)
    rows = [tuple(names[(i+k) % 5] for k in (0, 1, 4, 2, 3)) for i in range(5)]
    rows += [r[::-1] for r in rows]
    rng.shuffle(rows)
    yield from rows


def alternate(files, expected):
    # Change every file and every selected range without changing line counts.
    def replace(text):
        return text.translate(str.maketrans("0123456789", "9876543210"))
    changed = {}
    for name, raw in files.items():
        codec = CODECS[name][0]
        changed[name] = replace(raw.decode(codec)).encode(codec)
        require(changed[name] != raw, "unchanged file in control")
    items = [dict(q, text=replace(q["text"]), sha256=sha(changed[q["path"]])) for q in expected]
    require(all(a["text"] != b["text"] for a, b in zip(items, expected)), "unchanged range in control")
    return changed, items


def observe(folder, exe, pwsh):
    files, expected = reference.fixture()
    changed, edits = alternate(files, expected)
    require(set(files) == set(CODECS), "unexpected case")
    work = folder / "work"
    work.mkdir()
    keep = {"PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PROGRAMFILES",
            "PROGRAMFILES(X86)", "PROGRAMW6432", "PROGRAMDATA", "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS", "TEMP", "TMP", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    env.update(SASH_STATE_DIR=str(folder / "state"), POWERSHELL_TELEMETRY_OPTOUT="1",
               POWERSHELL_UPDATECHECK="Off", PSModuleAnalysisCachePath=str(folder / "cache"))
    common = dict(cwd=work, env=env, creationflags=subprocess.CREATE_NO_WINDOW)
    fresh = dict(common, stdin=subprocess.DEVNULL, capture_output=True, timeout=20)
    commands, helpers = prepared(folder, exe, pwsh)
    p = subprocess.run([pwsh, "-NoProfile", "-NonInteractive", "-Command",
                        "[Console]::WriteLine($PSVersionTable.PSVersion.ToString())"], **fresh)
    release = p.stdout.decode("ascii").strip()
    require(p.returncode == 0 and not p.stderr and release.startswith("7.") and
            all(x.isdecimal() for x in release.split(".")), "expected PowerShell 7")

    def write(images):
        for name, data in images.items():
            (work / name).write_bytes(data)

    args = [dict(path=name, start=start, lines=end-start+1,
                 **({"encoding": "gbk"} if CODECS[name][0] == "gbk" else {}))
            for name, start, end in reference.REQUESTS]
    params = dict(name="sash_read", arguments=dict(ranges=args))
    with resident([*commands["python"], "resident"], common) as (trigger, py_info), \
            resident([exe, "mcp", "--root", work], common, is_mcp=True) as (mcp, mcp_info):
        seq = 2

        def measure(arm, images=files, items=expected):
            nonlocal seq
            request_bytes = None
            if arm not in FRESH:
                if arm == "resident_mcp":
                    seq += 1
                    send, payload = mcp, rpc("tools/call", seq, params)
                else:
                    send, payload = trigger, b"go\n"
                request_bytes = len(payload)
                start = perf_counter_ns()
                raw = send(payload)
                ns = perf_counter_ns() - start
            else:
                start = perf_counter_ns()
                proc = subprocess.run(commands[arm], **fresh)
                ns = perf_counter_ns() - start
                require(proc.returncode == 0 and not proc.stderr, f"{arm} exit {proc.returncode}")
                raw = proc.stdout
            wanted = dict(schema_version=1, complete=True, verdict="observed", items=items)
            if arm == "resident_mcp":
                reply = result(raw, seq)
                doc = reply["structuredContent"]
                require(not reply.get("isError") and len(reply["content"]) == 1
                        and reply["content"][0]["type"] == "text"
                        and json.loads(reply["content"][0]["text"]) == doc, "MCP text differs")
            else:
                require(raw.endswith(b"\n") and len(raw) <= 65536, "missing/oversized reply")
                doc = json.loads(raw.decode("ascii"))
                wanted["cli_exit"] = 0
            require(doc == wanted
                    and doc["complete"] is True, f"{arm}: wrong content, metadata or coverage")
            require({p.name: p.read_bytes() for p in work.iterdir()} == images, f"{arm}: changed inputs")
            return dict(ns=ns, stdout_bytes=len(raw), stdin_bytes=request_bytes)

        write(files)
        for arm in ARMS:
            measure(arm)
        write(changed)
        for arm in ARMS:
            measure(arm, changed, edits)
        write(files)
        for arm in ARMS:
            measure(arm)
        rows = [dict(order=order, measurements={arm: measure(arm) for arm in order}) for order in schedule()]

    medians = {a: round(median(row["measurements"][a]["ns"] for row in rows) / 1e6, 4) for a in ARMS}
    return dict(requests=reference.REQUESTS, seed=SEED, pwsh=release, helpers_sha256=helpers,
                files_sha256={p: sha(b) for p, b in files.items()}, preflight=["original", "changed", "restored"],
                fresh_process_arms=FRESH, resident_python_startup_ns=py_info["startup_ns"],
                resident_mcp_startup_ns=mcp_info["startup_ns"],
                resident_mcp_discovery_subset_ns=mcp_info["discovery_ns"],
                mcp_protocol=mcp_info["protocol"], rows=rows, median_ms=medians)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    shell = shutil.which("pwsh.exe")
    if os.name != "nt" or not shell or not args.exe.is_file() or args.output.exists():
        parser.error("need Windows, PowerShell 7, Sash and a fresh output path")
    exe, pwsh = args.exe.resolve(strict=True), Path(shell).resolve(strict=True)
    paths = dict(script=Path(__file__), fixture=Path(reference.__file__), sash=exe,
                 pwsh=pwsh, python=Path(sys.executable))
    hashes = {k: sha(p.read_bytes()) for k, p in paths.items()}
    with TemporaryDirectory(prefix="sash-readers-") as tmp:
        data = observe(Path(tmp), exe, pwsh)
    require(hashes == {k: sha(p.read_bytes()) for k, p in paths.items()}, "program changed")
    report = dict(schema=2, windows=platform.version(), python=platform.python_version(),
                  sha256=hashes, **data, synthetic=True, eligible_as_holdout=False, model_sessions=0,
                  scope="Fresh includes process creation through exit and full capture. Resident measures "
                  "request write through receipt of one JSON line. Python receives a fixed trigger. "
                  "MCP receives full ranges and returns both text and structured content. Its cost includes "
                  "transport, parsing, checks and two serializations. This difference cannot isolate RPC cost. "
                  "Startup recorded separately. MCP startup includes initialization and discovery. Warm files. "
                  "Excludes client JSON construction and validation. Helpers only handle this trusted case.")
    with args.output.open("x", encoding="utf8", newline="\n") as f:
        json.dump(report, f, indent=2)
        f.write("\n")
    print(json.dumps(data["median_ms"]))


if __name__ == "__main__":
    main()
