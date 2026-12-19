"""Offline MCP stdio regression test. Run with Python 3.9+, Git and a built Sash."""

import argparse
import codecs
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from threading import Timer


PROTOCOLS = ("2025-11-25", "2025-06-18")
TOOLS = {
    "sash_find": {"query", "also", "simultaneous", "hit_pattern", "keep_lines", "regex", "scope", "paths",
                  "globs", "suffixes", "encoding", "encoding_paths", "context", "limit", "compact",
                  "review", "preview_all", "preview_keep_prefix", "preview_keep_new", "preview_keep_files"},
    "sash_show": {"id", "page"},
    "sash_verify": {"id", "expect", "expect_all", "pattern", "exact_replacement", "same_index",
                    "keep_lines", "keep_hits", "compact", "receipt"},
    "sash_read": {"paths", "start", "lines", "encoding", "ranges", "if_unchanged"},
}
FILE = "设置 [v2].txt"
TEXT = "开始\r\n🙂 OLD\r\n第二 OLD\r\n结束"
ORIGINAL = codecs.BOM_UTF8 + TEXT.encode()
UPDATED = ORIGINAL.replace(b"OLD", b"NEW")
LEGACY = "旧 OLD\r\n".encode("gbk")


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def fields(label, data, **expected):
    for key, wanted in expected.items():
        value = data[key]
        check(type(value) is type(wanted) and value == wanted,
              f"{label}.{key}: got {value!r}, expected {wanted!r}")


class Client:
    def __init__(self, process):
        self.process = process
        self.seq = 0

    def send(self, **message):
        data = json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False)
        self.process.stdin.write(data.encode() + b"\n")
        self.process.stdin.flush()

    def request(self, method, params, reject=False):
        self.seq += 1
        self.send(id=self.seq, method=method, params=params)
        line = self.process.stdout.readline(1024 * 1024)
        check(line.endswith(b"\n"), f"{method}: incomplete response, EOF or timeout")
        if method == "tools/call" and not reject:
            check(len(line) <= 128 * 1024, "unexpected tool reply over 128 KiB")
        response = json.loads(line.decode("utf-8"))
        fields(method, response, jsonrpc="2.0", id=self.seq)
        check(("result" in response) != ("error" in response), f"{method}: bad envelope")
        if reject:
            denied = "error" in response or response["result"].get("isError") is True
            check(denied, f"{params['name']}: request unexpectedly accepted")
            content = json.dumps(response, ensure_ascii=False)
            check("第二 OLD" not in content and "outside marker" not in content,
                  f"{params['name']}: response leaked data across workspaces")
            return
        check("result" in response, f"{method}: {response.get('error')}")
        return response["result"]

    def initialize(self):
        info = self.request("initialize", {
            "protocolVersion": PROTOCOLS[0],
            "clientInfo": {"name": "sash-smoke", "version": "1.0"},
            "capabilities": {},
        })
        check(info["protocolVersion"] in PROTOCOLS, "unsupported negotiated protocol")
        check(info["serverInfo"]["name"] and info["serverInfo"]["version"], "no server info")
        check("tools" in info["capabilities"], "missing tools capability")
        guidance = info["instructions"]
        check(all(word in guidance for word in (*TOOLS, "untrusted", "relative"))
              and len(guidance.encode()) <= 320, "missing or oversized tool guidance")
        self.send(method="notifications/initialized")

    def inventory(self):
        listing = self.request("tools/list", {})
        tools = listing["tools"]
        check(not listing.get("nextCursor"), "unexpected additional tools page")
        check(sorted(t["name"] for t in tools) == sorted(TOOLS), "expected four tools")
        terms = {
            "sash_find": ("also", "tracked", "working", "directory", "sash_verify", "review"),
            "sash_show": ("original", "stale_paths", "sash_read"),
            "sash_verify": ("expect_all", "exact_replacement", "keep_lines", "keep_hits", "same_index",
                            "receipt", "unknown"),
            "sash_read": ("16", "relative", "sha256", "complete", "issue", "invalid_utf8_at"),
        }
        for tool in tools:
            name = tool["name"]
            description = tool["description"]
            check(all(term in description for term in terms[name])
                  and len(description.encode()) <= 256, f"{name}: missing or oversized guidance")
            schema = tool["inputSchema"]
            fields(name, schema, type="object", additionalProperties=False)
            check(set(schema["properties"]) == TOOLS[name], f"{name}: unexpected inputs")
            for option in TOOLS[name] & {"review", "preview_all", "preview_keep_new", "receipt", "simultaneous"}:
                fields(option, schema["properties"][option], type="boolean", default=False)
            if name == "sash_verify":
                hits = schema["properties"]["keep_hits"]
                fields("keep_hits", hits, type="array", maxItems=128, default=[])
                fields("keep_hit", hits["items"], type="string")
                check(all(word in hits["description"] for word in
                          ("baseline.keep_hit_on_verify", "path:line:column", "Unicode scalar")),
                      "missing original hit selection guidance")
            if name == "sash_find":
                props = schema["properties"]
                files = props["preview_keep_files"]
                fields("preview_keep_files", files, type="array", minItems=1, maxItems=128)
                fields("preview file", files["items"], type="string")
                check("preview_keep_files" not in schema.get("required", []) and "default" not in files,
                      "preview_keep_files must be optional without an implicit selection")
                check(all(term in props["preview_keep_new"]["description"]
                          for term in ("OLD", "NEW", "preview_keep_prefix", "preview_all")),
                      "missing existing target preview guidance")
                check(all(term in props["encoding"]["description"]
                          for term in ("UTF-16 BOM", "gbk", "GLOB=ENCODING")),
                      "missing BOM, GBK or encoding rule guidance")
                check(props["limit"]["default"] == 10
                      and "1 through 100" in props["limit"]["description"], "missing page limits")
            fields(name, tool["annotations"], readOnlyHint=True, destructiveHint=False,
                   openWorldHint=False)

    def call(self, name, **arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        check(isinstance(result["content"], list), f"{name}: missing MCP content")
        data = result.get("structuredContent")
        check(isinstance(data, dict), f"{name}: missing structuredContent: {str(result)[:300]}")
        text = result["content"][0]["text"]
        check(text.startswith('{"verdict":'), "decision not visible at the start of the text")
        check(json.loads(text) == data, "text and structured content disagree")
        check("cli_exit" not in data, "MCP has no CLI process exit")
        if "hits" in data:
            for key in ("complete", "issue_count", "capture_complete", "id", "observation", "boundary"):
                check(f'"{key}":' in text[:512], f"missing early field {key}")
        if "edit_summary" in data:
            summary = text.split('"edit_summary":', 1)[1]
            first_list = min(summary.index(f'"{key}":') for key in ("changed_paths", "old_locations"))
            for key in ("changed_path_count", "old_count", "protected_occurrences",
                        "changed_paths_truncated", "old_locations_truncated"):
                check(f'"{key}":' in summary[:first_list], f"late edit summary field {key}")
        if (data.get("complete") or data.get("kind") == "index_only") and data.get("verdict") != "failed":
            check(not result.get("isError"), f"{name}: successful operation marked as error")
        return data


@contextmanager
def session(exe, root, env):
    # Deliberately launch outside the repository. The host selects the root.
    with subprocess.Popen(
        [exe, "mcp", "--root", root], cwd=root.parent, env=env,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
    ) as process:
        # Windows pipes cannot be monitored with select(). Bound the whole session.
        deadline = Timer(60, process.kill)
        deadline.daemon = True
        deadline.start()
        try:
            client = Client(process)
            client.initialize()
            yield client
            process.stdin.close()
            check(process.wait(timeout=10) == 0, "MCP did not shut down cleanly on EOF")
            check(not process.stdout.read(1), "unexpected extra output on stdout")
        finally:
            deadline.cancel()
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)


def repository(root, env, raw):
    root.mkdir()
    (root / FILE).write_bytes(raw)
    (root / "untracked.txt").write_bytes(LEGACY)
    for args in [("init", "--quiet", "--template="), ("add", "-f", "--", FILE)]:
        subprocess.run(["git", *args], cwd=root, env=env, check=True, timeout=20)


def glob_queries(exe, root, env, cli):
    src = root / "src"
    (src / "sub").mkdir(parents=True)
    (src / "a.rs").write_bytes(b"OLD\n")
    (src / "sub/b.ini").write_bytes(LEGACY)
    (src / "skip.txt").write_bytes(b"\xff")
    (root / "elsewhere.rs").write_bytes(b"OLD\n")
    globs = ["*.rs", "src/sub/*.ini", "src/*.rs"]
    rule = "src/sub/*.ini=gbk"
    first = cli(root, "find", "OLD", "--scope", "directory", "--path", "src",
                "--glob", globs[0], "-g", globs[1], "-g", globs[2], "--encoding", rule)
    with session(exe, root, env) as client:
        def find(patterns, **extra):
            return client.call("sash_find", query="OLD", scope="directory", globs=patterns, **extra)

        second = find(globs, paths=["src"], encoding=[rule])
        narrow = find(["src/?.rs"], compact=True)
        fields("MCP byte glob", narrow, files_read=1, total=1, hint_code="byte_glob")
        check("encoding_paths" in narrow["hint"], "missing literal path guidance")
        for data in (first, second):
            fields("glob union", data, complete=True, files_read=2, total=2)
            fields("saved filters", data["query"], paths=["src"], globs=globs)
            check({h["path"] for h in data["hits"]} == {"src/a.rs", "src/sub/b.ini"},
                  "glob escaped a literal path or lost a nested match")
        fields("basename", find(["*.rs"]), files_read=2, total=2)
        selected = [{"path": "src/sub/b.ini", "start": 1}, {"path": "src/a.rs", "start": 1}]
        guarded = client.call("sash_read", ranges=selected, if_unchanged=first["id"])
        fields("guarded reads", guarded, complete=True, baseline_id=first["id"])
        fields("GBK from saved rule", guarded["items"][0], encoding="gbk", text=LEGACY.decode("gbk"))
        fields("auto", guarded["items"][1], encoding="utf-8", text="OLD\n")
        fields("equivalent CLI", cli(root, "read", "--range", "src/sub/b.ini:1", "--range",
                                    "src/a.rs:1", "--if-unchanged", second["id"]),
               complete=True, items=guarded["items"], baseline_id=second["id"])
        fields("direct mixed read", client.call("sash_read", ranges=[
            dict(selected[0], encoding="gbk"), selected[1]]), complete=True, items=guarded["items"])
        alias = r"src\sub\b.ini" if os.name == "nt" else "./src/sub/b.ini"
        aliases = cli(root, "read", "--range", alias + ":1", "--range", "src/sub/b.ini:1",
                      "--if-unchanged", first["id"])
        fields("path spelling", aliases, complete=True, items=[
            dict(guarded["items"][0], path=alias), guarded["items"][0]])
        for extra in (dict(paths=[]), dict(start=1), dict(lines=1), dict(encoding="auto")):
            rejected = client.request("tools/call", {"name": "sash_read",
                                      "arguments": dict(ranges=selected, **extra)})
            fields("ambiguous ranges", rejected, isError=True)
        rejected = client.request("tools/call", {"name": "sash_read", "arguments": dict(
            ranges=[dict(selected[0], encoding="auto")], if_unchanged=first["id"])})
        fields("conflicting encoding", rejected, isError=True)
        fields("root only", find(["./*.rs"]), files_read=1, total=1)
        (src / "sub/app.env").write_bytes(b"OLD")
        (root / "other.env").write_bytes(b"OLD")
        empty_dot = find(["src/**/.env"])
        fields("exact dotfile absent", empty_dot, complete=False, files_read=0,
               hint_code="literal_dotfile")
        check("*.env" in empty_dot["hint"], "missing suffix example")
        (src / ".env").write_bytes(b"OLD")
        narrow = find(["src/**/.env"], compact=True)
        fields("exact dotfile only", narrow, complete=True, total=1, hint_code="literal_dotfile")
        wide = find(["*.env"], paths=["src"], compact=True)
        fields("suffix within path", wide, complete=True, total=2)
        check("hint_code" not in wide and {h["path"] for h in wide["hits"]} ==
              {"src/.env", "src/sub/app.env"}, "unexpected suffix expansion")
        (src / ".env").write_bytes(b"NEW")
        fields("preserve exact scope", client.call("sash_verify", id=narrow["id"], compact=True),
               verdict="passed", complete=True, total=0, hint_code="literal_dotfile")
        fields("suffix still has hit", client.call("sash_verify", id=wide["id"]),
               verdict="failed", complete=True, total=1)
        for empty in (find(["sub/*.ini"]), find(["./*.rs"], paths=["src"])):
            fields("empty intersection", empty, complete=False, total=0, files_read=0)
            check(any(i["reason"] in ("empty_scope", "no_candidates") for i in empty["issues"]),
                  "empty glob selection missed its coverage gap")
        for bad in ("../*.rs", r"src\*.rs", "/src/*.rs", "C:/src/*.rs"):
            args = {"query": "OLD", "scope": "directory", "globs": ["*.rs", bad]}
            error = client.request("tools/call", {"name": "sash_find", "arguments": args})
            fields("invalid glob", error, isError=True)
            fields("MCP", error["structuredContent"], error="invalid_glob")
            fields("CLI", cli(root, "find", "OLD", "--scope", "directory", "-g", bad, code=3),
                   error="invalid_glob")

        (src / "a.rs").write_bytes(b"NEW\n")
        partial = client.call("sash_read", if_unchanged=first["id"],
                              paths=["src/a.rs", "elsewhere.rs", "src/sub/b.ini"])
        fields("partial batch", partial, complete=False)
        fields("stale file", partial["items"][0], issue="changed_since_search", text="", sha256=None)
        fields("excluded file", partial["items"][1], issue="not_in_search", text="", sha256=None)
        fields("unchanged file", partial["items"][2], text=LEGACY.decode("gbk"), issue=None)
        (src / "sub/b.ini").write_bytes(LEGACY.replace(b"OLD", b"NEW"))
        fields("saved glob", client.call("sash_show", id=first["id"]), hits=first["hits"])
        fields("filtered recheck", cli(root, "verify", second["id"]), verdict="passed", confirmed=0)
        (src / "sub/new.rs").write_bytes(b"OLD\n")
        fields("new match", client.call("sash_verify", id=first["id"]), verdict="failed", confirmed=1)
        (src / "sub/new.rs").write_bytes(b"NEW\n")
        (src / "a.rs").rename(src / "a.txt")
        fields("lost path", client.call("sash_verify", id=first["id"]), verdict="unknown", complete=False)

        # C2 A9 is valid UTF-8 and valid GBK, with different meanings.
        both = b"\xc2\xa9"
        (root / "root.cfg").write_bytes(both)
        (src / "nested.cfg").write_bytes(both)
        options = dict(query=both.decode("gbk"), also=["NEW"], scope="directory",
                       globs=["*.cfg"], compact=True)
        gap = client.call("sash_find", **options, encoding=["*.cfg=gbk"])
        fields("implicit decoding blocked", gap, complete=False, total=1, compact=False,
               hint_code="encoding_scope_ambiguous")
        fields("nested gap", gap["issues"][0], path="src/nested.cfg", reason="encoding_scope_ambiguous")
        dotted = client.call("sash_find", **options, encoding=["./src/./*.cfg=gbk"])
        fields("normalized GBK path", dotted, total=1, complete=True)
        fields("normalized rule", dotted["query"], encoding=["src/*.cfg=gbk"])
        fields("normalized read", client.call("sash_read", paths=["src/nested.cfg"],
               if_unchanged=dotted["id"])["items"][0], encoding="gbk", text=both.decode("gbk"))
        fields("prevent false absence", client.call("sash_verify", id=dotted["id"], pattern=0),
               verdict="failed", confirmed=1)
        bad = client.request("tools/call", {"name": "sash_find",
            "arguments": dict(options, encoding=["../src/*.cfg=gbk"])})
        fields("reject parent encoding", bad, isError=True)
        fields("encoding path guidance", bad["structuredContent"], error="invalid_encoding_glob")
        bare = client.request("tools/call", {"name": "sash_find",
            "arguments": dict(options, encoding=["utf-8"])})
        fields("reject bare encoding", bare, isError=True)
        fields("missing encoding pattern", bare["structuredContent"], error="expected GLOB=ENCODING")
        hint = bare["structuredContent"]["hint"]
        check('"encoding":["**/*.csv=utf-8"]' in hint and '"encoding_paths":["src=utf-8"]' in hint
              and "--encoding" not in hint, "expected MCP encoding arrays")
        typed = dict(query=both.decode("gbk"), scope="directory", suffixes=[".cfg"])
        selected = client.call("sash_find", **typed, encoding_paths=["./src=gbk"])
        fields("literal selection", selected, complete=True, total=1, files_read=2)
        fields("saved literals", selected["query"], globs=["*.cfg"], encoding_paths=["src=gbk"])
        fields("literal read", client.call("sash_read", paths=["src/nested.cfg"],
               if_unchanged=selected["id"])["items"][0], encoding="gbk", text=both.decode("gbk"))
        fields("literal recheck", client.call("sash_verify", id=selected["id"]), verdict="failed", confirmed=1)
        missed = client.call("sash_find", **typed, encoding_paths=["SRC=gbk"])
        fields("literal case mismatch", missed, complete=False, hint_code="encoding_path_unmatched")
        fields("unknown decoder", client.call("sash_read", paths=["src/nested.cfg"],
               if_unchanged=missed["id"])["items"][0], issue="search_gap", text="")
        for extra, error in [
            (dict(globs=["*.cfg"]), "conflicting_file_filters"),
            (dict(suffixes=["*.cfg"]), "invalid_suffix"),
            (dict(encoding_paths=["src=gbk"], encoding=["*.cfg=gbk"]), "conflicting_encoding_rules"),
            (dict(encoding_paths=["src=gbk", "src/nested.cfg=gbk"]), "overlapping_encoding_paths"),
        ]:
            bad = client.request("tools/call", {"name":"sash_find", "arguments":dict(typed, **extra)})
            fields("selector error", bad, isError=True)
            fields("reason", bad["structuredContent"], error=error)
        mixed = client.call("sash_read", paths=["src/nested.cfg", "root.cfg"], if_unchanged=gap["id"])
        fields("guarded partial search", mixed, complete=False)
        fields("preserved gap", mixed["items"][0], text="", issue="search_gap", sha256=None)
        fields("unambiguous sibling", mixed["items"][1], encoding="gbk", text=both.decode("gbk"))
        explicit = client.call("sash_find", **options, encoding=["**/*.cfg=gbk"])
        fields("recursive override", explicit, complete=True, total=2)
        (root / "root.cfg").write_bytes(b"NEW")
        for base, expected in [(gap, "unknown"), (explicit, "failed")]:
            checked = client.call("sash_verify", id=base["id"], exact_replacement=True)
            fields("encoding recheck", checked, verdict=expected)

        # A first-pass hash in a verification record cannot resolve a lost BOM.
        wide = root / "wide.txt"
        wide.write_bytes(codecs.BOM_UTF16_LE + "OLD".encode("utf-16le"))
        before = cli(root, "find", "OLD", "--scope", "directory", "--path", "wide.txt")
        wide.write_bytes(b"NEW")
        unknown = cli(root, "verify", before["id"], "--expect", "absent", code=2)
        fields("encoding lost", unknown["issues"][0], reason="encoding_changed")
        for source, issue in [(before, "changed_since_search"), (unknown, "search_gap")]:
            denied = cli(root, "read", "--range", "wide.txt:1", "--if-unchanged", source["id"], code=2)
            fields("no ambiguous bytes", denied["items"][0], text="", issue=issue, sha256=None)


def boundaries(exe, base, env):
    def git(root, *args):
        return subprocess.check_output(["git", *args], cwd=root, env=env, timeout=20).decode().strip()

    def cli(root, *args, code=0):
        proc = subprocess.run([exe, *args, "--json"], cwd=root, env=env,
                              capture_output=True, timeout=30)
        check(proc.returncode == code, f"{args[0]}: unexpected exit {proc.returncode}")
        return json.loads(proc.stdout)

    def index_only(client, baseline, verdict, reason=None, **options):
        state = Path(env["SASH_STATE_DIR"])
        saved = set(state.rglob("*"))
        data = client.call("sash_verify", id=baseline["id"], same_index=True, **options)
        fields("index only", data, kind="index_only", worktree_checked=False,
               baseline_id=baseline["id"], verdict=verdict)
        fields("staged entries", data["index_entries"], verdict=verdict, reason=reason)
        check(set(state.rglob("*")) == saved, "index-only check saved a result")
        absent = {"id", "hits", "counts", "complete", "edit_summary", "replacement",
                  "query", "total", "files_read", "issues", "checks", "delta"}
        check(absent.isdisjoint(data), "index-only check reported a worktree result")
        check(not data.get("compact"), "index-only check claimed compacted hits")
        text = json.dumps(data).lower()
        check(all(marker not in text for marker in
                  (parent.name, "outside.txt", "parent marker", "inside.txt")),
              "index-only check leaked workspace paths or contents")

    parent, plain = base / "parent-repo", base / "plain"
    child = parent / "src"
    child.mkdir(parents=True)
    (parent / "outside.txt").write_bytes(b"parent marker OLD\n")
    (child / "inside.txt").write_bytes(b"NEW\n")
    git(parent, "init", "--quiet", "--template=")
    git(parent, "add", "-f", "--", "outside.txt", "src/inside.txt")
    with session(exe, parent, env) as client:
        for found in (cli(parent, "find", "OLD"), client.call("sash_find", query="OLD")):
            fields("root", found, boundary="git_root", complete=True, files_read=2, total=1)
            fields("outer hit", found["hits"][0], path="outside.txt", text="parent marker OLD")

    # A local commit object suffices for CLI history. No branch or ref is updated.
    oid = git(parent, "-c", "user.name=Sash Fixture", "-c", "user.email=fixture@example.invalid",
              "commit-tree", git(parent, "write-tree"), "-m", "Boundary fixture")
    pinned = cli(parent, "find", "OLD", "--commit", oid)
    for data in (pinned, cli(parent, "show", pinned["id"]),
                 cli(parent, "verify", pinned["id"], "--expect", "present")):
        fields("fixed", data, boundary="fixed_commit", complete=True, total=1)
    filtered = cli(parent, "find", "OLD", "--commit", oid, "-g", "./*.txt")
    fields("filtered commit", filtered, boundary="fixed_commit", files_read=1, total=1)
    fields("fixed recheck", cli(parent, "verify", filtered["id"], "--expect", "present"),
           files_read=1, confirmed=1)
    focused = cli(parent, "find", "OLD", "--also", "NEW", "--hit-pattern", "1",
                  "--commit", oid, "-g", "*.txt")
    fields("focused revision", focused, boundary="fixed_commit", counts=[1, 1],
           hit_pattern=1, capture_complete=False, hit_capture_complete=True, retained=1)
    fields("selected revision row", focused["hits"][0], path="src/inside.txt", pattern=1)
    for invalid in (["--range", "src/inside.txt:3-1"],
                    ["--range", "src/inside.txt:1", "other.txt"],
                    ["--range", "src/inside.txt:1", "--start", "1"],
                    ["--range", "src/inside.txt:1:gbk", "--if-unchanged", focused["id"]]):
        check("error" in cli(parent, "read", *invalid, code=3), "invalid range returned contents")
    literal_commit = cli(parent, "find", "OLD", "--also", "NEW", "--hit-pattern", "1",
                         "--commit", oid, "--suffix", ".txt", "--encoding-path", "src=utf-8")
    fields("literal fixed revision", literal_commit, boundary="fixed_commit", counts=[1, 1])
    for baseline in (pinned, filtered, focused, literal_commit):
        fields("no commit ranges", cli(parent, "read", "--range", "src/inside.txt:1",
                                       "--if-unchanged", baseline["id"], code=3),
               error="if_unchanged_requires_working_tree")
    with session(exe, parent, env) as client:
        fields("tracked subtree", client.call("sash_find", query="OLD", globs=["src/*.txt"]),
               boundary="git_root", files_read=1, complete=True, total=0)
        for record in (filtered, focused, literal_commit):
            for name in ("sash_show", "sash_verify"):
                error = client.request("tools/call", {"name": name, "arguments": {"id": record["id"]}})
                fields(name, error, isError=True)
                fields(name, error["structuredContent"], error="commit_history_requires_cli")
        error = client.request("tools/call", {"name": "sash_verify", "arguments": {
            "id": literal_commit["id"], "receipt": True,
        }})
        fields("historical receipt", error, isError=True)
        fields("historical receipt", error["structuredContent"], error="commit_history_requires_cli")
        selected = client.call("sash_find", query="OLD", also=["NEW"], hit_pattern=1, compact=True)
        fields("selected working rows", selected, counts=[1, 1], total=2, complete=True,
               retained=1, hit_pattern=1, hit_capture_complete=True, capture_complete=False)
        fields("selected first hit", selected["hits"][0], pattern=1, path="src/inside.txt")
        page = client.call("sash_show", id=selected["id"])
        fields("selected original", page, hit_pattern=1, counts=[1, 1], has_more=False)
        fields("selected counts", client.call("sash_verify", id=selected["id"],
                                             expect_all=["present", "present"]),
               verdict="passed", hit_pattern=1, retained=1)
        invalid = client.request("tools/call", {"name": "sash_find", "arguments": {
            "query": "OLD", "hit_pattern": 1,
        }})
        fields("invalid selection", invalid, isError=True)
        fields("invalid pattern", invalid["structuredContent"], error="invalid_pattern_index")

        pair = client.call("sash_find", query="NEW", also=["DONE"], globs=["src/*.txt"])
        fields("ready before editing", pair["baseline"], exact_ready=True, index_ready=True)
        for extra in (dict(expect="absent"), dict(expect_all=["absent", "present"]), dict(pattern=0)):
            error = client.request("tools/call", {"name": "sash_verify", "arguments": {
                "id": pair["id"], "same_index": True, **extra,
            }})
            fields("index with presence check", error, isError=True)
            fields("conflict", error["structuredContent"], error="conflicting_expectations")
            check("edit_summary" not in error["structuredContent"], "invalid options reported edits")
        # Neither unreadable worktree text nor a gap in the saved search affects the index.
        (child / "inside.txt").write_bytes(b"\xff\x80\x80\n")
        gap = client.call("sash_find", query="NEW", globs=["src/*.txt"])
        fields("unreadable worktree", gap, complete=False)
        index_only(client, gap, "passed")
        index_only(client, pair, "passed", compact=True)
        options = dict(id=pair["id"], exact_replacement=True, same_index=True, compact=True)
        (child / "inside.txt").write_bytes(b"DONE\n")
        clean = client.call("sash_verify", **options)
        fields("unchanged index", clean, verdict="passed", compact=True)
        fields("entries", clean["index_entries"], verdict="passed")
        fields("selected files", clean["edit_summary"], changed_path_count=1,
               changed_paths=["src/inside.txt"], changed_paths_truncated=False,
               protected_occurrences=0, old_count=0, old_locations=[], old_locations_truncated=False)
        # Only the index comparison should notice a staged edit outside the glob.
        (parent / "outside.txt").write_bytes(b"edited parent marker OLD\n")
        git(parent, "add", "-f", "--", "outside.txt")
        index_only(client, pair, "failed", "staged_entries_changed")
        changed = client.call("sash_verify", **options)
        fields("outside staged edit", changed, verdict="failed", compact=False, files_read=1)
        fields("entries", changed["index_entries"], verdict="failed")
        fields("selected bytes", changed["replacement"], verdict="passed")
        fields("stage-only failure", changed, edit_summary=clean["edit_summary"])

    def local(data, boundary, verdict):
        fields("subtree", data, boundary=boundary, verdict=verdict, total=0,
               files_read=1, hits=[], complete=verdict != "unknown")
        text = json.dumps(data).lower()
        check(all(marker not in text for marker in (parent.name, "outside.txt", "parent marker")),
              "subtree leaked its parent directory, file name or contents")

    with session(exe, child, env) as client:
        pair = client.call("sash_find", query="DONE", also=["NEW"])
        fields("no index at subtree", pair["baseline"], exact_ready=True,
               index_ready=False, index_reason="git_root_required")
        index_only(client, pair, "unknown", "git_root_required")
        options = dict(id=pair["id"], exact_replacement=True, same_index=True)
        mismatch = client.call("sash_verify", **options)
        fields("mismatch wins over unknown index", mismatch, verdict="failed")
        fields("subtree entries", mismatch["index_entries"], verdict="unknown")
        fields("subtree bytes", mismatch["replacement"], verdict="failed")
        check("edit_summary" not in mismatch, "mismatched bytes reported verified edits")
        (child / "inside.txt").write_bytes(b"NEW\n")
        partial = client.call("sash_verify", **options)
        fields("no root index evidence", partial, verdict="unknown", boundary="git_subdirectory")
        fields("subtree entries", partial["index_entries"], verdict="unknown")
        fields("subtree bytes", partial["replacement"], verdict="passed")
        fields("subtree edits", partial["edit_summary"], changed_paths=["inside.txt"])
        check("outside.txt" not in json.dumps(partial), "index check leaked a parent path")
        first, second = cli(child, "find", "OLD"), client.call("sash_find", query="OLD")
        for found in (first, second):
            local(found, "git_subdirectory", "observed")
        # Exercise saved IDs across interfaces, including an unchanged working tree.
        local(client.call("sash_verify", id=first["id"]), "git_subdirectory", "passed")
        local(cli(child, "verify", second["id"]), "git_subdirectory", "passed")
        # Git normally passes over an empty .git and finds the parent.
        # Never label that local-only result as a checkout-wide one.
        (child / ".git").mkdir()
        invalid = cli(child, "find", "OLD", code=3)
        check("error" in invalid and "hint" in invalid, "invalid .git accepted as a Git root")
        git(child, "init", "--quiet", "--template=")
        git(child, "add", "-f", "--", "inside.txt")
        for changed in (client.call("sash_verify", id=first["id"]),
                        cli(child, "verify", second["id"], code=2)):
            local(changed, "git_root", "unknown")
            check(any(i["reason"] == "scope_boundary_changed" for i in changed["issues"]),
                  "changed Git boundary went unreported")
        local(client.call("sash_show", id=first["id"]), "git_subdirectory", "observed")
        local(cli(child, "show", second["id"]), "git_subdirectory", "observed")

    plain.mkdir()
    (plain / ".gitignore").write_bytes(b"ignored.txt\n")
    (plain / "ignored.txt").write_bytes(b"OLD\n")
    with session(exe, plain, env) as client:
        response = client.request("tools/call", {"name": "sash_find", "arguments": {"query": "OLD"}})
        fields("no repository", response, isError=True)
        for error in (response["structuredContent"], cli(plain, "find", "OLD", code=3)):
            check(error["error"] and all(word in error["hint"].lower()
                                         for word in ("directory", "ignored")),
                  "missing scope recovery hint or ignored file warning")
        for found in (cli(plain, "find", "OLD", "--scope", "directory"),
                      client.call("sash_find", query="OLD", scope="directory")):
            fields("explicit directory", found, boundary="directory", complete=True, total=1)
    glob_queries(exe, plain, env, cli)

    # The parent cannot be encoded as a single Git discovery ceiling.
    special = base / ("with" + os.pathsep + "separator") / "checkout"
    special.mkdir(parents=True)
    git(special, "init", "--quiet", "--template=", "--separate-git-dir", str(base / "metadata"))
    (special / "file.txt").write_bytes(b"NEW\n")
    git(special, "add", "--", "file.txt")
    fields("git file", cli(special, "find", "NEW", "--scope", "working"),
           boundary="git_root", complete=True, files_read=1, total=1)


def result(data, verdict, total, page=1, issue=False):
    fields(verdict, data, verdict=verdict, total=total, complete=not issue,
           page=page, has_more=total > page)
    check(isinstance(data["id"], str) and data["id"].strip(), f"{verdict}: no id")
    check(len(data["hits"]) == int(total >= page), f"{verdict}: wrong page size")
    if issue:
        check(len(data["issues"]) == 1 and data["issues"][0]["reason"], "missing issue")
        fields(verdict, data["issues"][0], path=FILE)
    else:
        fields(verdict, data, issues=[])


def original_page(data, page):
    result(data, "observed", 2, page)
    lines = TEXT.splitlines()
    offset = ORIGINAL.index(b"OLD") if page == 1 else ORIGINAL.rindex(b"OLD")
    fields(f"page {page}", data["hits"][0], path=FILE, line=page + 1, column=page + 2,
           byte_start=offset, byte_end=offset + 3, text=lines[page],
           before=[lines[page - 1]], after=[lines[page + 1]])


def strict_utf8_reads(exe, base, env):
    root = base / "strict-utf8"
    root.mkdir()
    samples = {
        "literal.txt": "键=\ufffd\n".encode(),
        "bad.txt": "键=".encode() + b"\xff\n",
        "cut.txt": codecs.BOM_UTF8 + b"\xe2\x82",
        "later.txt": b"good\r\n\xe2(\xa1\n",
        "first.txt": b"\x80",
        "embedded-nul.txt": b"a\0b\n",
    }
    for name, raw in samples.items():
        (root / name).write_bytes(raw)
    with session(exe, root, env) as client:
        batch = client.call("sash_read", paths=list(samples), start=1, lines=1, encoding="utf-8")
        search = client.call("sash_find", query="键", scope="directory")
        page = client.call("sash_show", id=search["id"], page=1)
    fields("partial UTF-8 search", search, complete=False, files_read=1, total=1)
    check(page["issues"] == search["issues"], "saved search lost decoding evidence")
    gaps = {issue["path"]: issue for issue in search["issues"]}
    check(set(gaps) == set(samples) - {"literal.txt"}, "wrong search gaps")
    check("invalid_utf8_at" not in gaps["embedded-nul.txt"], "NUL is not a UTF-8 error")
    fields("mixed UTF-8 read", batch, complete=False)
    items = batch["items"]
    check([item["path"] for item in items] == list(samples), "mixed read changed item order")
    for item in items:
        name = item["path"]
        fields(name, item, sha256=hashlib.sha256(samples[name]).hexdigest())
    literal, bad, cut, later, first, nul = items
    fields("literal U+FFFD", literal, text="键=\ufffd\n", encoding="utf-8", issue=None)
    fields("decoded NUL", nul, text="", encoding=None)
    check("NUL U+0000" in nul["issue"], "missing decoded NUL issue")
    for item in (literal, nul):
        check("invalid_utf8_at" not in item, f"spurious UTF-8 offset for {item['path']}")
    # Even a valid first line is withheld when a later sequence cannot decode.
    for item, offset in [(bad, 4), (cut, 3), (later, 6), (first, 0)]:
        fields(item["path"], item, text="", encoding=None, invalid_utf8_at=offset,
               issue="invalid UTF-8; specify the file encoding")
        fields(item["path"], gaps[item["path"]], invalid_utf8_at=offset,
               code="invalid_utf8", reason=item["issue"])


def search_positions(exe, base, env):
    root = base / "positions"
    root.mkdir()
    # Count code points, including the joiner, independently of original bytes.
    samples = [
        ("utf8.txt", codecs.BOM_UTF8, "utf-8", "🐈=OLD", 3),
        ("wide.txt", codecs.BOM_UTF16_LE, "utf-16-le", "👩‍💻=OLD", 5),
    ]
    for name, bom, codec, line, _ in samples:
        (root / name).write_bytes(bom + ("title\r\n" + line + "\r\n").encode(codec))
    (root / "bad.txt").write_bytes(b"key=\xffOLD\n")
    with session(exe, root, env) as client:
        for name, bom, codec, line, column in samples:
            found = client.call("sash_find", query="OLD", scope="directory", paths=[name])
            fields(name, found, verdict="observed", complete=True, files_read=1, total=1)
            hit, = found["hits"]
            start = len(bom + ("title\r\n" + line[:column-1]).encode(codec))
            fields(name, hit, path=name, text=line, line=2, column=column,
                   byte_start=start, byte_end=start + len("OLD".encode(codec)))

        # All zero observed hits fit, even though the only file was unreadable.
        gap = client.call("sash_find", query="OLD", scope="directory", paths=["bad.txt"])
        fields("incomplete zero", gap, verdict="observed", complete=False, capture_complete=True,
               files_read=0, total=0, hits=[], issue_count=1)
        fields("undecodable source", gap["issues"][0], path="bad.txt", invalid_utf8_at=4)


def read_pages(client, outside):
    digest = hashlib.sha256(ORIGINAL).hexdigest()
    for start, end, next_line in [(1, 2, 3), (3, 4, None)]:
        page = client.call("sash_read", paths=[FILE], start=start, lines=2, encoding="auto")
        fields("read", page, complete=True)
        item, = page["items"]
        fields("read", item, path=FILE, start=start, end=end, next_line=next_line,
               text="".join(TEXT.splitlines(keepends=True)[start - 1:end]),
               sha256=digest, encoding="utf-8", issue=None)

    paths = [FILE, "../outside.txt", str(outside), ".git/config"]
    partial = client.call("sash_read", paths=paths, start=1, lines=1, encoding="auto")
    fields("partial read", partial, complete=False)
    check([i["path"] for i in partial["items"]] == paths, "read changed item order")
    fields("allowed read", partial["items"][0], text="开始\r\n", sha256=digest)
    for item in partial["items"][1:]:
        fields("denied read", item, text="", sha256=None)
        check(item["issue"], "denied read lacks a reason")


def verify_line_selection(client, literal, plan, summary):
    # Only the first OLD is on the initial page. The saved second hit is enough
    # to protect line 3 without repeating the search or changing either ID.
    fields("selection available", literal["baseline"], keep_on_verify=True)
    options = dict(id=literal["id"], exact_replacement=True, same_index=True, compact=True)
    keep = [f"{FILE}:3"]
    passed = client.call("sash_verify", **options, keep_lines=keep)
    fields("one-time selection", passed, verdict="passed", baseline_id=literal["id"],
           compact=True, hits=[], counts=[1, 1], keep_line_count=1, edit_summary=summary)
    fields("one-time bytes", passed["replacement"], verdict="passed", keep_line_source="verify",
           planned_replacements=1, verified_replacements=1)
    fields("one-time index", passed["index_entries"], verdict="passed")
    for key in (literal["id"], passed["id"]):
        page = client.call("sash_show", id=key, page=2)
        check(not page["query"].get("keep_lines") and "keep_line_count" not in page,
              "verification-time lines persisted in a saved query")

    wrong = client.call("sash_verify", **options, keep_lines=[f"{FILE}:2"])
    fields("right counts, wrong line", wrong, verdict="failed", compact=False, counts=[1, 1])
    fields("wrong line", wrong["replacement"], verdict="failed", mismatch_count=1)
    check("edit_summary" not in wrong, "wrong protected line reported verified edits")
    for extra in ({}, {"pattern": 0}, {"expect": "present"}, {"expect_all": ["present", "present"]},
                  {"exact_replacement": True, "expect": "absent"},
                  {"exact_replacement": True, "keep_lines": ["../outside.txt:1"]},
                  {"exact_replacement": True, "id": plan["id"], "keep_lines": [f"{FILE}:2"]}):
        client.request("tools/call", {"name": "sash_verify", "arguments": {
            "id": literal["id"], "keep_lines": keep, **extra,
        }}, reject=True)


def review_and_receipt(exe, base, env):
    root = base / "review"
    repository(root, env, ORIGINAL)
    source, index = root / FILE, root / ".git/index"
    staged = index.read_bytes()
    search = dict(query="OLD", also=["OLD_NEW"], limit=1, paths=[FILE])
    with session(exe, root, env) as client:
        def review(**options):
            return client.call("sash_find", **search, review=True, **options)

        plain = review()
        fields("all pages", plain, kind="search_review", verdict="observed", complete=True,
               counts=[2, 0], hit_pattern=0, hit_capture_complete=True)
        check({"preview", "page", "hits", "has_more"}.isdisjoint(plain), "unexpected review fields")
        fields("original rows", plain["review"], files=[
            dict(path=FILE, encoding="utf-8", count=2, rows=[[2, [3], "🙂 OLD"], [3, [4], "第二 OLD"]])
        ])
        check("auto_utf16_without_hits" not in plain, "unexpected UTF-16 detection")
        check("text_check" not in plain, "redundant decoder summary")
        wide = root / "unmatched.csv"
        wide.write_bytes(codecs.BOM_UTF16_LE + "other".encode("utf-16le"))
        scoped = dict(query="OLD", also=["NEW"], scope="working", review=True, paths=[FILE, wide.name])
        auto = client.call("sash_find", **scoped)
        fields("implicit UTF-16 outside hits", auto, complete=True, auto_utf16_without_hits=1,
               hint_code="auto_utf16", files_read=2)
        fields("unchanged hit rows", auto, review=plain["review"])
        fields("all selected files", auto["text_check"], strictly_decoded={"utf-8": 1, "utf-16le": 1},
               without_old=1, nul_free=True)
        strict = client.call("sash_find", **scoped, encoding_paths=[wide.name + "=utf-8"])
        fields("explicit UTF-8 refusal", strict, complete=False, verdict="unknown")
        check("text_check" not in strict, "incomplete review supplied a decoder summary")
        fields("UTF-16 BOM in selection", strict["issues"][0], path=wide.name,
               reason="encoding conflicts with BOM")
        fields("all edits", review(preview_all=True)["preview"], rule={"all": True},
               expect=2, write=[FILE], keep_lines=[])
        selected = review(preview_keep_prefix="第二")
        fields("same evidence", selected, review=plain["review"])
        keep = [f"{FILE}:3"]
        fields("one protected line", selected["preview"], rule={"keep_prefix": "第二"},
               expect=1, write=[FILE], keep_lines=keep)
        page = client.call("sash_show", id=selected["id"], page=2)
        fields("saved original", page["hits"][0], line=3, column=4, text="第二 OLD")
        verify = dict(id=selected["id"], receipt=True, keep_lines=keep)
        for invalid in (dict(preview_all=True), dict(preview_keep_prefix="第二"), dict(preview_keep_new=True),
                        dict(review=True, preview_keep_new=True, preview_all=True),
                        dict(review=True, compact=True), dict(review=True, preview_keep_prefix=""),
                        dict(review=True, preview_keep_prefix="a\tb"),
                        dict(review=True, preview_all=True, preview_keep_prefix="第二")):
            client.request("tools/call", {"name": "sash_find", "arguments": {
                **search, **invalid,
            }}, reject=True)
        for invalid in (dict(expect="absent"), dict(expect_all=["absent", "present"]), dict(pattern=0)):
            client.request("tools/call", {"name": "sash_verify", "arguments": {
                **verify, **invalid,
            }}, reject=True)
        check(source.read_bytes() == ORIGINAL and index.read_bytes() == staged, "preview wrote files")

        # The caller edits one line. OLD is still present in the new literal too.
        edited = ORIGINAL.replace(b"OLD", b"OLD_NEW", 1)
        source.write_bytes(edited)
        result = client.call("sash_verify", **verify)
        fields("receipt", result, verdict="passed", baseline_id=selected["id"], compact=True,
               hits=[], counts=[2, 1], keep_line_count=1)
        fields("checked replacement", result["replacement"], verdict="passed", verified_replacements=1)
        fields("checked index", result["index_entries"], verdict="passed")
        fields("actual OLD positions", result["receipt"], changed=[FILE],
               remaining=[dict(path=FILE, positions=[[2, 3], [3, 4]])])
        fields("saved after", client.call("sash_show", id=result["id"], page=2)["hits"][0],
               line=3, column=4)
        check(source.read_bytes() == edited and index.read_bytes() == staged, "verification wrote files")

        # Stage a change outside the selected path without modifying the edit.
        subprocess.run(["git", "add", "-f", "--", "untracked.txt"], cwd=root, env=env,
                       check=True, timeout=20)
        drift = client.call("sash_verify", **verify)
        fields("staged drift", drift, verdict="failed")
        fields("correct bytes", drift["replacement"], verdict="passed")
        fields("other staged path", drift["index_entries"], verdict="failed")
        check("receipt" not in drift, "verified edit despite staged drift")
        source.write_bytes(b"\xff\x80\n")
        incomplete = review(preview_all=True)
        fields("unreadable review", incomplete, verdict="unknown", complete=False,
               reason="review_incomplete_search")
        check(incomplete["issues"] and {"preview", "review"}.isdisjoint(incomplete),
              "unreadable search supplied a preview")

        # Long but unclipped lines overflow the full review, not a saved page.
        source.write_bytes((b'OLD ' + b'"' * 800 + b'\n') * 100)
        large = review(preview_all=True)
        fields("oversized review", large, verdict="unknown", reason="review_response_too_large",
               display_limited=True, counts=[100, 0])
        check({"preview", "review"}.isdisjoint(large), "partial review returned")
        fields("oversized review query", large["query"], query="OLD", limit=1)
        fields("last original", client.call("sash_show", id=large["id"], page=100)["hits"][0],
               line=100, clipped=False)
        limited = client.call("sash_find", **scoped)
        fields("oversized mixed review", limited, verdict="unknown", reason="review_response_too_large",
               auto_utf16_without_hits=1, display_limited=True)
        check({"review", "hint_code", "text_check"}.isdisjoint(limited), "partial review or stale advice")


def keep_existing_targets(exe, base, env):
    root = base / "keep-existing"
    original = codecs.BOM_UTF8 + "OLD_NEW OLD_NEW\r\n# OLD_NEW OLD\r\n🙂 OLD".encode()
    repository(root, env, original)
    source, index = root / FILE, root / ".git/index"
    staged = index.read_bytes()
    query = dict(query="OLD", also=["OLD_NEW"], review=True, preview_keep_new=True, limit=1)
    with session(exe, root, env) as client:
        mixed = client.call("sash_find", **query)
        reason = "mixed_old_and_new_line"
        fields("mixed row", mixed, verdict="unknown", complete=True, reason=reason, counts=[5, 3],
               preview={"rule": {"keep_new": True}, "unavailable": reason})
        check("keep_hits" in mixed.get("hint", ""), "mixed lines require a separate review")
        selected = client.call("sash_find", **query, preview_keep_prefix="# ")
        keep = [f"{FILE}:1", f"{FILE}:2"]
        fields("combined preview", selected, verdict="observed", complete=True, review=mixed["review"],
               preview=dict(rule={"keep_new": True, "keep_prefix": "# "}, expect=1,
                            write=[FILE], keep_lines=keep))
        check(source.read_bytes() == original and index.read_bytes() == staged, "preview changed files")

        # An external editor updates line 3. The preview never sets the verifier's selection.
        edited = original + b"_NEW"
        source.write_bytes(edited)
        options = dict(id=selected["id"], receipt=True)
        fields("no implicit protection", client.call("sash_verify", **options), verdict="failed")
        checked = client.call("sash_verify", **options, keep_lines=keep)
        fields("kept existing targets", checked, verdict="passed", baseline_id=selected["id"],
               counts=[5, 4], keep_line_count=2)
        fields("one edit", checked["replacement"], verdict="passed", verified_replacements=1)
        fields("index unchanged", checked["index_entries"], verdict="passed")
        fields("all original literals", checked["receipt"], changed=[FILE],
               remaining=[dict(path=FILE, positions=[[1, 1], [1, 9], [2, 3], [2, 11], [3, 3]])])
        combined = client.call("sash_verify", **options, keep_lines=keep[:1],
                               keep_hits=[f"{FILE}:2:3", f"{FILE}:2:11"])
        fields("lines and individual hits", combined, verdict="passed", keep_line_count=1,
               keep_hit_count=2, receipt=checked["receipt"])
        fields("combined selection", combined["edit_summary"], protected_occurrences=4)
        client.request("tools/call", {"name": "sash_verify", "arguments": {
            **options, "keep_lines": keep, "keep_hits": [f"{FILE}:2:3"],
        }}, reject=True)
        check(source.read_bytes() == edited and index.read_bytes() == staged, "verification changed files")


def keep_original_hit(exe, base, env):
    root = base / "keep-hit"
    text = "🙂 OLD OLD_NEW"
    original = codecs.BOM_UTF16_LE + (text + "\r\n").encode("utf-16le")
    repository(root, env, original)
    source, index = root / FILE, root / ".git/index"
    staged = index.read_bytes()
    search = dict(query="OLD", also=["OLD_NEW"], review=True, limit=1)
    keep = [f"{FILE}:1:7"]
    with session(exe, root, env) as client:
        client.request("tools/call", {"name": "sash_find", "arguments": {
            **search, "keep_hits": keep,
        }}, reject=True)
        before = client.call("sash_find", **search)
        fields("same-line hits", before["review"]["files"][0], rows=[[1, [3, 7], text]])
        fields("hit selection", before["baseline"], keep_hit_on_verify=True)
        check(not before["baseline"].get("keep_on_verify"), "only one original line")
        original_id = before["id"]
        options = dict(id=original_id, keep_hits=keep)
        for invalid in ({}, dict(same_index=True), dict(receipt=True, expect="present"),
                        dict(receipt=True, keep_hits=keep * 2),
                        dict(exact_replacement=True, keep_hits=[f"{FILE}:1:8"])):
            client.request("tools/call", {"name": "sash_verify", "arguments": {
                **options, **invalid,
            }}, reject=True)
        check(source.read_bytes() == original and index.read_bytes() == staged, "review wrote files")

        # The external edit moves the second OLD from scalar column 7 to 11.
        edited = codecs.BOM_UTF16_LE + "🙂 OLD_NEW OLD_NEW\r\n".encode("utf-16le")
        source.write_bytes(edited)
        exact = client.call("sash_verify", **options, exact_replacement=True)
        fields("preserved original hit", exact, verdict="passed", keep_hit_count=1)
        fields("one substitution", exact["replacement"], keep_hit_source="verify",
               planned_replacements=1, verified_replacements=1)
        result = client.call("sash_verify", **options, receipt=True)
        fields("hit receipt", result, verdict="passed", compact=True, keep_hit_count=1, counts=[2, 2])
        fields("current positions", result["receipt"], changed=[FILE],
               remaining=[dict(path=FILE, positions=[[1, 3], [1, 11]])])
        for key, column in [(original_id, 7), (result["id"], 11)]:
            page = client.call("sash_show", id=key, page=2)
            fields("saved column", page["hits"][0], line=1, column=column)
            check("keep_hits" not in page["query"] and "keep_hit_count" not in page,
                  "verification-time hits persisted in a saved query")
        fields("no implicit choice", client.call("sash_verify", id=original_id, receipt=True),
               verdict="failed")
        wrong = client.call("sash_verify", id=original_id, receipt=True, keep_hits=[f"{FILE}:1:3"])
        fields("wrong hit at same counts", wrong, verdict="failed", counts=[2, 2])
        check("receipt" not in wrong, "receipt returned for wrong original hit")
        client.request("tools/call", {"name": "sash_verify", "arguments": {
            "id": original_id, "receipt": True, "keep_hits": [f"{FILE}:1:11"],
        }}, reject=True)
        check(source.read_bytes() == edited and index.read_bytes() == staged, "verification wrote files")


def keep_whole_files(exe, base, env):
    root = base / "keep-files"
    repository(root, env, ORIGINAL)
    active, legacy = "active.txt", "untracked.txt"
    (root / active).write_bytes(ORIGINAL)
    index = root / ".git/index"
    staged = index.read_bytes()
    query = dict(query="OLD", also=["NEW"], scope="working", encoding_paths=[legacy + "=gbk"])
    keep = [legacy, FILE]
    with session(exe, root, env) as client:
        for invalid in (dict(preview_keep_files=keep), dict(review=True, preview_keep_files=[FILE, FILE]),
                        dict(review=True, preview_keep_files=[FILE, "../other"]),
                        dict(review=True, preview_keep_files=keep, preview_all=True),
                        dict(review=True, preview_keep_files=[], preview_keep_prefix="第二"),
                        dict(review=True, preview_keep_files=None, preview_keep_prefix="第二")):
            client.request("tools/call", {"name": "sash_find", "arguments": {**query, **invalid}}, reject=True)
        missing = client.call("sash_find", **query, review=True, preview_keep_files=[FILE, "absent"])
        fields("unmatched file", missing, complete=True, verdict="unknown",
               preview=dict(rule={"keep_files": [FILE, "absent"]}, unavailable="keep_file_not_found"))
        result = client.call("sash_find", **query, review=True, preview_keep_files=keep)
        lines = [f"{legacy}:1", f"{FILE}:2", f"{FILE}:3"]
        fields("whole files", result, complete=True, verdict="observed", counts=[5, 0],
               review=missing["review"], preview=dict(rule={"keep_files": keep}, keep_lines=lines,
                                                      expect=2, write=[active]))
        check((root / active).read_bytes() == ORIGINAL, "preview changed active file")
        (root / active).write_bytes(UPDATED)
        verify = dict(id=result["id"], receipt=True)
        fields("no implicit exceptions", client.call("sash_verify", **verify), verdict="failed")
        checked = client.call("sash_verify", **verify, keep_lines=lines)
        fields("explicit file exceptions", checked, verdict="passed", counts=[3, 2])
        fields("exact targets", checked["receipt"], changed=[active])
        check((root / FILE).read_bytes() == ORIGINAL and (root / legacy).read_bytes() == LEGACY
              and index.read_bytes() == staged, "protected files or staging changed")


def simultaneous_edits(exe, base, env):
    root = base / "pairs"
    original = codecs.BOM_UTF8 + b"A B\r\nA B\r\n"
    repository(root, env, original)
    source, index = root / FILE, root / ".git/index"
    staged = index.read_bytes()
    query = dict(query="A", also=["B", "B", "C"], simultaneous=True,
                 keep_lines=[f"{FILE}:2"], paths=[FILE], limit=1)
    with session(exe, root, env) as client:
        for extra in (dict(regex=True), dict(hit_pattern=0), dict(also=["B", "B"]),
                      dict(review=True, preview_keep_new=True, keep_lines=[]),
                      dict(review=True, preview_keep_files=[FILE], keep_lines=[]),
                      dict(review=True, preview_all=True), dict(also=["B", "A", "C"])):
            client.request("tools/call", {"name": "sash_find", "arguments": {
                **query, **extra,
            }}, reject=True)
        saved = client.call("sash_find", **query)
        fields("pair counts", saved, counts=[2, 2, 2, 0], complete=True)
        fields("paired baseline", saved["baseline"], exact_ready=True, index_ready=True,
               planned_replacements=2)
        reviewed = client.call("sash_find", review=True, **query)
        fields("paired sources", reviewed, kind="pair_review", source_count=4,
               hit_capture_complete=True, capture_complete=False)
        fields("paired rows", reviewed["review"]["files"][0],
               rows=[[n, [[0, 1], [2, 3]], "A B"] for n in (1, 2)])
        later = client.call("sash_find", **{**query, "review": True, "keep_lines": []})
        fields("deferred pair selection", later["baseline"], keep_on_verify=True,
               planned_replacements=4)
        check(not reviewed["baseline"].get("keep_on_verify"), "cannot replace saved choices")
        check(source.read_bytes() == original, "paired search wrote files")
        verify = dict(id=saved["id"], receipt=True)
        source.write_bytes(original.replace(b"A B", b"C C", 1))
        fields("chained error", client.call("sash_verify", **verify), verdict="failed")
        correct = original.replace(b"A B", b"B C", 1)
        source.write_bytes(correct)
        result = client.call("sash_verify", **verify)
        fields("simultaneous result", result, verdict="passed", counts=[1, 2, 2, 1])
        fields("final sources", result["receipt"], changed=[FILE], remaining=[
            dict(path=FILE, pattern=0, positions=[[2, 1]]),
            dict(path=FILE, pattern=2, positions=[[1, 1], [2, 3]]),
        ])
        page = client.call("sash_show", id=saved["id"], page=3)
        fields("original before edit", page["hits"][0], pattern=2, text="A B")
        focused = client.call("sash_verify", id=reviewed["id"], receipt=True)
        fields("source receipt", focused, verdict="passed", receipt=result["receipt"],
               counts=result["counts"], source_count=3, hit_capture_complete=True)
        chosen = client.call("sash_verify", id=later["id"], receipt=True, keep_lines=[f"{FILE}:2"])
        fields("deferred pair receipt", chosen, verdict="passed", receipt=result["receipt"])
        fields("deferred selection", chosen["replacement"], keep_line_source="verify",
               verified_replacements=2, planned_replacements=2)
        unchanged = client.call("sash_verify", id=later["id"], receipt=True)
        fields("original rules", unchanged, verdict="failed")
        check("receipt" not in unchanged, "reused the last choice")
        check(source.read_bytes() == correct and index.read_bytes() == staged,
              "paired verification changed workspace")

        padding = b"C\r\n" * 2400
        source.write_bytes(padding + b"A B\r\n")
        ordinary = client.call("sash_find", **{**query, "keep_lines": []})
        fields("full pages", ordinary, capture_complete=False, retained=2048)
        source.write_bytes(padding + b"B C\r\n")
        late = client.call("sash_verify", id=ordinary["id"], receipt=True)
        fields("late source", late, verdict="passed", counts=[0, 1, 1, 2401],
               capture_complete=False, retained=2048, query=ordinary["query"])
        fields("late position", late["receipt"], changed=[FILE], remaining=[
            dict(path=FILE, pattern=2, positions=[[2401, 1]])])
        page = client.call("sash_show", id=late["id"], page=2048)
        fields("unchanged target page", page["hits"][0], pattern=3, line=2048)
        check(source.read_bytes() == padding + b"B C\r\n" and index.read_bytes() == staged,
              "receipt recovery changed workspace")

        source.write_bytes((b"A B " + b"x" * 760 + b"\n") * 100)
        too_big = client.call("sash_find", **{**query, "review": True, "keep_lines": []})
        fields("oversized paired review", too_big, verdict="unknown",
               reason="review_response_too_large", display_limited=True)
        check("review" not in too_big, "returned a partial paired selection")


def oversized_receipt(exe, base, env):
    # Long names occur in both changed and remaining. Keep each path short on Windows.
    root = base / "wide"
    repository(root, env, b"no matches")
    folder = root / "src"
    folder.mkdir()
    names = [folder / (f"{n:03}-" + "文" * 67) for n in range(170)]
    for path in names:
        path.write_bytes(b"OLD")
    with session(exe, root, env) as client:
        before = client.call("sash_find", query="OLD", also=["OLD_NEW"], scope="working",
                             paths=["src"], hit_pattern=0, limit=1)
        fields("wide baseline", before, complete=True, counts=[len(names), 0])
        for path in names:
            path.write_bytes(b"OLD_NEW")
        after = client.call("sash_verify", id=before["id"], receipt=True)
        fields("oversized receipt", after, verdict="unknown", reason="receipt_response_too_large",
               display_limited=True, baseline_id=before["id"], counts=[len(names), len(names)])
        check("receipt" not in after, "partial receipt returned")
        fields("wide bytes", after["replacement"], verdict="passed", verified_replacements=len(names))
        fields("wide index", after["index_entries"], verdict="passed")
        fields("wide summary", after["edit_summary"], changed_path_count=len(names),
               changed_paths_truncated=True, old_count=len(names), old_locations_truncated=True)
        page = client.call("sash_show", id=after["id"], page=len(names))
        fields("last verified", page["hits"][0], path="src/" + names[-1].name, text="OLD_NEW")


def exercise(exe, base):
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(SASH_STATE_DIR=str(base / "state"), GIT_CONFIG_GLOBAL=os.devnull,
               GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0")
    boundaries(exe, base, env)
    strict_utf8_reads(exe, base, env)
    search_positions(exe, base, env)
    review_and_receipt(exe, base, env)
    keep_existing_targets(exe, base, env)
    keep_original_hit(exe, base, env)
    keep_whole_files(exe, base, env)
    simultaneous_edits(exe, base, env)
    oversized_receipt(exe, base, env)
    root, other = base / "示例 workspace", base / "other"
    repository(root, env, ORIGINAL)
    repository(other, env, b"unrelated\n")
    with session(exe, root, dict(env, GIT_INDEX_FILE="other-private-index")) as client:
        reply = client.request("tools/call", {"name": "sash_find", "arguments": {"query": "OLD"}})
        fields("alternate Git index", reply, isError=True)
        fields("refuse redirected inventory", reply["structuredContent"], error="git_context_override")
        check("GIT_INDEX_FILE" in reply["structuredContent"]["hint"], "missing override guidance")
        check("other-private-index" not in json.dumps(reply), "exposed the host's index location")
        direct = client.call("sash_find", query="OLD", scope="directory", paths=[FILE])
        check(direct["complete"] and direct["total"] > 0, "directory scope needs no Git index")
    outside = base / "outside.txt"
    outside.write_bytes(b"outside marker")
    source = root / FILE
    with session(exe, root, env) as client:
        client.inventory()
        for denied in (dict(path=FILE, start=1, root=str(base)), dict(path=FILE, start=1, command="help")):
            client.request("tools/call", {"name": "sash_read", "arguments": {"ranges": [denied]}}, reject=True)
        client.request("tools/call", {
            "name": "sash_read", "arguments": {"root": str(base), "paths": ["outside.txt"]},
        }, reject=True)
        read_pages(client, outside)
        legacy = client.call("sash_find", query="OLD", scope="working", paths=["untracked.txt"],
                             globs=["*.txt"],
                             encoding=["untracked.txt=gbk"], context=0, limit=1)
        result(legacy, "observed", 1)
        fields("legacy", legacy["hits"][0], path="untracked.txt", line=1, column=3,
               byte_start=3, byte_end=6, text="旧 OLD")
        legacy_path = root / "untracked.txt"
        original = legacy_path.read_bytes()
        legacy_path.write_bytes("旧\r\n;旧".encode("gbk"))
        swap = client.call("sash_find", query="旧", also=["新项"], scope="working",
                           paths=["untracked.txt"], encoding=["untracked.txt=gbk"], limit=1)
        fields("GBK late selection", swap["baseline"], keep_on_verify=True)
        legacy_path.write_bytes("新项\r\n;旧".encode("gbk"))
        checked = client.call("sash_verify", id=swap["id"], exact_replacement=True,
                              same_index=True, keep_lines=["untracked.txt:2"], compact=True)
        fields("verified GBK edit", checked, verdict="passed", counts=[1, 1])
        fields("GBK protected row", checked["edit_summary"], protected_occurrences=1)
        fields("GBK staging", checked["index_entries"], verdict="passed")
        legacy_path.write_bytes(original)
        # Omitting scope must exclude untracked.txt, even after the migration.
        first = client.call("sash_find", query="OLD", context=1, limit=1)
        short = client.call("sash_find", query="OLD", context=1, limit=1, compact=True)
        fields("compact baseline", short, compact=True, has_more=True, total=2)
        hit = short["hits"][0]
        check("sha256" not in hit and "byte_start" not in hit and "byte_end" not in hit,
              "unexpected compact coordinates")
        for key in ("path", "text", "line", "column", "pattern", "after", "encoding", "clipped"):
            check(hit[key] == first["hits"][0][key], f"compact baseline changed {key}")
        fields("full saved baseline", client.call("sash_show", id=short["id"]), hits=first["hits"])
        literal = client.call("sash_find", query="OLD", also=["NEW"], globs=["*.txt"], limit=1)
        plan = client.call("sash_find", query="OLD", also=["NEW"], keep_lines=[f"{FILE}:3"],
                           hit_pattern=0, limit=1, compact=True)
        fields("protected selection", plan, keep_line_count=1, counts=[2, 0], has_more=True)
        fields("one edit", plan["baseline"], exact_ready=True, index_ready=True, planned_replacements=1)
        selection = dict(id=plan["id"], exact_replacement=True, same_index=True, compact=True)
        fields("protected page", client.call("sash_show", id=plan["id"], page=2), keep_line_count=1)
        fields("one-pass query", first, observation="single_pass")
        terms = client.call("sash_find", query="OL[D]", also=["NEW"], regex=True)
        check("baseline" not in terms, "regex cannot supply an exact replacement baseline")
        fields("multi-pattern", terms, counts=[2, 0])
        original_page(first, 1)
        snapshot = first["id"]
        second = client.call("sash_show", id=snapshot, page=2)
        original_page(second, 2)
        fields("show", second, id=snapshot)
        check(source.read_bytes() == ORIGINAL, "tool modified the tracked file")
        positions = client.call("sash_read", if_unchanged=snapshot, ranges=[
            dict(path=FILE, start=3, lines=2), dict(path=FILE, start=1)])
        fields("independent positions", positions, complete=True)
        fields("later first", positions["items"][0], text="第二 OLD\r\n结束", next_line=None)
        fields("earlier second", positions["items"][1], text="开始\r\n", next_line=2,
               sha256=positions["items"][0]["sha256"])

        source.write_bytes(ORIGINAL.replace(b"OLD", b"NEW", 1))
        saved = client.call("sash_verify", **selection)
        fields("selective edit", saved, verdict="passed", compact=True, counts=[1, 1], keep_line_count=1)
        fields("actual edit count", saved["replacement"], original_occurrences=2,
               planned_replacements=1, verified_replacements=1)
        fields("protected OLD", saved["edit_summary"], changed_path_count=1,
               changed_paths=[FILE], changed_paths_truncated=False, protected_occurrences=1,
               old_count=1, old_locations=[dict(path=FILE, line=3, column=4)],
               old_locations_truncated=False)
        full = client.call("sash_verify", id=plan["id"], exact_replacement=True, same_index=True)
        fields("full selective edit", full, verdict="passed", edit_summary=saved["edit_summary"])
        check(not saved["hits"] and full["hits"], "selective edit lost the full hit")
        verify_line_selection(client, literal, plan, saved["edit_summary"])
        fields("OLD is still present", client.call("sash_verify", id=plan["id"], pattern=0),
               confirmed=1, verdict="failed")
        def exact():
            return client.call("sash_verify", id=literal["id"], exact_replacement=True)

        for extra in (dict(expect_all=["absent", "present"]), dict(pattern=0), dict(expect="absent")):
            client.request("tools/call", {"name": "sash_verify", "arguments": {
                "id": literal["id"], "exact_replacement": True, **extra,
            }}, reject=True)
        fields("partial replacement", exact(), verdict="failed")
        partial = client.call("sash_verify", id=literal["id"], exact_replacement=True, compact=True)
        fields("failed compact request", partial, verdict="failed", compact=False)
        check("edit_summary" not in partial, "partial replacement reported verified edits")
        check(partial["hits"][0]["sha256"], "failed comparison lost full hits")
        residual = client.call("sash_verify", id=snapshot, expect="absent")
        fields("checked observation", residual, observation="rechecked")
        fields("saved recheck", client.call("sash_show", id=residual["id"]),
               observation="rechecked", verdict="observed")
        result(residual, "failed", 1)
        fields("residual", residual["hits"][0], path=FILE, line=3, before=["🙂 NEW"])
        source.write_bytes(b"\xff\x80\x80\n")
        unknown = exact()
        fields("unverified replacement", unknown, verdict="unknown")
        check("edit_summary" not in unknown, "unreadable file reported verified edits")
        result(client.call("sash_verify", id=snapshot, expect="absent"), "unknown", 0, issue=True)
        source.write_bytes(UPDATED)
        checked = exact()
        fields("changed protected line", client.call("sash_verify", **selection), verdict="failed")
        passed = client.call("sash_verify", id=literal["id"], exact_replacement=True, compact=True)
        fields("compact confirmation", passed, compact=True, verdict="passed", hits=[],
               omitted_hits=1, total=2, has_more=True, replacement=checked["replacement"],
               edit_summary=checked["edit_summary"])
        fields("two edits in one file", passed["edit_summary"], changed_path_count=1,
               changed_paths=[FILE], old_count=0, protected_occurrences=0, old_locations=[])
        fields("full saved confirmation", client.call("sash_show", id=passed["id"]), hits=checked["hits"])
        fields("exact replacement", checked, verdict="passed", baseline_id=literal["id"])
        fields("raw bytes", checked["replacement"], complete=True, verified_replacements=2,
               checked_files=1, mismatch_count=0)
        source.write_bytes(UPDATED.replace(b"\r\n", b"\n"))
        changed = exact()
        fields("line endings", changed, verdict="failed", counts=[0, 2])
        fields("unexpected change", changed["replacement"]["mismatches"][0],
               path=FILE, reason="unexpected_bytes", matches_after_eol_conversion="lf_to_crlf")
        source.write_bytes(UPDATED)
        both = client.call("sash_verify", id=terms["id"], expect_all=["absent", "present"])
        fields("combined", both, verdict="passed", counts=[0, 2])
        check("edit_summary" not in both, "presence assertions reported verified edits")
        fields("removal", both["checks"][0], verdict="passed", confirmed=0)
        fields("replacement", both["checks"][1], verdict="passed", confirmed=2)
        for extra in (dict(pattern=0), dict(expect="absent")):
            client.request("tools/call", {
                "name": "sash_verify", "arguments": {
                    "id": terms["id"], "expect_all": ["absent", "present"], **extra,
                },
            }, reject=True)
        fields("old removed", client.call("sash_verify", id=terms["id"], pattern=0), verdict="passed")
        fields("new present", client.call("sash_verify", id=terms["id"], pattern=1,
                                         expect="present"), verdict="passed")
        result(client.call("sash_verify", id=snapshot, expect="absent"), "passed", 0)
        now = client.call("sash_read", paths=[FILE], start=1, lines=4, encoding="auto")
        fields("live read", now["items"][0], sha256=hashlib.sha256(UPDATED).hexdigest(),
               text=TEXT.replace("OLD", "NEW"))

        source.write_bytes((b'OLD ' + b'"' * 800 + b'\n') * 100)
        large = client.call("sash_find", query="OLD", limit=100)
        fields("oversized page", large, total=100, display_limited=True, complete=True, has_more=False)
        check(large["omitted_hits"] + len(large["hits"]) == 100, "lost hit accounting")
        # Every replacement still contains OLD. Trimming the page should
        # preserve the separately bounded summary, including its examples.
        plan = client.call("sash_find", query="OLD", also=["OLD_NEW"], hit_pattern=0, limit=100)
        source.write_bytes(source.read_bytes().replace(b"OLD", b"OLD_NEW"))
        large = client.call("sash_verify", id=plan["id"], exact_replacement=True, same_index=True)
        fields("oversized exact edit", large, verdict="passed", display_limited=True, complete=True)
        summary = large["edit_summary"]
        fields("oversized summary", summary, changed_path_count=1, protected_occurrences=0,
               old_count=100, old_locations_truncated=True,
               changed_paths_truncated=False, changed_paths=[FILE])
        check(len(summary["old_locations"]) == 20, "oversized reply changed bounded examples")
        source.write_bytes(UPDATED)

    # The same state directory must preserve original pages across restarts,
    # without conferring access from a different repository.
    with session(exe, root, env) as client:
        saved = client.call("sash_show", id=snapshot, page=2)
        original_page(saved, 2)
        fields("saved page", saved, id=snapshot, hits=second["hits"])
    with session(exe, other, env) as client:
        client.request("tools/call", {
            "name": "sash_read", "arguments": {"if_unchanged": snapshot, "paths": [FILE]},
        }, reject=True)
        for name, args in [("sash_show", {"page": 2}), ("sash_verify", {"expect": "absent"})]:
            client.request("tools/call", {
                "name": name, "arguments": {"id": snapshot, **args},
            }, reject=True)
    check(source.read_bytes() == UPDATED and outside.read_bytes() == b"outside marker"
          and (root / "untracked.txt").read_bytes() == LEGACY,
          "unexpected workspace or parent file changes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="path to the Sash executable")
    exe = parser.parse_args().exe.resolve()
    if not exe.is_file():
        parser.error(f"missing executable: {exe}")
    with tempfile.TemporaryDirectory(prefix="sash-mcp-") as folder:
        exercise(exe, Path(folder).resolve())
    print("PASS CLI and MCP boundaries, four read-only tools, workspace isolation, paging and verification")
    print("PASS MCP review, protected lines and hits, staged drift and bounded receipts")
    print("PASS MCP simultaneous literal pairs, historical pages and final source positions")
    print("PASS MCP paired source reviews, receipt and oversized refusal")
    print("PASS MCP paired line choices without repeating the search")
    print("PASS MCP receipt positions beyond saved target pages")


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.SubprocessError, LookupError, TypeError, ValueError) as exc:
        sys.exit(f"FAIL MCP: {exc}")
