"""Time four known line ranges on Windows. Python 3.9+ and PowerShell 7.

Run python -B evals/read_ranges.py target/release/sash.exe NEW_OUTPUT.json
Each arm returns the same requested lines. No repository or model is needed.
"""
import argparse
import codecs
import hashlib
from itertools import permutations
import json
import os
from pathlib import Path
import platform
import random
import shutil
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns


SEED = 420
REQUESTS = (("notes.txt", 7, 9), ("旧 [2].ini", 2, 5),
            ("wide.txt", 4, 4), ("notes.txt", 23, 33))
HOSTED = ("separate_shells", "one_shell", "one_shell_batch")
DIRECT = ("direct_reads", "direct_batch")


def require(ok, why):
    if not ok:
        raise ValueError(why)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fixture():
    sources = {
        "notes.txt": ("utf-8", codecs.BOM_UTF8, [f"row {i} — 正文\r\n" for i in range(1, 33)] + ["end"]),
        "旧 [2].ini": ("gbk", b"", [f"站点={i}\r\n" for i in range(1, 7)]),
        "wide.txt": ("utf-16le", codecs.BOM_UTF16_LE, [f"item {i} 🦀\n" for i in range(1, 7)]),
    }
    files = {p: bom + "".join(rows).encode(codec) for p, (codec, bom, rows) in sources.items()}
    expected = []
    for path, start, end in REQUESTS:
        codec, _, rows = sources[path]
        expected.append(dict(path=path, start=start, end=end, encoding=codec, issue=None,
                             next_line=end + 1 if end < len(rows) else None,
                             text="".join(rows[start-1:end]), sha256=sha(files[path])))
    return files, expected


def commands(exe, pwsh):
    reads = []
    batch = ["read", "--ascii-json"]
    for path, start, end in REQUESTS:
        old = ["read", "--ascii-json", path, "--start", str(start), "--lines", str(end-start+1)]
        spec = f"{path}:{start}" if start == end else f"{path}:{start}-{end}"
        if path.endswith(".ini"):
            old.extend(["--encoding", "gbk"])
            spec += ":gbk"
        reads.append(old)
        batch.extend(["--range", spec])

    # Only fixed arguments from this script enter PowerShell source. The
    # executable path is passed separately, even if it contains quotes.
    def hosted(*calls):
        script = "$ErrorActionPreference='Stop'\n"
        for argv in calls:
            script += "& $env:RANGE_SASH " + " ".join("'" + a.replace("'", "''") + "'" for a in argv)
            script += "\nif ($LASTEXITCODE -ne 0) { throw 'read failed' }\n"
        return [pwsh, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script]

    return dict(separate_shells=[hosted(args) for args in reads], one_shell=[hosted(*reads)],
                one_shell_batch=[hosted(batch)], direct_reads=[[exe, *args] for args in reads],
                direct_batch=[[exe, *batch]])


def observe(root, exe, pwsh):
    files, expected = fixture()
    work = root / "work"
    work.mkdir()
    for name, data in files.items():
        (work / name).write_bytes(data)
    keep = {"PATH", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PATHEXT", "PROGRAMFILES",
            "PROGRAMFILES(X86)", "PROGRAMW6432", "PROGRAMDATA", "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS", "TEMP", "TMP", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"}
    env = {k: v for k, v in os.environ.items() if k.upper() in keep}
    env.update(RANGE_SASH=str(exe), SASH_STATE_DIR=str(root / "state"),
               POWERSHELL_TELEMETRY_OPTOUT="1", POWERSHELL_UPDATECHECK="Off",
               PSModuleAnalysisCachePath=str(root / "cache"))
    options = dict(env=env, cwd=work, stdin=subprocess.DEVNULL, capture_output=True,
                   timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
    version = subprocess.run([pwsh, "-NoProfile", "-NonInteractive", "-Command",
                              "[Console]::WriteLine($PSVersionTable.PSVersion.ToString())"], **options)
    release = version.stdout.decode("ascii").strip()
    require(version.returncode == 0 and not version.stderr and release.startswith("7.")
            and all(n.isdecimal() for n in release.split(".")), "expected PowerShell 7")
    plan = commands(exe, pwsh)

    def measure(mode):
        start = perf_counter_ns()
        results = [subprocess.run(argv, **options) for argv in plan[mode]]
        elapsed = perf_counter_ns() - start
        items = []
        count = len(expected) if mode.endswith("_batch") else 1
        for result in results:
            require(result.returncode == 0 and not result.stderr, f"{mode} exit {result.returncode}")
            for line in result.stdout.decode("ascii").splitlines():
                doc = json.loads(line)
                require(doc["complete"] is True and doc["cli_exit"] == 0 and doc["verdict"] == "observed"
                        and len(doc["items"]) == count, f"{mode} partial read")
                items.extend(doc["items"])
        require(items == expected, f"{mode} paths, hashes, ranges or text differ")
        require({p.name: p.read_bytes() for p in work.iterdir()} == files, "changed input")
        return elapsed

    # Warm every path before timing. Each hosted arm appears twice in each
    # hosted position. Reverse the direct pair and alternate the two blocks.
    for mode in (*DIRECT, *HOSTED):
        measure(mode)
    orders = list(permutations(HOSTED))
    random.Random(SEED).shuffle(orders)
    rows = []
    for i, hosted in enumerate(orders):
        order = hosted + DIRECT if i % 2 == 0 else DIRECT[::-1] + hosted
        rows.append(dict(order=order, ns={m: measure(m) for m in order}))
    medians = {m: round(median(r["ns"][m] for r in rows)/1e6, 3) for m in plan}
    return dict(pwsh=release, seed=SEED, warmups_per_mode=1, rows=rows, median_ms=medians,
                requests=REQUESTS, files_sha256={p: sha(data) for p, data in files.items()})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    shell = shutil.which("pwsh.exe")
    if os.name != "nt" or not shell or not args.exe.is_file() or args.output.exists():
        parser.error("need Windows, PowerShell 7, a Sash executable and a new output path")
    exe, pwsh = args.exe.resolve(strict=True), Path(shell).resolve(strict=True)

    def hashes():
        return dict(executable_sha256=sha(exe.read_bytes()), pwsh_sha256=sha(pwsh.read_bytes()),
                    script_sha256=sha(Path(__file__).read_bytes()))

    ids = hashes()
    with tempfile.TemporaryDirectory(prefix="sash-ranges-") as folder:
        data = observe(Path(folder).resolve(), exe, pwsh)
    require(hashes() == ids, "measured programs changed")
    report = dict(schema=1, python=platform.python_version(), windows=platform.version(), **ids, **data,
                  scope="Warm synthetic files. Fresh processes through captured stdout and stderr. "
                        "Excludes external JSON validation, model decisions and persistent hosts.")
    with args.output.open("x", encoding="utf8", newline="\n") as stream:
        json.dump(report, stream, indent=2)
        stream.write("\n")
    print(json.dumps(data["median_ms"]))


if __name__ == "__main__":
    main()
