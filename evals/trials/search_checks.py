"""Offline search checks. Run python -B search_checks.py PATH_TO_SASH."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def require(ok, case):
    if not ok:
        raise ValueError(case)


def exercise(exe, folder):
    git_exe = shutil.which("git")
    require(git_exe, "Git unavailable")
    repo, home = folder / "repo", folder / "home"
    repo.mkdir()
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(HOME=str(home), USERPROFILE=str(home), XDG_CONFIG_HOME=str(home),
               APPDATA=str(home), LOCALAPPDATA=str(home), SASH_STATE_DIR=str(folder / "state"),
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_ALLOW_PROTOCOL="",
               GIT_TERMINAL_PROMPT="0", GIT_NO_LAZY_FETCH="1")
    if os.name == "nt":
        env.update(HOMEDRIVE=home.drive, HOMEPATH=str(home)[len(home.drive):])

    def run(program, args, code=0):
        proc = subprocess.run([program, *args], cwd=repo, env=env, timeout=20,
                              stdin=subprocess.DEVNULL, capture_output=True)
        require(proc.returncode == code and not proc.stderr,
                f"{args[0]} expected exit {code}, saw {proc.returncode} or a diagnostic")
        return proc.stdout

    def git(*args):
        return run(git_exe, args)

    def sash(*args, code=0, complete=True):
        data = json.loads(run(exe, [*args, "--json"], code))
        verdict = "observed" if args[0] != "verify" else ["passed", "failed", "unknown"][code]
        require(data["cli_exit"] == code and data["verdict"] == verdict
                and data["boundary"] == "git_root" and data["complete"] is complete
                and data["issue_count"] == len(data["issues"]) and not data["issues_truncated"]
                and bool(data["issues"]) != complete and data["id"], f"invalid {args[0]} evidence")
        if args[0] == "verify":
            require(data["baseline_id"] == args[1] and data["observation"] == "rechecked",
                    "wrong recheck")
        return data

    def put(name, raw):
        path = repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(raw)
        return path

    checks = {}
    git("init", "--quiet", "--template=")
    git("config", "core.autocrlf", "false")
    hidden = ".jobs/.配置 [1].ini"
    raw = b"one TOKEN\r\ntwo TOKEN\r\n"
    path = put(hidden, raw)
    git("add", "--", hidden)
    put(".git/info/exclude", b"*.ini\n!new.ini\n")
    put("new.ini", b"TOKEN")
    put("ignored.ini", b"TOKEN")
    require(git("ls-files", "-z") == hidden.encode() + b"\0" and
            git("ls-files", "-z", "--others", "--exclude-standard") == b"new.ini\0",
            "unexpected Git membership")
    first = sash("find", "TOKEN", "--limit", "1")
    require(first["files_read"] == 1 and first["counts"] == [2] and first["has_more"]
            and first["hits"][0]["path"] == hidden, "tracked_dotfile")
    checks["tracked_dotfile"] = "Tracked search found both references in a nested dotfile."
    checks["unicode_path"] = "The reported path matched the UTF-8 Git record with Chinese characters."
    literal = sash("find", "TOKEN", "--path", hidden)
    require([h["path"] for h in literal["hits"]] == [hidden, hidden], "literal bracketed path")
    checks["spaces_brackets"] = "Literal path selection preserved the space and square brackets."
    work = sash("find", "TOKEN", "--scope", "working")
    require(work["files_read"] == 2 and work["counts"] == [3] and
            [h["path"] for h in work["hits"]] == [hidden, hidden, "new.ini"], "working scope")
    checks["new_file"] = "Working scope added exactly one untracked file and one hit."
    checks["ignore_rules"] = "The ignore rule excluded one file and retained its negated exception."
    none = sash("find", "ABSENT")
    require(none["files_read"] == 1 and none["counts"] == [0] and none["total"] == 0
            and none["hits"] == [], "no_matches")
    checks["no_matches"] = "A complete one-file search returned zero hits and exit 0."
    saved_path = env["PATH"]
    try:
        env["PATH"] = str(home)
        stopped = json.loads(run(exe, ["find", "TOKEN", "--json"], 3))
    finally:
        env["PATH"] = saved_path
    require(stopped["cli_exit"] == 3 and stopped["error"] == "git_not_found"
            and not {"id", "verdict", "counts", "total", "complete"}.intersection(stopped),
            "scan_not_started")
    checks["scan_not_started"] = "With Git unavailable, search returned exit 3 and no result counts."

    key = first["id"]
    page = sash("show", key, "--page", "2")
    require(not page["stale_paths"] and page["hits"][0]["text"] == "two TOKEN", "page two")
    stamp = path.stat()
    path.write_bytes(raw.replace(b"TOKEN", b"OTHER"))
    os.utime(path, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
    require((path.stat().st_mtime_ns, path.stat().st_size) == (stamp.st_mtime_ns, stamp.st_size),
            "could not restore timestamp")
    fresh = sash("verify", key)
    require(fresh["confirmed"] == 0 and fresh["delta"]["removed"] == 2, "same_size_mtime")
    after = sash("show", key, "--page", "2")
    require(after["id"] == key and after["hits"] == page["hits"]
            and after["stale_paths"] == [hidden], "saved_page_recheck")
    checks["same_size_mtime"] = "A same-length rewrite with restored mtime removed both hits."
    checks["saved_page_recheck"] = "Page two retained its original hit and marked the path stale."

    path.write_bytes(raw)
    git("mv", "--", hidden, "moved.ini")
    moved = sash("verify", key, code=1, complete=False)
    require(moved["confirmed"] == 2 and moved["hits"][0]["path"] == "moved.ini"
            and dict(path=hidden, reason="scope_shrank") in moved["issues"], "rename")
    checks["rename"] = "A staged rename exposed the lost path and both hits at the new path."
    before = sash("find", "TOKEN")
    (repo / "moved.ini").unlink()
    lost = sash("verify", before["id"], code=2, complete=False)
    require(before["counts"] == [2] and lost["confirmed"] == lost["delta"]["removed"] == 0
            and dict(path="moved.ini", reason="not_found") in lost["issues"], "deletion")
    checks["deletion"] = "Deleting a tracked file left absence unknown and credited no removals."

    codecs = {"text/a.ini": "gbk", "text/b.ini": "utf-8", "text/c.ini": "utf-16le"}
    line = "设置=旧"
    originals = {p: ("标题\r\n" + line + "\r\n").encode(c) for p, c in codecs.items()}
    for p, body in originals.items():
        put(p, body)
    git("add", "-f", "--", "text")
    found = sash("find", "旧", "--also", "新", "--path", "text",
                 "--encoding", "text/a.ini=gbk", "--encoding", "text/c.ini=utf-16le")
    require(found["counts"] == [3, 0] and [h["path"] for h in found["hits"]] == list(codecs),
            "mixed encodings")
    ready = dict(exact_ready=True, index_ready=True)
    if "keep_on_verify" in found["baseline"]:
        ready["keep_on_verify"] = True
    else:
        # Releases through 0.15.0 required all GBK exceptions up front.
        version = run(exe, ["--version"]).decode("ascii").strip().split()
        require(len(version) == 2 and version[0] == "sash"
                and tuple(map(int, version[1].split("."))) <= (0, 15, 0), "missing GBK selection")
    require(found["baseline"] == ready, "ready baseline")
    blocked = sash("find", "旧", "--also", "🙂", "--path", "text",
                   "--encoding", "text/a.ini=gbk", "--encoding", "text/c.ini=utf-16le")
    require(blocked["baseline"] == dict(exact_ready=False, index_ready=True,
                                        reason="replacement_unencodable", path="text/a.ini"),
            "GBK substitution would not round-trip")
    checks["replacement_readiness"] = (
        "Two complete searches had different substitution readiness. Only the GBK emoji "
        "projection failed. Both captured root stage entries.")
    for h in found["hits"]:
        p = h["path"]
        codec, body = codecs[p], originals[p]
        needle = "旧".encode(codec)
        start = body.index(needle)
        require((h["encoding"], h["text"], h["line"], h["column"]) == (codec, line, 2, 4)
                and (h["byte_start"], h["byte_end"]) == (start, start + len(needle))
                and h["sha256"] == hashlib.sha256(body).hexdigest(), "raw_offsets")
        put(p, body.replace(needle, "新".encode(codec)))
    checks["mixed_gbk_utf8"] = "One query found the same Chinese literal in GBK and UTF-8."
    checks["bomless_utf16le"] = "An explicit UTF-16LE rule found line 2 column 4 without a BOM."
    checks["raw_offsets"] = "All three byte ranges and file hashes matched the original bytes."
    verify = ("verify", found["id"], "--exact-replacement", "--same-index")
    if ready.get("keep_on_verify"):
        # Exercise the advertised choice. Only the original GBK row stays.
        put("text/a.ini", originals["text/a.ini"])
        chosen = sash(*verify, "--keep-line", "text/a.ini:2")
        require(chosen["counts"] == [1, 2] and chosen["replacement"]["verified_replacements"] == 2
                and chosen["index_entries"]["verdict"] == "passed"
                and chosen["edit_summary"]["protected_occurrences"] == 1, "GBK keep line")
        require(sash(*verify, "--keep-line", "text/b.ini:2", code=1)["counts"] == [1, 2],
                "wrong protected row at equal counts")
        put("text/a.ini", originals["text/a.ini"].replace("旧".encode("gbk"), "新".encode("gbk")))
    good = sash(*verify)
    changed = repo / "text/b.ini"
    changed.write_bytes(changed.read_bytes().replace(b"\r\n", b"\n", 1))
    bad = sash(*verify, code=1)
    require(good["replacement"]["verified_replacements"] == 3
            and good["counts"] == bad["counts"] == [0, 3]
            and bad["index_entries"]["verdict"] == "passed"
            and bad["replacement"]["mismatches"] in (
                [dict(path="text/b.ini", reason="unexpected_bytes")],  # older releases
                [dict(path="text/b.ini", reason="unexpected_bytes", matches_after_eol_conversion="lf_to_crlf")]),
            "crlf")
    checks["crlf"] = "Exact replacement passed, then rejected a single CRLF change at equal counts."
    put("ambiguous/x.ini", b"\xc2\xa9")
    git("add", "-f", "--", "ambiguous")
    args = ("find", "漏", "--also", "©", "--path", "ambiguous")
    gap = sash(*args, "--encoding", "*.ini=gbk", code=2, complete=False)
    require(gap["issues"] == [dict(path="ambiguous/x.ini", reason="encoding_scope_ambiguous")]
            and sash(*args, "--encoding", "**/*.ini=gbk")["counts"] == [1, 0]
            and sash(*args, "--encoding", "**/*.ini=utf-8")["counts"] == [0, 1], "ambiguous_bytes")
    checks["ambiguous_bytes"] = "C2 A9 gave different explicit decodings and a rooted-rule gap."
    flank = "界" * 200_000
    long_line = (flank + "TOKEN").encode()
    put("long.txt", long_line)
    git("add", "--", "long.txt")
    result = sash("find", "TOKEN", "--path", "long.txt")
    hit, = result["hits"]
    require(result["counts"] == [1] and hit["clipped"] is True and "TOKEN" in hit["text"]
            and hit["column"] == len(flank) + 1 and hit["byte_start"] == long_line.index(b"TOKEN")
            and long_line[hit["byte_start"]:hit["byte_end"]] == b"TOKEN", "long_line_hit")
    checks["long_line_hit"] = "A clipped 600005-byte line retained its final match at byte 600000."
    put("partial/good", b"TOKEN")
    put("partial/bad", b"TOKEN\xff")
    git("add", "--", "partial")
    partial = sash("find", "TOKEN", "--path", "partial", code=2, complete=False)
    require(partial["counts"] == [1] and partial["files_read"] == 1
            and partial["hits"][0]["path"] == "partial/good"
            and partial["issues"][0]["path"] == "partial/bad"
            and "UTF-8" in partial["issues"][0]["reason"], "partial_matches")
    checks["partial_matches"] = "Exit 2 retained one valid hit and flagged a separate decoding error."

    # The gitlink is a synthetic index entry, with no child repository or network operation.
    repo = folder / "sparse"
    repo.mkdir()
    git("init", "--quiet", "--template=")
    put("keep/a", b"TOKEN")
    put("omit/b", b"TOKEN")
    git("add", "--", "keep", "omit")
    tree = git("write-tree").strip().decode()
    git("config", "core.sparseCheckout", "true")
    put(".git/info/sparse-checkout", b"/keep/\n")
    git("read-tree", "-mu", tree)
    require(b"S omit/b\0" in git("ls-files", "-t", "-z") and not (repo / "omit/b").exists(),
            "sparse fixture")
    sparse = sash("find", "TOKEN", code=2, complete=False)
    require(sparse["counts"] == [1] and sparse["hits"][0]["path"] == "keep/a"
            and dict(path="omit/b", reason="not_found") in sparse["issues"], "sparse_checkout")
    checks["sparse_checkout"] = "The skipped tracked path prevented a complete one-hit scan."
    git("update-index", "--add", "--cacheinfo", f"160000,{'1' * len(tree)},child")
    put("child/nested", b"TOKEN")
    child = sash("find", "TOKEN", "--path", "child", code=2, complete=False)
    require(git("ls-files", "--stage", "child").startswith(b"160000 ")
            and child["files_read"] == child["total"] == 0
            and child["issues"] == [dict(path="child", reason="submodule")], "submodule")
    checks["submodule"] = ("A synthetic 160000 gitlink blocked nested hits. "
                           "No external repository was initialized or downloaded.")

    repo = folder / "outer"
    repo.mkdir()
    git("init", "--quiet", "--template=")
    put("src/visible.txt", b"clean")
    git("add", "--", "src")
    args = ("find", "TOKEN", "--scope", "working")
    initial = sash(*args, "-g", "*.txt")
    git("init", "--quiet", "--template=", "other")
    put("other/hidden.txt", b"TOKEN")
    require(git("ls-files", "-z", "--others", "--exclude-standard") == b"other/\0",
            "expected Git to collapse the nested checkout")
    gap = [dict(path="other", reason="untracked_directory")]
    observed = sash(*args, "-g", "*.txt", code=2, complete=False)
    recheck = sash("verify", initial["id"], "--expect", "absent", code=2, complete=False)
    for item in (observed, recheck):
        require(item["issues"] == gap and item["total"] == 0 and item["files_read"] == 1,
                "hidden descendant cannot prove absence")
    for selection in (("--path", "src"), ("-g", "src/**/*.txt")):
        selected = sash(*args, *selection)
        require(selected["files_read"] == 1 and selected["total"] == 0,
                "unrelated nested checkout")
        sash("verify", selected["id"], "--expect", "absent")
    checks["untracked_directory"] = (
        "An untracked nested checkout blocked a recursive suffix search and a previous "
        "absence check, while an unrelated selected path and rooted glob remained complete.")

    # A short answer must not change which files exact verification covers.
    repo = folder / "selection"
    repo.mkdir()
    git("init", "--quiet", "--template=")
    git("config", "core.autocrlf", "false")
    many = ("名称\r\n" * 2050).encode("utf8")
    other = put("a.txt", many)
    first = put("b.txt", "旧名称\r\n".encode("gbk"))
    git("add", "--", "a.txt", "b.txt")
    second = put("c.txt", "旧名称\n".encode("utf8"))
    index = git("ls-files", "--stage", "-z")
    selected = sash("find", "旧名称", "--also", "名称", "--hit-pattern", "0",
                    "--scope", "working", "--encoding", "b.txt=gbk", "--limit", "1")
    key = selected["id"]
    # Only the focused query retains complete source rows. Check the
    # advertised capability independently, including on older downloads.
    focused = ready.copy()
    if b"--keep-hit" in run(exe, ["verify", "--help"]).split():
        focused["keep_hit_on_verify"] = True
    require(selected["counts"] == [2, 2052] and selected["files_read"] == 3
            and selected["baseline"] == focused
            and selected["hit_pattern"] == 0 and selected["retained"] == 2
            and selected["hit_capture_complete"] and not selected["capture_complete"]
            and selected["has_more"] and selected["hits"][0]["path"] == "b.txt",
            "selected old locations before retention limits")
    first.write_bytes("名称\r\n".encode("gbk"))
    second.write_bytes("名称\n".encode("utf8"))
    page = sash("show", key, "--page", "2")
    require(page["hits"][0]["text"] == "旧名称" and page["stale_paths"] == ["c.txt"]
            and not page["has_more"], "selected untracked page")
    verify = ("verify", key, "--exact-replacement", "--same-index")
    if focused.get("keep_hit_on_verify"):
        first.write_bytes("旧名称\r\n".encode("gbk"))
        kept = sash(*verify, "--keep-hit", "b.txt:1:1")
        require(kept["counts"] == [1, 2052] and kept["keep_hit_count"] == 1
                and kept["replacement"]["keep_hit_source"] == "verify"
                and kept["replacement"]["verified_replacements"] == 1
                and kept["replacement"]["checked_files"] == 3
                and kept["index_entries"]["verdict"] == "passed", "selected GBK hit")
        wrong = sash(*verify, "--keep-hit", "c.txt:1:1", code=1)
        require(wrong["counts"] == kept["counts"]
                and wrong["replacement"]["verdict"] == "failed", "wrong hit at equal counts")
        first.write_bytes("名称\r\n".encode("gbk"))
    good = sash(*verify)
    other.write_bytes(many + b"\n")
    changed = sash(*verify, code=1)
    require(good["counts"] == changed["counts"] == [0, 2052]
            and good["replacement"]["verified_replacements"] == 2
            and good["replacement"]["checked_files"] == 3
            and changed["replacement"]["mismatches"] == [dict(path="a.txt", reason="unexpected_bytes")]
            and changed["index_entries"]["verdict"] == "passed"
            and index == git("ls-files", "--stage", "-z"), "selected verification scope")
    checks["selected_hit_scope"] = (
        "Kept both old locations after 2050 destinations, including an untracked page. "
        "At equal counts an unrelated line ending edit still failed exact verification.")

    # Reproduce an agent request that mixed two mutually exclusive checks.
    # Both presence conditions pass. A real staged change must not be ignored.
    put("index/data.txt", b"OLD\n")
    outside = put("index/other.txt", b"before\n")
    git("add", "--", "index")
    origin = sash("find", "OLD", "--also", "NEW", "--path", "index/data.txt")
    key = origin["id"]
    put("index/data.txt", b"NEW\n")
    outside.write_bytes(b"after\n")
    git("add", "--", "index/other.txt")
    index = git("ls-files", "--stage", "-z")
    both = ("verify", key, "--expect-all", "absent,present")
    require(sash(*both)["counts"] == [0, 1], "expected both presence conditions")
    strict = sash("verify", key, "--exact-replacement", "--same-index", code=1)
    require(strict["replacement"]["verdict"] == "passed"
            and strict["index_entries"]["verdict"] == "failed", "staged control")
    for args in [both, ("verify", key, "--pattern", "0"), ("verify", key, "--expect", "absent")]:
        invalid = json.loads(run(exe, [*args, "--same-index", "--compact"], code=3))
        require(invalid["cli_exit"] == 3 and invalid.get("error") and "verdict" not in invalid
                and "id" not in invalid, "presence check silently ignored the staged condition")
    require(git("ls-files", "--stage", "-z") == index, "stage modified during verification")
    checks["index_condition"] = (
        "Presence passed and the staged control failed. Combining any presence option "
        "with --same-index returned exit 3 without a verdict or new ID.")
    return checks


def check(exe: Path) -> dict:
    try:
        with tempfile.TemporaryDirectory(prefix="sash-search-") as temp:
            return exercise(exe.resolve(strict=True), Path(temp).resolve())
    except (OSError, subprocess.SubprocessError, KeyError, TypeError, IndexError) as exc:
        raise ValueError(f"Search fixture or response error ({type(exc).__name__})") from exc


if __name__ == "__main__":
    print(json.dumps(check(Path(sys.argv[1])), indent=2))
