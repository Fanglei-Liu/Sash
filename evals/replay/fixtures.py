"""Make an isolated text-only fixture using two pinned Git trees. No checkout."""
import hashlib
import os
from pathlib import Path
import subprocess

from controls import _program


SASH = "9fa1bca5be98216548fb576cbd8525a0bf714b84"
PAPER = "9e151c71674b906f6970897db06f759953196fcb"

# All source terms already exist. These are rehearsal edits, not historical PRs.
CASES = {
    "sash": [
        ("sash_find", "sash_locate", "all"),
        ("sash_verify", "sash_recheck", "all"),
        ("SASH_STATE_DIR", "SASH_RESULT_HOME", "all"),
        ("--expect-all", "--conditions", "all"),
        ("--no-store", "--ephemeral", "all"),
        ("--tail-bytes", "--suffix-limit", "all"),
        ("sash_read", "sash_view_files", "miss_one"),
        ("sash_show", "sash_recall", "drop_one"),
        ("capture_complete", "all_captured", "drop_and_miss"),
        ("stale_paths", "outdated_paths", "no_new"),
    ],
    "paper": [
        ("paper-preflight mcp", "paper-preflight serve", "all"),
        ("PAPER_PREFLIGHT_CACHE", "PREFLIGHT_ARTIFACTS", "all"),
        ("paper_preflight.cli", "paper_preflight.commands", "all"),
        ("paper_preflight.config", "paper_preflight.settings", "all"),
        ("check_paper", "audit_paper", "all"),
        ("--format sarif", "--report sarif", "all"),
        ("paper-preflight check", "paper-preflight inspect", "miss_one"),
        ("PAPER_PREFLIGHT_EMAIL", "PREFLIGHT_AUTHOR_CONTACT", "drop_one"),
        ("--offline", "--local-only", "drop_and_miss"),
        ("--fail-on", "--stop-on", "no_new"),
    ],
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def run_git(root, env, *args, data=None):
    git = _program(root, "git")
    return subprocess.run(
        [git, "--no-pager", "--no-replace-objects", "-c", "core.hooksPath=/dev/null",
         "-c", "core.fsmonitor=false", "-c", "core.autocrlf=false", *args],
        cwd=root, env=env, input=data, capture_output=True, timeout=60, check=True,
    ).stdout


def isolated(folder):
    home = folder / "profile"
    home.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(HOME=str(home), USERPROFILE=str(home), XDG_CONFIG_HOME=str(home),
               APPDATA=str(home), LOCALAPPDATA=str(home), SASH_STATE_DIR=str(folder / "state"),
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_OPTIONAL_LOCKS="0",
               GIT_TERMINAL_PROMPT="0", GIT_ALLOW_PROTOCOL="", GIT_NO_LAZY_FETCH="1")
    return env


def read_tree(source, commit, env):
    require(commit in (SASH, PAPER), "unrecognized source tree")
    tree = run_git(source, env, "ls-tree", "-r", "-z", commit)
    entries, seen, exclusions = {}, set(), []
    for row in tree.rstrip(b"\0").split(b"\0"):
        metadata, raw = row.split(b"\t", 1)
        mode, kind, oid = metadata.split()
        path = raw.decode("utf8")
        require(kind == b"blob" and mode in (b"100644", b"100755"), "unexpected tree entry")
        require(not any(c in path for c in "\\:\r\n") and path.casefold() not in seen
                and all(p.casefold() not in ("", ".", "..", ".git") and p == p.rstrip(" .")
                        for p in path.split("/")), "ambiguous fixture path")
        seen.add(path.casefold())
        if path == "docs/demo/demo.gif":
            exclusions.append(path)
        else:
            entries[path] = oid
    request = b"".join(oid + b"\n" for oid in entries.values())
    raw = run_git(source, env, "cat-file", "--batch", data=request)
    pos, files = 0, {}
    for path, oid in entries.items():
        end = raw.index(b"\n", pos)
        actual, kind, size = raw[pos:end].split()
        require(actual == oid and kind == b"blob", "invalid blob")
        pos = end + 1 + int(size)
        data = raw[end + 1:pos]
        prefix = b"blob " + size + b"\0"
        require(hashlib.sha1(prefix + data).hexdigest().encode() == oid and raw[pos:pos+1] == b"\n",
                "source object mismatch")
        pos += 1
        data.decode("utf8")
        require(not data.startswith(b"\xef\xbb\xbf") and not any(
            c in data for c in (b"\x00", b"\x1b", b"\x7f")), f"unexpected binary data in {path}")
        files[path] = data
    require(pos == len(raw), "unexpected trailing bytes")
    return files, exclusions


def prepare(root, files, env):
    root.mkdir()
    run_git(root, env, "init", "--quiet", "--template=")
    for name, content in files.items():
        path = root / name
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("xb") as stream:
            stream.write(content)
    run_git(root, env, "add", "--force", "--", ".")
    indexed = run_git(root, env, "ls-files", "-z").rstrip(b"\0").decode().split("\0")
    require(sorted(indexed) == sorted(files), "unexpected index membership")


def plan(files, terms, edit):
    old, new = (term.encode("ascii") for term in terms)
    touched = sorted(name for name, content in files.items() if old in content)
    require(len(touched) >= 3 and not any(new in content for content in files.values()),
            f"invalid migration terms {terms}")
    # Prefer a dot path for the deliberately omitted reference, if one exists.
    patch = {name: files[name].replace(old, b"" if edit == "no_new" else new)
             for name in touched}
    if edit in ("miss_one", "drop_and_miss"):
        del patch[touched[0]]
    if edit in ("drop_one", "drop_and_miss"):
        patch[touched[-1]] = None
    return patch


def apply(root, patch):
    for name, data in patch.items():
        path = root / name
        if data is None:
            path.unlink()
        else:
            path.write_bytes(data)
