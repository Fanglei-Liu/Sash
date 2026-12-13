"""Specialized control for exact_control.py's private synthetic checkout only.

Inputs are static UTF-8 regular files, no aliases, unreadable paths, links
or concurrent writers. One Git inventory and one read per file per call.
"""

from hashlib import sha256
import json
import os
import subprocess
import sys


def inventory(git):
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0", GIT_NO_LAZY_FETCH="1",
               GIT_ALLOW_PROTOCOL="")
    listing = subprocess.run(
        [git, "--no-pager", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null",
         "-c", "core.untrackedCache=false", "-c", "submodule.recurse=false",
         "ls-files", "-z", "-t", "--stage", "--cached", "--others", "--exclude-standard"],
        env=env, stdin=subprocess.DEVNULL, capture_output=True, check=True,
    )
    if listing.stderr or not listing.stdout.endswith(b"\0"):
        raise ValueError("incomplete listing")
    files = set()
    index = sha256()
    for row in listing.stdout[:-1].split(b"\0"):
        if row.startswith(b"? "):
            path = row[2:]
        elif row.startswith(b"H "):
            entry = row[2:]
            fields, path = entry.split(b"\t", 1)
            mode, _, stage = fields.split()
            if mode not in (b"100644", b"100755") or stage != b"0":
                raise ValueError("unexpected index entry")
            index.update(entry + b"\0")
        else:
            raise ValueError("unexpected tag")
        name = path.decode()
        if name in files:
            raise ValueError("duplicate path")
        files.add(name)
    return sorted(files), index.hexdigest()


def run(git, action, state):
    old, new = b"OLD_FLAG", b"NEW_FLAG"
    find = action == "find"
    paths, index = inventory(git)
    digests, hits = {}, []
    counts = [0, 0]
    for path in paths:
        with open(path, "rb") as source:
            raw = source.read()
        text = raw.decode()
        counts[0] += raw.count(old)
        counts[1] += raw.count(new)
        if find and (old in raw or new in raw):
            for line, body in enumerate(text.splitlines(), 1):
                for pattern, term in enumerate(("OLD_FLAG", "NEW_FLAG")):
                    start = body.find(term)
                    while start >= 0:
                        hits.append([path, line, start + 1, pattern, body])
                        start = body.find(term, start + len(term))
            raw = raw.replace(old, new)
        digests[path] = sha256(raw).hexdigest()
    result = dict(files_read=len(paths), counts=counts)
    if find:
        with open(state, "x", encoding="utf8") as stream:
            stream.write(json.dumps([index, digests, counts[0]], separators=(",", ":")))
        return dict(result, verdict="observed", hits=sorted(hits))
    with open(state, encoding="utf8") as stream:
        previous, expected, occurrences = json.load(stream)
    same = "passed" if previous == index else "failed"
    exact = "passed" if occurrences and expected == digests else "failed"
    passed = same == exact == "passed"
    return dict(result, verdict="passed" if passed else "failed", index=same, replacement=exact)


if __name__ == "__main__":
    answer = run(*sys.argv[1:])
    sys.stdout.buffer.write(json.dumps(answer, ensure_ascii=False, separators=(",", ":")).encode() + b"\n")
    sys.exit(int(answer["verdict"] == "failed"))
