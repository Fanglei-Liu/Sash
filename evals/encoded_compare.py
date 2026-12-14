"""Pair two Sash builds on saved selective edits of GBK, UTF-16 and UTF-8 files.

python -I -B evals/encoded_compare.py BASELINE CANDIDATE --output results.json
Match build profiles externally. Only the two fresh CLI calls per arm are timed.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import random
import shutil
import subprocess
import sys
import tempfile

EVALS = Path(__file__).resolve().parent
sys.path.insert(0, str(EVALS))
from paired_recheck import invoke, require
from strict_recheck import ARMS, VOLATILE, canonical, file_hash, schedule, summarize


GROUPS = ("gbk", "utf-16", "utf-8")
FILES = 8


def sample(name, codec, edited):
    """Build an independent byte and coordinate oracle from the four known rows."""
    raw = bytearray("\ufeff".encode(codec) if codec.startswith("utf-16") else b"")
    filler = "服务配置=保持目录、语言和换行不变\r\n".encode(codec)
    repeat = (1 << 20) // len(filler)
    line, hits = 1, []
    for i, label in enumerate(("保留", "既有", "中间", "末尾")):
        if i >= 2:
            raw.extend(filler * repeat)
            line += repeat
        prefix = f"{label}_{name}="
        term = "NEW" if i == 1 or (edited and i >= 2) else "OLD"
        raw.extend(prefix.encode(codec))
        start = len(raw)
        raw.extend(term.encode(codec))
        hits.append(dict(path=name, encoding=codec, pattern=int(term == "NEW"),
                         text=prefix + term, before=[], after=[], clipped=False,
                         line=line, column=len(prefix) + 1, byte_start=start, byte_end=len(raw)))
        raw.extend("\r\n".encode(codec))
        line += 1
    digest = hashlib.sha256(raw).hexdigest()
    return bytes(raw), [dict(h, sha256=digest) for h in hits]


class Fixture:
    def __init__(self, folder, git, group):
        self.folder, self.git = folder, git
        self.repo, home = folder / "repo", folder / "home"
        self.repo.mkdir(parents=True)
        home.mkdir()
        allowed = ("SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PATHEXT")
        self.env = {k: os.environ[k] for k in allowed if k in os.environ}
        search = str(Path(self.env["SYSTEMROOT"]) / "System32") if os.name == "nt" else os.defpath
        self.env.update(PATH=str(git.parent) + os.pathsep + search,
                        HOME=str(home), USERPROFILE=str(home), APPDATA=str(home),
                        LOCALAPPDATA=str(home), XDG_CONFIG_HOME=str(home), TMP=str(home),
                        TEMP=str(home), TMPDIR=str(home), GIT_CONFIG_GLOBAL=os.devnull,
                        GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0")
        self.command("init", "--quiet", "--template=")
        self.contents, self.hits = [{}, {}], [[], []]
        self.args = ["find", "OLD", "--also", "NEW", "--scope", "working", "--limit", "100"]
        if group == "gbk":
            self.args.extend(["--encoding", "*.ini=gbk"])
        for i in range(FILES):
            name = f"settings-{i}.ini"
            codec = ("utf-16le", "utf-16be")[i % 2] if group == "utf-16" else group
            self.args.extend(["--keep-line", name + ":1"])
            for edited in (0, 1):
                raw, hits = sample(name, codec, edited)
                self.contents[edited][name] = raw
                self.hits[edited].extend(hits)
        self.write(0)
        self.command("-c", "core.autocrlf=false", "add", "--", *self.contents[0])
        self.index = self.command("ls-files", "--stage", "-z")
        require(self.index.count(b"\0") == FILES, "wrong initial index")

    def command(self, *args):
        return invoke(self.repo, self.env, [self.git, *args])[1]

    def write(self, edited):
        for name, raw in self.contents[edited].items():
            (self.repo / name).write_bytes(raw)

    def measure(self, exe, arm, slot):
        env = dict(self.env, SASH_STATE_DIR=str(self.folder / f"{arm}-{slot}"))
        replies, durations = [], []
        for edited in (0, 1):
            self.write(edited)
            args = (["verify", replies[0]["id"], "--exact-replacement", "--same-index"]
                    if edited else self.args)
            elapsed, raw = invoke(self.repo, env, [exe, *args, "--json"])
            data = json.loads(raw)
            counts = [8, 24] if edited else [24, 8]
            require(data["cli_exit"] == 0 and data["boundary"] == "git_root"
                    and data["query"]["scope"] == "working" and data["keep_line_count"] == FILES
                    and data["verdict"] == ("passed" if edited else "observed")
                    and data["complete"] is True and data["issues"] == []
                    and data["files_read"] == FILES and data["counts"] == counts
                    and data["capture_complete"] is True and not data["has_more"]
                    and isinstance(data["id"], str) and data["id"], "incomplete observation")
            require(canonical(data["hits"]) == canonical(self.hits[edited]), "incorrect locations")
            if edited:
                locations = [{k: h[k] for k in ("path", "line", "column")}
                             for h in self.hits[1] if h["pattern"] == 0]
                expected = dict(changed_paths=sorted(self.contents[0]), changed_path_count=FILES,
                                changed_paths_truncated=False, protected_occurrences=FILES,
                                old_count=FILES, old_locations=locations, old_locations_truncated=False)
                require(canonical(data["edit_summary"]) == canonical(expected), "incorrect edit summary")
                r = data["replacement"]
                require(data["baseline_id"] == replies[0]["id"] and data["id"] != data["baseline_id"]
                        and r["verdict"] == data["index_entries"]["verdict"] == "passed"
                        and r["complete"] is True and r["confirmed_counts"] == counts
                        and r["checked_files"] == r["baseline_files_read"] == FILES
                        and r["original_occurrences"] == 24
                        and r["verified_replacements"] == r["planned_replacements"] == 16
                        and r["mismatch_count"] == r["unavailable_count"] == 0, "incorrect recheck")
            else:
                b = data["baseline"]
                require(b["exact_ready"] is True and b["index_ready"] is True
                        and b["planned_replacements"] == 16, "incorrect baseline")
            require(self.command("ls-files", "--stage", "-z") == self.index, "index changed")
            actual = {p.name: p.read_bytes() for p in self.repo.iterdir() if p.name != ".git"}
            require(actual == self.contents[edited], "unexpected workspace changes")
            del actual
            replies.append(data)
            durations.append(elapsed)
        evidence = canonical([{k: v for k, v in r.items() if k not in VOLATILE} for r in replies])
        return dict(find_ns=durations[0], verify_ns=durations[1], total_ns=sum(durations)), evidence


def run(args, git, folder):
    builds = {arm: getattr(args, arm).resolve(strict=True) for arm in ARMS}
    hashes = {arm: file_hash(exe) for arm, exe in builds.items()}
    fixtures = {g: Fixture(folder / g, git, g) for g in GROUPS}
    rng, rows, digests = random.Random(args.seed), [], {}
    for phase, count in (("warmup", args.warmups), ("sample", args.pairs)):
        for group, first in schedule(GROUPS, count, rng):
            row = dict(slot=len(rows) + 1, phase=phase, encoding=group, first=first)
            outputs = {}
            for arm in (ARMS if first == ARMS[0] else reversed(ARMS)):
                row[arm], outputs[arm] = fixtures[group].measure(builds[arm], arm, row["slot"])
            require(outputs["baseline"] == outputs["candidate"], "build evidence differs")
            digest = hashlib.sha256(outputs["baseline"]).hexdigest()
            require(digests.setdefault(group, digest) == digest, "unstable evidence across pairs")
            rows.append(row)
    require(all(file_hash(exe) == hashes[arm] for arm, exe in builds.items()), "build changed")
    return dict(schema=1, experiment="encoded_selective_replacement", seed=args.seed,
                os=platform.system(), os_release=platform.release(), machine=platform.machine(),
                python=platform.python_version(), build_sha256=hashes, script_sha256=file_hash(Path(__file__)),
                helpers_sha256={n: file_hash(EVALS / n) for n in ("paired_recheck.py", "strict_recheck.py")},
                pairs_per_encoding=args.pairs, warmups_per_encoding=args.warmups, files=FILES,
                normalized_outcomes_sha256=digests, excluded_top_level_keys=sorted(VOLATILE),
                timing="Warm filesystem. Fresh CLI wall ns including captured output. "
                       "Excludes edits, checks and setup. Summaries exclude warmups.",
                summary={g: dict(bytes=sum(map(len, fixtures[g].contents[0].values())),
                                 **summarize([r for r in rows if r["phase"] == "sample"
                                              and r["encoding"] == g])) for g in GROUPS}, runs=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arm in ARMS:
        parser.add_argument(arm, type=Path)
    parser.add_argument("--pairs", type=int, default=10)
    parser.add_argument("--warmups", type=int, default=2)
    parser.add_argument("--seed", type=int, default=417)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    git = shutil.which("git")
    if not git or args.pairs < 1 or args.warmups < 0 or args.output.exists():
        parser.error("need Git, positive pairs, nonnegative warmups and a fresh output path")
    with tempfile.TemporaryDirectory(prefix="sash-encoded-") as tmp:
        report = run(args, Path(git).resolve(), Path(tmp).resolve())
    with args.output.open("x", encoding="utf8", newline="\n") as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
        stream.write("\n")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError) as error:
        reason = str(error) if type(error) is ValueError else type(error).__name__
        sys.exit(f"Encoded comparison aborted: {reason}")
