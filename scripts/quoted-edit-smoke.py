"""Check a quoted JSON key through actual Windows PowerShell and pwsh pipes."""
import base64
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


OLD, NEW = r'"旧\"label"', r'"新\"label"'
TERMS = r"""@('"旧\"label"','"新\"label"')"""
FIND = "& $env:SASH_CLI find --terms-stdin --scope tracked --review --brief --ascii-json"
EDIT = "& $env:SASH_WRITER $env:SASH_ID --terms-stdin --scope tracked --expect 1 --receipt --write keys.json"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def pipeline(terms, command):
    return "\n".join([
        "& {",
        "    $OutputEncoding = [Text.UTF8Encoding]::new($true)",
        "    ConvertTo-Json -InputObject " + terms + " -Compress |",
        "        " + command,
        "}",
    ])


def writer_command(brief):
    return EDIT.replace(" --write ", " --brief --write ") if brief else EDIT


def check_examples():
    # Compare text only. The parser below sees our fixed test commands, never Markdown.
    folder = Path(__file__).resolve().parents[1] / "docs" / "releases"
    for version, brief in (("0.31.0", False), ("0.33.0", True)):
        sections = (folder / f"v{version}.md").read_text(encoding="utf-8").split("\n## 中文\n")
        require(len(sections) == 2, "expected English and Chinese release sections")
        expected = [
            pipeline(TERMS, FIND.replace("& $env:SASH_CLI", r"C:\Tools\Sash\sash.exe")),
            pipeline(TERMS, writer_command(brief).replace(
                "& $env:SASH_WRITER $env:SASH_ID", r"C:\Tools\Sash\sash-edit.exe ID")),
        ]
        for section in sections:
            blocks = re.findall(r"^```powershell\n(.*?)\n^```$", section, re.M | re.S)
            require(blocks == expected, f"{version} examples differ from tested pipelines")


def pipe(shell, mode, terms, command, options):
    # Only fixed test text goes through the parser. Pass the paths and validated ID as data.
    lines = [
        "$ErrorActionPreference = 'Stop'",
        "$ProgressPreference = 'SilentlyContinue'",
        "$PSNativeCommandUseErrorActionPreference = $false",
    ]
    if mode:
        lines += [
            "if (!$PSNativeCommandArgumentPassing) { throw 'Need pwsh with native argument modes' }",
            "$PSNativeCommandArgumentPassing = '" + mode + "'",
        ]
    lines += [pipeline(terms, command), "exit $LASTEXITCODE"]
    encoded = base64.b64encode("\n".join(lines).encode("utf-16le")).decode("ascii")
    return subprocess.run([shell, "-NoProfile", "-NonInteractive", "-EncodedCommand", encoded],
                          creationflags=subprocess.CREATE_NO_WINDOW, **options)


def check(base, sash, writer, git, shell, mode, case, *, brief=False):
    work = base / "sample checkout"
    work.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("GIT_", "SASH_"))}
    env.update(HOME=str(base), USERPROFILE=str(base), XDG_CONFIG_HOME=str(base),
               LOCALAPPDATA=str(base), APPDATA=str(base), POWERSHELL_TELEMETRY_OPTOUT="1",
               POWERSHELL_UPDATECHECK="Off",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_ATTR_NOSYSTEM="1",
               GIT_OPTIONAL_LOCKS="0", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0",
               GIT_CEILING_DIRECTORIES=str(base), SASH_STATE_DIR=str(base / "state"),
               SASH_GIT_EXE=str(git), SASH_CLI=str(sash), SASH_WRITER=str(writer))
    options = dict(cwd=work, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    subprocess.run([git, "init", "-q", "--template="], check=True, **options)
    target = work / "keys.json"
    target.write_bytes(b"{}\r\n")
    # Losing quotes and escapes would match this different file with identical counts.
    (work / "notes.txt").write_bytes('旧"label\n新"label\n'.encode())
    subprocess.run([git, "-c", "core.autocrlf=false", "add", "--", "keys.json", "notes.txt"],
                   check=True, **options)
    row = '  {' + OLD + ': "中文"},'
    source = ('[\r\n' + row + '\n  {' + NEW + ': 2}\r\n]\n').encode()
    target.write_bytes(source)
    (work / "untracked.json").write_bytes(source)

    def snapshot():
        # Include staged objects, the raw index, and the untracked copy.
        return {p.relative_to(work).as_posix(): None if p.is_dir() else p.read_bytes()
                for p in work.rglob("*")}

    before = snapshot()
    p = pipe(shell, mode, TERMS, FIND, options)
    require(snapshot() == before and p.returncode == 0 and not p.stderr, f"review failed: {p}")
    review = json.loads(p.stdout.decode("ascii"))
    require(review["cli_exit"] == 0 and review["kind"] == "brief_review" and
            review["verdict"] == "observed" and review["complete"] and not review["issues"] and
            review["boundary"] == "git_root" and review["files_read"] == 2 and
            review["baseline"]["exact_ready"] and review["baseline"]["index_ready"] and
            review["query"] == dict(query=OLD, also=[NEW], scope="tracked") and
            review["counts"] == [1, 1] and review["review"]["files"] == [
                dict(path="keys.json", encoding="utf-8", count=1, rows=[[2, [4], row]])
            ] and re.fullmatch(r"R[A-Za-z0-9]{24}", review["id"]), f"unexpected review: {review}")
    env["SASH_ID"] = review["id"]

    # Exactly one writer invocation per disposable checkout, including refusals.
    terms = TERMS
    command = writer_command(brief)
    if case == "wrong":
        terms = """@('旧"label','新"label')"""
        # The wrong pair has the same tracked counts, in a different file.
        require([sum(before[path].count(term.encode()) for path in ("keys.json", "notes.txt"))
                 for term in ('旧"label', '新"label')] == review["counts"], "wrong-pair counts differ")
    elif case == "short":
        terms = r"""@('"旧\"label"')"""
    elif case == "missing":
        command = command.replace(" --expect 1", "")
    p = pipe(shell, mode, terms, command, options)
    if case != "approved":
        require(snapshot() == before, f"{case} changed the checkout")
        if case == "wrong":
            report = json.loads(p.stdout)
            require(p.returncode == 1 and report["verdict"] == "stopped" and
                    report["reason"] == "rule_mismatch" and report["written"] == [] and
                    report["phase"] == "plan" and report["baseline_id"] == review["id"] and
                    report["partial_path"] is None and "kind" not in report, report)
        else:
            marker = b"--expect" if case == "missing" else b"expected_two_literal_terms"
            require(p.returncode == 2 and not p.stdout and marker in p.stderr, f"{case}: {p}")
        return
    require(snapshot() == {**before, "keys.json": source.replace(OLD.encode(), NEW.encode())},
            "unexpected file or index changes")
    require(p.returncode == 0 and not p.stderr, f"write failed: {p}")
    report = json.loads(p.stdout.decode("ascii"))
    if brief:
        require(re.fullmatch(r"R[A-Za-z0-9]{24}", report["id"]) and report["id"] != review["id"] and
                report == dict(schema_version=1, kind="edit_receipt", verdict="passed",
                               baseline_id=review["id"], id=report["id"], scope="tracked",
                               checked_files=2, edits=1, counts=[0, 2], index_entries="passed",
                               changed=["keys.json"], remaining=[]), report)
        return
    check = report["verification"]
    require(report["verdict"] == check["verdict"] == "passed" and report["written"] == ["keys.json"] and
            report["baseline_id"] == check["baseline_id"] == review["id"] and
            check["cli_exit"] == 0 and check["complete"] and check["counts"] == [0, 2] and
            check["index_entries"]["verdict"] == "passed" and
            check["replacement"]["verified_replacements"] == 1 and
            check["receipt"] == dict(changed=["keys.json"], remaining=[]), report)


if __name__ == "__main__":
    check_examples()
    sash, writer = (Path(p).resolve(strict=True) for p in sys.argv[1:])
    git = Path(shutil.which("git.exe")).resolve(strict=True)
    # A packaged shell can append its long AppData path to the disposable profile.
    scratch = Path(__file__).resolve().parents[1] / "target"
    for name, mode in (("powershell.exe", None), ("pwsh.exe", None),
                       ("pwsh.exe", "Legacy"), ("pwsh.exe", "Standard")):
        shell = shutil.which(name)
        require(shell, f"missing {name}")
        for case, brief in (("wrong", False), ("short", False), ("missing", False), ("approved", False),
                            ("wrong", True), ("approved", True)):
            with tempfile.TemporaryDirectory(prefix="sash-quoted-", dir=scratch if scratch.is_dir() else None) as folder:
                check(Path(folder).resolve(), sash, writer, git, shell, mode, case, brief=brief)
        print("PASS", name, mode or "default", "quoted review, four refusals, full and brief verified edits")
