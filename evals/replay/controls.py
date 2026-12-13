"""Two-literal controls for a static, UTF-8-only development fixture.

All working-tree files outside .git are tracked. The only allowed coverage
gap is a tracked file deleted from disk. Neither command runs project scripts.
"""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess


def _program(root: Path, name: str) -> Path:
    # Avoid Windows' implicit current-directory executable lookup.
    filename = name + (".exe" if os.name == "nt" else "")
    for folder in os.get_exec_path():
        path = Path(folder) / filename
        if path.is_absolute() and path.is_file() and os.access(path, os.X_OK):
            resolved = path.resolve()
            if not resolved.is_relative_to(root):
                return resolved
    raise FileNotFoundError(f"{name} not found outside the fixture on PATH")


def _path(raw: bytes) -> str:
    return raw.decode("utf-8").replace("\\", "/").removeprefix("./")


def observe(
    root: Path, tool: str, terms: tuple[str, str]
) -> tuple[list[tuple[str, int, int]], list[str]]:
    """Return every (relative path, one-based line, pattern index) and missing paths."""
    root = root.resolve(strict=True)
    if not (root / ".git").exists():
        raise ValueError("expected a Git worktree root")
    if tool not in ("git", "rg"):
        raise ValueError("tool must be git or rg")
    if len(terms) != 2 or terms[0] == terms[1] or any(
        not t or not t.isascii() or any(c in t for c in "\r\n\0") for t in terms
    ):
        raise ValueError("expected two distinct single-line ASCII literals")

    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(
        GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_OPTIONAL_LOCKS="0",
        GIT_TERMINAL_PROMPT="0", GIT_ALLOW_PROTOCOL="", GIT_NO_LAZY_FETCH="1",
    )
    git = [
        _program(root, "git"), "--no-pager", "-c", "core.fsmonitor=false",
        "-c", "core.hooksPath=/dev/null", "-c", "submodule.recurse=false",
    ]
    if tool == "git":
        search = [*git, "grep", "--no-color", "--no-column", "--no-textconv"]
        separator = b"\0"
    else:
        search = [
            _program(root, "rg"), "--no-config", "--hidden", "--no-ignore", "--no-follow",
            "--glob", "!.git", "--case-sensitive", "--color", "never", "--no-heading",
            "--with-filename", "--path-separator", "/",
        ]
        separator = b":"
    # -o emits one record per occurrence, including repeats on the same line.
    search.extend(["--null", "-n", "-o", "-F", "-e", terms[0], "-e", terms[1], "--", "."])

    def run(argv, *, grep=False):
        result = subprocess.run(
            argv, cwd=root, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=60
        )
        expected = 1 if grep and not result.stdout else 0
        if result.returncode != expected or result.stderr:
            detail = result.stderr.decode("utf-8", errors="replace")[:300]
            raise RuntimeError(f"{tool} {'search' if grep else 'inventory'} failed "
                               f"(exit {result.returncode}): {detail}")
        return result.stdout

    # The fixture stays fixed during this call. Overlap the independent index
    # check with the one multi-pattern search and account for both in the caller.
    with ThreadPoolExecutor(max_workers=1) as pool:
        missing = pool.submit(run, [*git, "ls-files", "--deleted", "-z"])
        output = run(search, grep=True)
        gaps = [_path(name) for name in missing.result().split(b"\0") if name]

    indices = {term.encode("ascii"): i for i, term in enumerate(terms)}
    hits = []
    for record in output.split(b"\n"):
        if record:
            name, rest = record.split(b"\0", 1)
            line, match = rest.removesuffix(b"\r").split(separator, 1)
            hits.append((_path(name), int(line), indices[match]))
    # Keep occurrence order within each line, independent of parallel file traversal.
    hits.sort(key=lambda hit: hit[:2])
    return hits, sorted(gaps)
