"""Public v0.1 fixtures. Every position is hand-labelled (path, line, column)."""

from dataclasses import dataclass, field
from typing import Dict, Optional, Tuple


Location = Tuple[str, int, int]
Files = Dict[str, bytes]
Locations = Tuple[Location, ...]
A = "src/app.txt"
B = "src/other.txt"
FIRST = (A, 1, 1)
SECOND = (B, 1, 1)
OLD = b"OLD\n"
NEW = b"NEW\n"
BAD = b"\xff\x80\x80\n"  # Not valid UTF-8. No dependency on OS-level permissions.


@dataclass(frozen=True)
class Case:
    name: str
    tracked: Files
    hits: Locations
    query: str = "OLD"
    untracked: Files = field(default_factory=dict)
    scope: Optional[str] = None
    gbk: Optional[str] = None
    unstaged: Files = field(default_factory=dict)
    limit: int = 10
    # None skips verify. An empty dict rechecks without any edits.
    edits: Optional[Dict[str, Optional[bytes]]] = None
    stage_new: bool = False
    keep_mtime: bool = False
    remaining: Locations = ()
    unread: Tuple[str, ...] = ()
    still_unread: Tuple[str, ...] = ()
    empty_scope: bool = False


DOT = ".github/workflows/ci.yml"
UNICODE = "docs/中文 [v2].md"
LEGACY = "legacy.cfg"

NORMAL = (
    Case("literal", {A: b"a.b[0]\naxb0\n"}, (FIRST,), query="a.b[0]"),
    Case("tracked-dot-path", {DOT: b"value: OLD\n"}, ((DOT, 1, 8),)),
    Case("tracked-only", {A: NEW}, (), untracked={B: OLD}, scope="tracked"),
    Case(
        "working-with-ignore",
        {A: NEW, ".gitignore": b"ignored/\n"},
        (SECOND,),
        untracked={B: OLD, "ignored/data.txt": OLD},
        scope="working",
    ),
    Case(
        "unicode",
        {UNICODE: "🙂 旧值\n".encode()},
        ((UNICODE, 1, 3),),
        query="旧值",
    ),
    Case("occurrences", {A: b"OLD/OLD\nOLD"}, (FIRST, (A, 1, 5), (A, 2, 1))),
    Case("crlf", {A: b"start\r\n\tOLD\r\n"}, ((A, 2, 2),)),
    Case("case-sensitive", {A: b"Old\nold\n"}, (), edits={}),
    Case("exact-page", {A: OLD * 2}, (FIRST, (A, 2, 1)), limit=2),
    Case("working-tree-content", {A: NEW}, (FIRST,), unstaged={A: OLD}),
    Case("clean-migration", {A: OLD, B: OLD}, (FIRST, SECOND), edits={A: NEW, B: NEW}),
    Case(
        "residual",
        {A: OLD, B: OLD},
        (FIRST, SECOND),
        edits={A: NEW},
        remaining=(SECOND,),
    ),
)

EDGE = (
    Case(
        "mixed-encoding",
        {A: "旧名称\n".encode(), LEGACY: "配置\r\n值=旧名称\r\n".encode("gbk")},
        (FIRST, (LEGACY, 2, 3)),
        query="旧名称",
        gbk=LEGACY,
        edits={A: NEW},
        remaining=((LEGACY, 2, 3),),
    ),
    Case(
        "unread-with-hit",
        {A: OLD, B: BAD},
        (FIRST,),
        unread=(B,),
        edits={B: None},
        remaining=(FIRST,),
        still_unread=(B,),
    ),
    Case(
        "unread-without-hit",
        {A: NEW, B: BAD},
        (),
        unread=(B,),
        edits={},
        still_unread=(B,),
    ),
    Case("deleted", {A: OLD, B: NEW}, (FIRST,), edits={A: None}, still_unread=(A,)),
    Case(
        "same-size-and-mtime",
        {A: NEW},
        (),
        edits={A: OLD},
        keep_mtime=True,
        remaining=(FIRST,),
    ),
    Case(
        "old-page-after-edit",
        {A: OLD * 3},
        (FIRST, (A, 2, 1), (A, 3, 1)),
        limit=2,
        edits={A: NEW},
    ),
    Case(
        "new-tracked-file",
        {A: OLD},
        (FIRST,),
        edits={A: NEW, B: OLD},
        stage_new=True,
        remaining=(SECOND,),
    ),
    Case("empty-tracked-set", {}, (), untracked={A: OLD}, empty_scope=True, edits={}),
)
