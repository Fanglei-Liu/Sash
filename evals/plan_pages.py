"""Count CLI calls to collect original byte ranges from a saved literal search.

Run python -B evals/plan_pages.py PATH_TO_SASH NEW_REPORT.json with Python 3.9+
and Git. Only the fixture builder writes project files. No model or network.
"""
import argparse
import codecs
import hashlib
from itertools import permutations
import json
import os
from pathlib import Path
import platform
import re
import shutil
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns


OLD, NEW = "旧值", "新标识"
PAGE, RETAINED = 100, 2048
SIZES = (48, 250, 950, 2100)
ARMS = ("pages", "plan", "find_plan")
SOURCES = {
    "a.txt": ("utf-8", codecs.BOM_UTF8),
    "b.txt": ("utf-16le", codecs.BOM_UTF16_LE),
    "c.txt": ("utf-16be", codecs.BOM_UTF16_BE),
    "旧 [2].ini": ("gbk", b""),
}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fixture(count):
    """Create reference coordinates and two independent whole-file images."""
    before, after, expected = {}, {}, {}
    for i, (name, (codec, bom)) in enumerate(SOURCES.items()):
        first = f"current={NEW}\r\n"
        prefix = "站点" if codec == "gbk" else "站点🦀"
        keys = [f"{prefix} {j:04d}=" for j in range(i, count, len(SOURCES))]
        for term, image in [(OLD, before), (NEW, after)]:
            text = first + "".join(key + term + "\r\n" for key in keys) + "end"
            image[name] = bom + text.encode(codec)
        cursor = len(bom) + len(first.encode(codec))
        expected[name] = []
        for key in keys:
            start = cursor + len(key.encode(codec))
            end = start + len(OLD.encode(codec))
            expected[name].append([start, end])
            cursor = end + len("\r\n".encode(codec))
    before["untouched.txt"] = after["untouched.txt"] = b"no match\r\n"
    return before, after, expected


def check_ranges(ranges, expected, before, after):
    """Reconstruct only in memory, using original offsets and the supplied bytes."""
    require(ranges.keys() == expected.keys(), "wrong file selection")
    for name, (codec, _) in SOURCES.items():
        item = ranges[name]
        require(item["encoding"] == codec and item["before_sha256"] == sha(before[name])
                and item["ranges"] == expected[name], "wrong codec, digest or ranges")
        replacement = bytes.fromhex(item["replacement_hex"])
        require(replacement == NEW.encode(codec), "wrong replacement")
        result, cursor = bytearray(), 0
        for start, end in item["ranges"]:
            require(cursor <= start < end and before[name][start:end] == OLD.encode(codec),
                    "wrong original range")
            result.extend(before[name][cursor:start])
            result.extend(replacement)
            cursor = end
        result.extend(before[name][cursor:])
        require(result == after[name] and sha(result) == sha(after[name]), "wrong reconstructed image")
        if "after_sha256" in item:
            require(item["after_sha256"] == sha(result), "wrong plan target hash")


def environment(folder, git):
    home = folder / "home"
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if k.upper() in
           {"PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PROGRAMFILES"}}
    env["PATH"] = str(git.parent) + os.pathsep + os.environ.get("PATH", "")
    for k in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME", "TMP", "TEMP", "TMPDIR"):
        env[k] = str(home)
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1",
               GIT_OPTIONAL_LOCKS="0", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0",
               GIT_NO_LAZY_FETCH="1", SASH_STATE_DIR=str(folder / "state"))
    return env


def run(folder, exe, git, count, arm, timed):
    before, after, expected = fixture(count)
    root = folder / "repo"
    root.mkdir()
    opts = dict(cwd=root, env=environment(folder, git), stdin=subprocess.DEVNULL,
                capture_output=True, timeout=30)

    def setup(*args):
        p = subprocess.run([git, "-c", "core.autocrlf=false", *args], **opts)
        require(p.returncode == 0 and not p.stderr, "Git fixture setup failed")

    setup("init", "--quiet", "--template=")
    for name, data in before.items():
        (root / name).write_bytes(data)
    setup("add", "--", *before)
    index = (root / ".git/index").read_bytes()
    calls = []

    def cli(*args):
        argv = [exe, *args, "--ascii-json"]
        start = perf_counter_ns()
        p = subprocess.run(argv, **opts)
        elapsed = perf_counter_ns() - start
        item = dict(command=args[0], stdout_bytes=len(p.stdout))
        if timed:
            item["ns"] = elapsed
        calls.append(item)
        require(p.returncode == 0 and not p.stderr, f"{args[0]} failed")
        doc = json.loads(p.stdout.decode("ascii"))
        require(doc["cli_exit"] == 0 and doc["complete"] is True and doc["verdict"] == "observed"
                and doc["boundary"] == "git_root" and doc["counts"] == [count, len(SOURCES)],
                "wrong counts or coverage")
        return doc

    selected = min(RETAINED, count)
    flags = {"pages": [], "plan": ["--compact"], "find_plan": ["--plan"]}
    first = cli("find", OLD, "--also", NEW, "--scope", "tracked", "--encoding", "*.ini=gbk",
                "--hit-pattern", "0", "--limit", str(PAGE), *flags[arm])
    saved = first["baseline_id"] if arm == "find_plan" else first["id"]
    require(isinstance(saved, str) and re.fullmatch(r"R[A-Za-z0-9]{24}", saved), "missing baseline ID")

    def check_page(doc, number):
        require(doc["id"] == saved and doc["page"] == number and doc["hit_pattern"] == 0
                and doc["files_read"] == len(before) and not doc["issues"]
                and doc["retained"] == selected and doc["hit_capture_complete"] == (selected == count)
                and doc["has_more"] == (number * PAGE < selected)
                and len(doc["hits"]) == min(PAGE, selected - (number - 1) * PAGE),
                "unexpected page or retention")

    if arm != "find_plan":
        check_page(first, 1)
        require(first["baseline"]["index_ready"] and first["baseline"]["exact_ready"]
                and first.get("compact", False) == (arm == "plan"), "wrong search mode")
    if arm != "pages":
        plan = first if arm == "find_plan" else cli("plan", saved)
        require(plan["kind"] == "replacement_plan" and plan["baseline_id"] == saved
                and plan["index_entries"]["verdict"] == "passed" and plan["files_checked"] == len(before)
                and plan["old"] == OLD and plan["new"] == NEW and plan["planned_replacements"] == count
                and plan["protected_occurrences"] == 0 and len(plan["files"]) == len(SOURCES)
                and all("after_sha256" in f for f in plan["files"]), "wrong plan")
        ranges = {f["path"]: f for f in plan["files"]}
        recovered = sum(len(item["ranges"]) for item in ranges.values())
    else:
        hits = list(first["hits"])
        page = first
        while page["has_more"]:
            number = page["page"] + 1
            page = cli("show", saved, "--page", str(number))
            check_page(page, number)
            require(not page["stale_paths"], "unexpected stale page")
            hits.extend(page["hits"])
        coords = [(name, a, b) for name in sorted(expected) for a, b in expected[name]]
        require([(h["path"], h["byte_start"], h["byte_end"]) for h in hits] == coords[:selected],
                "unexpected retained coordinates")
        ranges = {}
        for hit in hits:
            name, codec = hit["path"], hit["encoding"]
            require(hit["pattern"] == 0 and SOURCES[name][0] == codec and hit["sha256"] == sha(before[name]),
                    "wrong hit metadata")
            # The host derives the replacement bytes for each codec. Search
            # hits carry original offsets and hashes but no target image hash.
            if name not in ranges:
                ranges[name] = dict(encoding=codec, before_sha256=hit["sha256"],
                                    ranges=[], replacement_hex=NEW.encode(codec).hex())
            ranges[name]["ranges"].append([hit["byte_start"], hit["byte_end"]])
        recovered = len(hits)

    current = {p.name: p.read_bytes() for p in root.iterdir() if p.name != ".git"}
    require(current == before and (root / ".git/index").read_bytes() == index,
            "working files or Git index changed")
    if recovered == count:
        check_ranges(ranges, expected, current, after)
    else:
        require(arm == "pages" and recovered == RETAINED < count, "missing ranges")
    expected_calls = {"plan": 2, "find_plan": 1, "pages": (selected + PAGE - 1) // PAGE}[arm]
    require(len(calls) == expected_calls, "unexpected process count")
    result = dict(recovered=recovered, reconstructed=recovered == count, calls=len(calls),
                  stdout_bytes=sum(c["stdout_bytes"] for c in calls), processes=calls)
    if timed:
        result["total_ns"] = sum(c["ns"] for c in calls)
    return result


def compare(exe, git, count):
    def once(arm, timed=False):
        with tempfile.TemporaryDirectory(prefix="sash-pages-") as folder:
            return run(Path(folder).resolve(), exe, git, count, arm, timed)

    before, after, _ = fixture(count)
    summary = dict(old_hits=count, before_sha256={n: sha(v) for n, v in before.items()},
                   after_sha256={n: sha(v) for n, v in after.items()})
    preflight = {arm: once(arm) for arm in ARMS}
    if count > RETAINED:
        return dict(**summary, coverage_only=preflight)
    rows = []
    for order in permutations(ARMS):
        rows.append(dict(order=order, **{arm: once(arm, True) for arm in order}))
    for arm in ARMS:
        summary[arm] = dict(calls=preflight[arm]["calls"],
                            median_stdout_bytes=median(r[arm]["stdout_bytes"] for r in rows),
                            median_ms=round(median(r[arm]["total_ns"] for r in rows) / 1e6, 3))
    return dict(**summary, rows=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    found = shutil.which("git")
    if not found or not args.exe.is_file() or args.output.exists():
        parser.error("need Sash with plan support, Git and a new output file")
    exe, git = args.exe.resolve(strict=True), Path(found).resolve(strict=True)

    def hashes():
        return {k: sha(p.read_bytes()) for k, p in dict(script=Path(__file__), sash=exe, git=git).items()}

    fingerprints = hashes()
    versions = {}
    for label, path in (("git", git), ("sash", exe)):
        version = subprocess.check_output([path, "--version"], timeout=20).decode("ascii").strip()
        require(re.fullmatch(label + r"(?: version)? [0-9][a-zA-Z0-9.+-]*(?: \(Apple Git-[0-9.]+\))?",
                             version), "unexpected version")
        versions[label] = version
    cases = [compare(exe, git, n) for n in SIZES]
    require(fingerprints == hashes(), "program or script changed during measurement")
    version = platform.version() if os.name == "nt" else platform.release()
    report = dict(schema=1, system=platform.system(), system_version=version,
                  python=platform.python_version(), versions=versions, sha256=fingerprints,
                  page_size=PAGE, warmups_per_arm=1, cases=cases, synthetic=True, model_sessions=0,
                  methods=dict(pages="find then show each remaining page",
                               plan="find --compact then plan ID",
                               find_plan="find --plan in one process"),
                  scope="Each arm starts in a fresh equivalent Git fixture. CLI time sums direct processes "
                  "from launch through captured output and exit. Excludes setup, JSON parsing by the driver, "
                  "external byte checks, editing and agent decisions. Pages provide cached hits, with show "
                  "checking only files on that page. Plan ID rescans scope and checks the prior index. "
                  "Find --plan checks a new baseline without comparing against an earlier search. "
                  "The over-limit case reports coverage only. No worktree edits are performed.")
    with args.output.open("x", encoding="utf8", newline="\n") as stream:
        json.dump(report, stream, indent=2)
        stream.write("\n")
    for row in cases:
        if "coverage_only" in row:
            print(row["old_hits"], "recovered", {a: row["coverage_only"][a]["recovered"] for a in ARMS})
        else:
            print(row["old_hits"], {a: row[a] for a in ARMS})


if __name__ == "__main__":
    main()
