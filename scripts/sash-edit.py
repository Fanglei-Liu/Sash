"""Apply an approved literal edit and check the result with Sash 0.15+.

Install this host outside your project. Run with python -I -S -B from
the Git root. Use only a quiet private checkout with a recoverable copy.
In-place writes can be partial. Read docs/edit-host.md before use.
"""
import argparse
from contextlib import ExitStack
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys


MAX_FILE = 8 * 1024 * 1024
MAX_BATCH = 64 * 1024 * 1024
EXE = "sash.exe" if os.name == "nt" else "sash"


class Stop(Exception):
    pass


def require(condition, code):
    if not condition:
        raise Stop(code)


class Once(argparse.Action):
    def __call__(self, parser, namespace, values, option_string=None):
        if getattr(namespace, self.dest) is not None:
            parser.error(f"duplicate {option_string}")
        setattr(namespace, self.dest, values)


def arguments():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("id", help="original two-literal find ID from this checkout")
    parser.add_argument("--sash", action=Once, type=Path, help="absolute path, defaults to sibling " + EXE)
    parser.add_argument("--replace", action=Once, nargs=4, metavar=("OLD", "NEW", "SCOPE", "COUNT"),
                        help="approve a literal change in tracked or working scope and get a short "
                             "receipt with every remaining OLD position and the Git index check")
    parser.add_argument("--old", action=Once)
    parser.add_argument("--new", action=Once)
    parser.add_argument("--scope", action=Once, choices=["tracked", "working"])
    parser.add_argument("--expect", action=Once, type=int, help="exact number of replacements")
    parser.add_argument("--keep-line", action="append", default=[], help="additional PATH:LINE for plan and verify")
    parser.add_argument("--receipt", action="store_true",
                        help="require all changed paths and remaining OLD positions from verification")
    parser.add_argument("--write", action=Once, nargs="+", required=True, metavar="PATH",
                        help="approve exactly these Git paths, with forward slashes")
    args = parser.parse_args()
    separate = (args.old, args.new, args.scope, args.expect)
    if args.replace is None:
        if None in separate:
            parser.error("supply --old, --new, --scope and --expect together, or use --replace")
    else:
        if args.receipt or any(value is not None for value in separate):
            parser.error("--replace already includes --old, --new, --scope, --expect and --receipt")
        args.old, args.new, args.scope, count = args.replace
        if args.scope not in ("tracked", "working") or not re.fullmatch(r"[1-9][0-9]{0,4}", count):
            parser.error("--replace requires OLD NEW, tracked or working, and a positive count up to 65536")
        args.expect = int(count)
        args.receipt = True
    return args


def validate(args, root):
    require(sys.flags.isolated and sys.flags.no_site, "run_python_with_-I_-S")
    script = Path(__file__).resolve(strict=True)
    program = args.sash or script.with_name(EXE)
    require(program.is_absolute() and root not in script.parents, "use_external_tools")
    exe = program.resolve(strict=True)
    require(exe.is_file() and root not in exe.parents and
            (os.name != "nt" or exe.suffix.lower() == ".exe"), "invalid_sash_path")
    require(re.fullmatch(r"R[a-zA-Z0-9]{24}", args.id), "invalid_id")
    require(0 < args.expect <= 65536 and 0 < len(args.write) <= 64, "batch_limit")
    require(len(set(args.write)) == len(args.write), "duplicate_path")
    for name in args.write:
        require(not re.search(r'[\x00-\x1f\\:*?"<>|]', name), "invalid_path")
        for part in name.split("/"):
            require(part and not part.endswith((" ", ".")) and part.casefold() != ".git",
                    "invalid_path")
        require(args.scope != "working" or name.split("/")[-1].casefold() != ".gitignore",
                "working_ignore_rule")
    return exe


def observe(exe, args, command, report):
    flags = [f"--keep-line={line}" for line in args.keep_line]
    if command == "verify":
        flags.extend(["--exact-replacement", "--same-index", "--compact"])
        if args.receipt:
            flags.append("--receipt")
    run = subprocess.run([exe, command, args.id, *flags, "--ascii-json"], stdin=subprocess.DEVNULL,
                         capture_output=True, timeout=120)
    doc = json.loads(run.stdout.decode("ascii"))
    if command == "verify":
        # Avoid echoing repository text and query details on failed checks.
        report["verification"] = {k: doc[k] for k in (
            "verdict", "cli_exit", "complete", "baseline_id", "id", "boundary", "counts",
            "index_entries", "replacement", "edit_summary", "issue_count", "issues_truncated",
            "issues", "storage_error", "storage_hint") if k in doc}
    if run.returncode or doc.get("cli_exit") != 0:
        report["sash"] = {k: doc[k] for k in ("cli_exit", "reason", "error", "path", "issue_count") if k in doc}
        raise Stop(command + "_refused")
    query = doc["query"] if command == "verify" else doc
    require(not run.stderr and doc["schema_version"] == 1 and doc["baseline_id"] == args.id
            and doc["boundary"] == "git_root" and query["scope"] == args.scope
            and doc["complete"] is True and doc["index_entries"]["verdict"] == "passed",
            command + "_incomplete")
    return doc


def checked_path(root, name):
    # Require the literal directory entry, including on case-insensitive volumes.
    # Inspect the spelling before opening any Windows device or short-name alias.
    path = root
    for part in name.split("/"):
        with os.scandir(path) as entries:
            require(any(entry.name == part for entry in entries), "path_spelling")
        path = path / part
        info = path.lstat()
        require(not stat.S_ISLNK(info.st_mode) and
                not getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                "link_or_reparse_point")
    require(stat.S_ISREG(info.st_mode) and info.st_ino and info.st_nlink == 1
            and not info.st_mode & (stat.S_ISUID | stat.S_ISGID), "unsafe_file")
    return path, info


def open_existing(path, flags):
    return os.open(path, flags | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0))


def original(handle, info, item):
    current = os.fstat(handle.fileno())
    require(os.path.samestat(info, current) and current.st_nlink == 1, "file_identity_changed")
    require(0 <= current.st_size <= MAX_FILE, "original_changed")
    handle.seek(0)
    # Read one byte beyond the observed length to detect growth during the read.
    data = handle.read(current.st_size + 1)
    require(len(data) == current.st_size and sha256(data).hexdigest() == item["before_sha256"],
            "original_changed")
    return data


def project(args, item, source):
    codec = item["encoding"]
    require(codec in ("utf-8", "utf-16le", "utf-16be", "gbk"), "unsupported_encoding")
    replacement = args.new.encode(codec)
    require(item["replacement_hex"] == replacement.hex(), "replacement_encoding")
    result, cursor = bytearray(), 0
    require(item["ranges"], "empty_target")
    for start, end in item["ranges"]:
        require(type(start) is type(end) is int and cursor <= start < end <= len(source),
                "invalid_range")
        # Decode the gaps separately to catch a split multibyte character.
        # Copy their original bytes. Refuse codec disagreements before writing.
        gap = source[cursor:start]
        gap.decode(codec)
        require(source[start:end].decode(codec) == args.old, "old_literal_mismatch")
        require(len(result) + len(gap) + len(replacement) <= MAX_FILE, "file_limit")
        result.extend(gap)
        result.extend(replacement)
        cursor = end
    source[cursor:].decode(codec)
    result.extend(source[cursor:])
    require(len(result) <= MAX_FILE and sha256(result).hexdigest() == item["after_sha256"],
            "projected_bytes_mismatch")
    return result


def apply(root, args, plan, report):
    files = plan["files"]
    require(plan["kind"] == "replacement_plan" and plan["verdict"] == "observed"
            and plan["old"] == args.old and plan["new"] == args.new
            and plan["verify_keep_lines"] == args.keep_line, "rule_mismatch")
    require(len(files) == len(args.write) and {item["path"] for item in files} == set(args.write),
            "targets_mismatch")
    require(plan["planned_replacements"] == args.expect == sum(len(f["ranges"]) for f in files)
            and plan["counts"][0] == args.expect + plan["protected_occurrences"], "count_mismatch")

    batch, identities, total = [], set(), 0
    with ExitStack() as handles:
        for item in files:
            name = item["path"]
            report["path"] = name
            path, info = checked_path(root, name)
            key = (info.st_dev, info.st_ino)
            require(key not in identities, "duplicate_identity")
            identities.add(key)
            handle = handles.enter_context(open(path, "r+b", buffering=0, opener=open_existing))
            image = project(args, item, original(handle, info, item))
            total += len(image)
            require(total <= MAX_BATCH, "batch_limit")
            batch.append((item, handle, image))

        report["phase"] = "write"
        for item, handle, image in batch:
            name = item["path"]
            report["path"] = name
            _, info = checked_path(root, name)
            original(handle, info, item)
            handle.seek(0)
            report["partial_path"] = name
            require(handle.write(image) == len(image), "short_write")
            handle.truncate(len(image))
            os.fsync(handle.fileno())
            report["written"].append(name)
            report["partial_path"] = None
    report.pop("path", None)


def checked_receipt(args, doc, written):
    """Bind a complete result to this write before exposing it to the caller."""
    receipt = doc.get("receipt")
    require(isinstance(receipt, dict) and receipt.keys() == {"changed", "remaining"}
            and isinstance(doc["id"], str) and re.fullmatch(r"R[a-zA-Z0-9]{24}", doc["id"])
            and doc["id"] != args.id and doc.get("storage_error") is None
            and doc["issue_count"] == 0 and doc["issues_truncated"] is False
            and doc["observation"] == "rechecked", "receipt_incomplete")
    query, exact, summary = doc["query"], doc["replacement"], doc["edit_summary"]
    counts = doc["counts"]
    require(query["query"] == args.old and query["also"] == [args.new]
            and query["regex"] is False and query["commit"] is None
            and isinstance(counts, list) and len(counts) == 2 and all(type(n) is int and n >= 0 for n in counts)
            and exact["confirmed_counts"] == counts and summary["old_count"] == counts[0]
            and exact["mismatch_count"] == exact["unavailable_count"] == 0, "receipt_mismatch")

    # A fully protected file is absent from written but can still contain OLD.
    kept = {line.rsplit(":", 1)[0] for line in query.get("keep_lines", []) + args.keep_line}
    allowed = set(written) | kept
    require(receipt["changed"] == written and isinstance(receipt["remaining"], list), "receipt_paths")
    previous = ""
    locations = []
    for group in receipt["remaining"]:
        require(isinstance(group, dict) and group.keys() == {"path", "positions"}, "receipt_group")
        path, positions = group["path"], group["positions"]
        require(path in allowed and path > previous and isinstance(positions, list) and positions, "receipt_group")
        previous = path
        last = [0, 0]
        for pair in positions:
            require(isinstance(pair, list) and len(pair) == 2 and all(type(n) is int and n > 0 for n in pair)
                    and pair > last, "receipt_position")
            last = pair
            locations.append(dict(path=path, line=pair[0], column=pair[1]))
    require(len(locations) == counts[0], "receipt_count")
    for key, full in (("changed_paths", written), ("old_locations", locations)):
        prefix = summary[key]
        require(isinstance(prefix, list) and full[:len(prefix)] == prefix
                and summary[key + "_truncated"] is (len(prefix) < len(full)), "receipt_prefix")
    return receipt


def execute(args, report):
    root = Path.cwd().resolve(strict=True)
    exe = validate(args, root)
    report["phase"] = "plan"
    plan = observe(exe, args, "plan", report)
    if args.receipt:
        require(plan.get("supports_receipt") is True, "receipt_unsupported")
    report["phase"] = "preflight"
    apply(root, args, plan, report)
    report["phase"] = "verify"
    doc = observe(exe, args, "verify", report)
    exact, summary = doc["replacement"], doc["edit_summary"]
    require(doc["verdict"] == exact["verdict"] == "passed" and exact["complete"] is True
            and not doc["issues"] and exact["verified_replacements"] == args.expect
            and exact["checked_files"] == plan["files_checked"]
            and summary["changed_path_count"] == len(args.write)
            and summary["protected_occurrences"] == plan["protected_occurrences"], "verify_mismatch")
    if args.receipt:
        report["verification"]["receipt"] = checked_receipt(args, doc, report["written"])
    report.update(verdict="passed", phase="done")


def brief_receipt(args, report):
    """Project only a successful, checked receipt. Keep failures intact."""
    verified = report["verification"]
    exact = verified["replacement"]
    return dict(schema_version=1, kind="edit_receipt", verdict=report["verdict"],
                baseline_id=report["baseline_id"], id=verified["id"], scope=args.scope,
                checked_files=exact["checked_files"], edits=exact["verified_replacements"],
                counts=verified["counts"], index_entries=verified["index_entries"]["verdict"],
                **verified["receipt"])


def main():
    args = arguments()
    report = dict(verdict="stopped", phase="arguments", reason=None, partial_path=None,
                  baseline_id=args.id, written=[])
    try:
        execute(args, report)
    except Stop as error:
        report["reason"] = str(error)
    except (OSError, ValueError, TypeError, KeyError, AttributeError, subprocess.SubprocessError,
            KeyboardInterrupt) as error:
        report["reason"] = type(error).__name__
    output = brief_receipt(args, report) if args.replace and report["verdict"] == "passed" else report
    print(json.dumps(output, ensure_ascii=True, separators=(",", ":")))
    return 0 if report["verdict"] == "passed" else 1


if __name__ == "__main__":
    sys.exit(main())
