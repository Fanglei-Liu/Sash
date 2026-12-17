"""Measure saved CLI log navigation in a synthetic working directory.

Use python -B output_pages.py PATH_TO_SASH [--check]. The default mode
measures the previous release as well. Each scenario launches one child.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


SIZE, PREVIEW, PAGE, WINDOW = 8192, 2048, 4096, 512
PREFIX, TAIL = 1024, 4608
TAIL_AT = SIZE - TAIL
SPLIT = 3072
ID = re.compile(rb"\bR[A-Za-z0-9]{24}\b")
CHILD = """
import sys
with open("counter", "ab") as counter:
    counter.write(b"x")
data = sys.stdin.buffer.read()
half = len(data) // 2
sys.stdout.buffer.write(data[:half])
sys.stderr.buffer.write(data[half:])
sys.exit(7)
"""


def check(ok, reason):
    if not ok:
        raise ValueError(reason)


def payload(name):
    start = (name + "_HEAD").encode()
    end = (name + "_ERROR_617").encode()
    body = bytearray(start.ljust(SIZE, name[-1].encode()))
    for pos, value in ((PREVIEW, b"MORE_PREVIEW"), (SPLIT, "中".encode()),
                       (TAIL_AT, b"TAIL_START"), (PAGE, b"SECOND_PAGE"), (SIZE - len(end), end)):
        body[pos:pos + len(value)] = value
    return bytes(body), start, end


def hint(name, offset):
    return f"--stream {name} --offset {offset}".encode()


def exercise(exe, base, mode):
    work = base / mode
    work.mkdir()
    state = base / ("state-" + mode)
    counter = work / "counter"
    env = dict(os.environ, SASH_STATE_DIR=str(state))
    streams = {name: payload(name) for name in ("stdout", "stderr")}
    gaps = []

    def measure(ok, label):
        if not ok:
            gaps.append(mode + "/" + label)
        return int(bool(ok))

    def invoke(*args, status=0, data=b""):
        p = subprocess.run([exe, *args], cwd=work, env=env, input=data, capture_output=True,
                           timeout=30)
        check(p.returncode == status,
              f"{mode} {args[0]} returned {p.returncode}, expected {status}: {p.stdout[:150]!r}")
        check(counter.read_bytes() == b"x", "missing child call or unintended rerun")
        return p.stdout

    options = {"full": (), "gap": ("--keep-bytes", str(PREFIX), "--tail-bytes", str(TAIL)),
               "unsaved": ("--no-store",)}[mode]
    run = invoke("run", "--stdin", *options, "--", sys.executable, "-I", "-S", "-B", "-c", CHILD,
                 data=b"".join(s[0] for s in streams.values()), status=1)
    starts = [run.index(s[1]) for s in streams.values()]
    heading = run[:min(WINDOW, min(starts))]
    keys = set(ID.findall(run))
    for name, (body, start, end) in streams.items():
        size = PREFIX if mode == "gap" else PREVIEW
        check(body[:size] in run and b"MORE_PREVIEW" not in run, "wrong preview")
        check((end in run) == (mode == "gap"), "wrong tail preview")
    if mode == "unsaved":
        check(not keys and not state.exists(), "unexpected persisted state")
        safe = measure(b"--offset" not in run and b"--raw" not in run and b"--find" not in run, "unavailable_retrieval")
        print("unsaved one_child=1 no_saved_id=1 no_retrieval_hint=" + str(safe))
        return gaps
    check(len(keys) == 1, "expected a unique saved ID")
    key = keys.pop().decode("ascii")
    measure(f"sash output {key} --find TEXT".encode() in heading, "search_hint")
    for name in streams:
        offset = PREVIEW if mode == "full" else TAIL_AT
        visible = measure(hint(name, offset) in heading, name + "_run_hint")
        print(f"{mode} {name} run_hint_before_both_previews={visible} offset={offset}")

    for name, (body, start, end) in streams.items():
        args = ("output", key, "--stream", name)
        text = invoke(*args)
        wire = invoke(*args, "--json")
        page = json.loads(wire)
        check(page["id"] == key and page["stream"] == name and page["cli_exit"] == 0,
              "wrong stream or ID")
        complete = mode == "full"
        wanted = body[:PAGE if complete else PREFIX]
        follow = PAGE if complete else TAIL_AT
        check(page["complete"] is complete and page["total"] == SIZE and page["offset"] == 0,
              "wrong initial status")
        check(page["missing_range"] == (None if complete else [PREFIX, TAIL_AT])
              and page["tail_offset"] == (None if complete else TAIL_AT)
              and page["next_offset"] == (PAGE if complete else None), "wrong gap or continuation")
        check(not page["lossy"] and page["text"].encode() == bytes.fromhex(page["hex"]) == wanted,
              "initial JSON page changed")
        check(wanted in text and end not in text and end not in wire and b"--raw" not in text,
              "unexpected text page or loss warning")
        at = text.index(start)
        tip = measure(hint(name, follow) in text[:min(at, WINDOW)], name + "_page_hint")
        offsets = {k: wire.index(f'"{k}":'.encode()) for k in
                   ("stream", "id", "complete", "offset", "next_offset",
                    "missing_range", "tail_offset", "lossy", "text", "hex")}
        order = measure(max(v for k, v in offsets.items() if k != "hex") < offsets["hex"],
                        name + "_control_before_hex")
        visible = measure(offsets["next_offset"] < WINDOW and offsets["text"] < WINDOW,
                          name + "_json_window")
        print(f"{mode} {name} page_hint={tip} json_next_at={offsets['next_offset']} "
              f"json_text_at={offsets['text']} json_hex_at={offsets['hex']} "
              f"before_hex={order} next_and_text_in_first_{WINDOW}={visible}")

        if complete:
            partial = (*args, "--offset", str(SPLIT), "--length", "1")
            bad = json.loads(invoke(*partial, "--json"))
            check(bad["lossy"] and bad["next_offset"] == SPLIT + 1
                  and invoke(*partial, "--raw") == body[SPLIT:SPLIT + 1], "lost split UTF-8 bytes")
            raw_hint = measure(b"--raw" in invoke(*partial), name + "_lossy_raw")
            print(f"full {name} split_utf8_raw_hint={raw_hint} exact_raw=1")
        else:
            rejected = json.loads(invoke(*args, "--offset", str(PREFIX), "--json", status=3))
            check(rejected.get("error") == "offset_not_retained", "read crossed gap")
            tail = (*args, "--offset", str(TAIL_AT))
            first = json.loads(invoke(*tail, "--json"))
            actual = invoke(*tail)
            follow = TAIL_AT + PAGE
            check(first["next_offset"] == follow and first["offset"] == TAIL_AT
                  and bytes.fromhex(first["hex"]) == body[TAIL_AT:follow] and end not in actual,
                  "wrong tail page")
            tip = measure(hint(name, follow) in actual[:min(WINDOW, actual.index(b"TAIL_START"))],
                          name + "_tail_hint")
            print(f"gap {name} gap_refused=1 tail_page_hint={tip} next_offset={follow}")
        final = (*args, "--offset", str(follow))
        last = json.loads(invoke(*final, "--json"))
        human = invoke(*final)
        check(last["next_offset"] is None and last["offset"] == follow
              and bytes.fromhex(last["hex"]) == body[follow:] and end in human
              and end in last["text"].encode() and last["complete"] is complete,
              "last page or end marker missing")
        measure(b"--offset" not in human, name + "_terminal_loop")
    print(f"{mode} recovered_end_markers=2/2 child_invocations={counter.stat().st_size}")
    return gaps


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--check", action="store_true")
    options = parser.parse_args()
    exe = options.exe.resolve(strict=True)
    print("exe_sha256", hashlib.sha256(exe.read_bytes()).hexdigest(), "bytes_per_stream", SIZE)
    missing = []
    with tempfile.TemporaryDirectory(prefix="pages-") as tmp:
        for mode in ("full", "gap", "unsaved"):
            missing.extend(exercise(exe, Path(tmp).resolve(strict=True), mode))
    print("missing_navigation_checks", len(missing))
    if options.check:
        check(not missing, ", ".join(missing))
