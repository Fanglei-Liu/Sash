"""Compare Git patch outcomes with exact byte and staging checks. Python 3.9+.

Run python -B evals/git_line_endings.py PATH_TO_SASH NEW_OUTPUT.json
Only the built-in patch is used, in a fresh repository per trial.
"""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import tempfile

SETTINGS = (("false", None), ("true", None), ("input", None),
            ("false", "crlf"), ("true", "lf"))
SAMPLES = (("utf-8", "\n"), ("utf-8", "\r\n"), ("utf-16-le", "\n"), ("utf-16-be", "\n"))


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def compare(actual, target, codec, mismatches):
    # Preserve the BOM, byte order and every character outside the specified EOL conversion.
    candidates = {}
    try:
        text = actual.decode(codec)
        candidates["crlf_to_lf"] = text.replace("\r\n", "\n").encode(codec)
        candidates["lf_to_crlf"] = re.sub(r"(?<!\r)\n", "\r\n", text).encode(codec)
        disk = "exact" if actual == target else "eol_only" if target in candidates.values() else "other_bytes"
    except UnicodeDecodeError:
        disk = "undecodable"
    result = dict(disk=disk)
    key = "matches_after_eol_conversion"
    for item in mismatches:
        if key in item:
            require(item["path"] == "card.txt" and actual != target
                    and candidates.get(item[key]) == target, "incorrect line-ending hint")
            result[key] = item[key]
    return result


def run(folder, exe, git, codec, newline, autocrlf, eol, controls):
    repo = folder / "repo"
    repo.mkdir()
    home = folder / "home"
    home.mkdir()
    env = {k: v for k, v in os.environ.items()
           if k.upper() in {"PATH", "SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "COMSPEC", "PATHEXT"}}
    for name in ("HOME", "USERPROFILE", "XDG_CONFIG_HOME", "APPDATA", "LOCALAPPDATA", "TMP", "TEMP", "TMPDIR"):
        env[name] = str(home)
    env.update(SASH_STATE_DIR=str(folder / "state"), GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
               GIT_ATTR_NOSYSTEM="1", GIT_ALLOW_PROTOCOL="", GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0")

    def command(argv, raw=b""):
        return subprocess.run(argv, input=raw, cwd=repo, env=env, capture_output=True, timeout=30)

    def git_call(*args, setting="false", patch=None):
        p = command([git, "-c", "core.autocrlf=" + setting, "-c", "core.fsmonitor=false",
                     "-c", "core.hooksPath=.git/disabled-hooks", "-c", "core.attributesFile=" + os.devnull,
                     "-c", "protocol.allow=never", *args], patch or b"")
        require(p.returncode == 0 or (patch and p.returncode in (1, 128)), "Git command failed")
        return p

    def cli(*args):
        p = command([exe, *args, "--compact", "--ascii-json"])
        data = json.loads(p.stdout.decode("ascii"))
        require(not p.stderr and p.returncode == data["cli_exit"], "unexpected CLI response")
        return data

    # Apply settings only after preparing identical staged and worktree bytes.
    git_call("init", "--quiet", "--template=")
    card, notes = repo / "card.txt", repo / "notes.md"
    prefix = "" if codec == "utf-8" else "\ufeff"
    text = prefix + "palette=夜空" + newline + "accent=amber"
    before, target = text.encode(codec), text.replace("amber", "indigo").encode(codec)
    card.write_bytes(before)
    notes.write_bytes(b"queued\n")
    git_call("add", "-f", "--", "card.txt", "notes.md")
    notes.write_bytes(b"queued\npending\n")
    if eol:
        info = repo / ".git/info"
        info.mkdir(exist_ok=True)
        (info / "attributes").write_bytes(f"*.txt text eol={eol}\n".encode("ascii"))

    def index():
        return git_call("ls-files", "--stage", "-z").stdout, (repo / ".git/index").read_bytes()

    initial = index()

    def unchanged(expected):
        require(set(repo.iterdir()) == {card, notes, repo / ".git"} and card.read_bytes() == expected
                and notes.read_bytes() == b"queued\npending\n" and index() == initial, "unexpected drift")

    base = cli("find", "amber", "--also", "indigo", "--path", "card.txt")
    require(base["cli_exit"] == 0 and base["id"] and base["counts"] == [1, 0]
            and base["baseline"]["exact_ready"] and base["baseline"]["index_ready"], "bad baseline")
    unchanged(before)

    def verify():
        actual = card.read_bytes()
        unchanged(actual)
        data = cli("verify", base["id"], "--exact-replacement", "--same-index")
        unchanged(actual)
        result = data["verdict"]
        require(data["baseline_id"] == base["id"] and data["index_entries"]["verdict"] == "passed"
                and result == data["replacement"]["verdict"]
                and data["cli_exit"] == {"passed": 0, "failed": 1, "unknown": 2}[result], "bad evidence")
        observed = compare(actual, target, codec, data["replacement"]["mismatches"])
        if actual == target:
            require(result == "passed" and data["replacement"]["complete"], "missed correct edit")
        else:
            require(result == "failed" or (result == "unknown" and data["issues"] and not data["complete"]),
                    "unverified byte mismatch")
        return dict(**observed, verdict=result, index="passed")

    # Two raw LF-delimited records. Preserve CR, BOM, NUL and the missing final LF.
    context, old = before.split(b"\n")
    marker = b"\n\\ No newline at end of file\n"
    patch = (b"--- a/card.txt\n+++ b/card.txt\n@@ -1,2 +1,2 @@\n "
             + context + b"\n-" + old + marker + b"+" + target.split(b"\n")[1] + marker)
    args = ("apply", "--whitespace=nowarn")
    checked = git_call(*args, "--check", "-", setting=autocrlf, patch=patch)
    unchanged(before)
    applied = None
    if not checked.returncode:
        applied = git_call(*args, "-", setting=autocrlf, patch=patch).returncode
    if applied != 0:
        unchanged(before)
    row = dict(codec=codec, line_end="lf" if newline == "\n" else "crlf", autocrlf=autocrlf,
               attribute_eol=eol, check_exit=checked.returncode, apply_exit=applied, **verify())
    if codec == "utf-8" and autocrlf == "false" and not eol:
        # Test both directions even if local Git never converts a patch.
        direction = "crlf_to_lf" if newline == "\n" else "lf_to_crlf"
        card.write_bytes(target)
        controls["exact_" + row["line_end"]] = verify()
        wrong = target.replace(b"\n", b"\r\n") if newline == "\n" else target.replace(b"\r\n", b"\n")
        card.write_bytes(wrong)
        controls[direction] = verify()
        require(controls[direction]["verdict"] == "failed"
                and controls[direction].get("matches_after_eol_conversion") == direction, "missed EOL hint")
        card.write_bytes(wrong + b"!")
        damaged = verify()
        require(damaged["verdict"] == "failed" and "matches_after_eol_conversion" not in damaged,
                "explained unrelated bytes as EOL drift")
        controls["extra_byte_" + row["line_end"]] = damaged
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    git = shutil.which("git")
    if not git or not args.exe.is_file() or args.output.exists():
        parser.error("need Git, a Sash executable and a new output path")
    exe, git = args.exe.resolve(strict=True), Path(git).resolve(strict=True)

    def digest(path):
        return hashlib.sha256(path.read_bytes()).hexdigest()

    hashes = [digest(exe), digest(git)]
    rows, controls = [], {}
    for codec, newline in SAMPLES:
        for setting, attr in SETTINGS:
            with tempfile.TemporaryDirectory(prefix="sash-eol-") as temp:
                rows.append(run(Path(temp).resolve(), exe, git, codec, newline, setting, attr, controls))
    require(hashes == [digest(exe), digest(git)], "executable changed")
    report = dict(schema=1, system=platform.system(), python=platform.python_version(),
                  script_sha256=digest(Path(__file__)),
                  executable_sha256=hashes[0], git_sha256=hashes[1], controls=controls, rows=rows,
                  scope="Fixed patch via stdin, one file per fresh repository. No timing or agent measurements.",
                  applied=sum(r["apply_exit"] == 0 for r in rows), verdicts=Counter(r["verdict"] for r in rows))
    with args.output.open("x", encoding="utf8", newline="\n") as f:
        json.dump(report, f, indent=2)
        f.write("\n")
    print(json.dumps(report["verdicts"]))


if __name__ == "__main__":
    main()
