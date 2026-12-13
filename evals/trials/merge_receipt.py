"""Merge reviewed link and host observations for one executable, entirely offline.

python -B merge_receipt.py SASH receipt.json links.json host.json --output NEW_DIR
Keep the original files for audit. This checks identity and coverage.
Observation content still needs independent review. No binary runs here.
"""

import argparse
import hashlib
import json
from pathlib import Path, PureWindowsPath
import sys

from trial import REGRESSION_SUITE, REQUIRED_CHECKS, integer, label, local_file, require, unique_keys


LINKS = {"junction", "symlink"}
HOST = {"host_truncation"}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def encode(data):
    return (json.dumps(data, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def read(path, candidate):
    raw = path.read_bytes()
    data = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=unique_keys)
    require(isinstance(data, dict) and data.get("candidate_sha256") == candidate,
            "different candidate executable")
    return data, sha(raw)


def coverage(data, required, items):
    require(isinstance(items, dict) and items and items.keys() <= required,
            "empty or unknown checks")
    if "missing" in data:
        missing = data["missing"]
        require(isinstance(missing, list) and all(map(label, missing))
                and sorted(missing) == sorted(required - items.keys()), "wrong missing list")
    if "cases" in data:
        require(integer(data["cases"]) and data["cases"] == len(items), "wrong case count")


def merge(exe: Path, receipt: Path, supplements, output: Path) -> dict:
    candidate = sha(exe.read_bytes())
    original, receipt_sha = read(receipt, candidate)
    name = original.get("evidence_file")
    require(label(name) and not PureWindowsPath(name).anchor and ":" not in name
            and ".." not in PureWindowsPath(name).parts, "unsafe evidence path")
    evidence, evidence_sha = read(local_file(receipt.parent, name), candidate)
    require(evidence_sha == original.get("evidence_sha256"), "wrong evidence digest")
    require(evidence.get("suite") == REGRESSION_SUITE, "wrong regression suite")
    checks = evidence.get("checks")
    coverage(original, REQUIRED_CHECKS, checks)
    require(all(key in original for key in ("cases", "failed", "undetermined_solvable", "violations")),
            "missing receipt fields")
    sources = dict(receipt_sha256=receipt_sha, evidence_sha256=evidence_sha, supplements=[])
    counts = dict(failed=0, undetermined_solvable=0)
    violations = []

    def retain_failures(items, *summaries):
        for item in items.values():
            require(isinstance(item, dict) and label(item.get("status")), "invalid check status")
            if item["status"] == "passed":
                require(label(item.get("observation")), "missing passing observation")
        for key in counts:
            values = [summary.get(key, 0) for summary in summaries]
            require(all(map(integer, values)), "invalid failure count")
            counts[key] += max(*values, sum(item["status"] == key for item in items.values()))
        for source in (*summaries, *items.values()):
            events = source.get("violations", [])
            require(isinstance(events, list), "invalid violations")
            violations.extend(events)

    retain_failures(checks, original, evidence)
    for path in supplements:
        extra, digest = read(path, candidate)
        items = extra.get("observations")
        coverage(extra, HOST if isinstance(items, dict) and items.keys() <= HOST else LINKS, items)
        require(not checks.keys() & items.keys(), "duplicate or conflicting observation")
        # link_checks.py emits strings. A structured check can record a failure.
        additions = {key: dict(status="passed", observation=value) if isinstance(value, str) else value
                     for key, value in items.items()}
        retain_failures(additions, extra)
        checks.update(additions)
        sources["supplements"].append(dict(sha256=digest, checks=sorted(additions)))

    require(candidate == sha(exe.read_bytes()), "executable changed during review")
    bundle = encode(dict(suite=REGRESSION_SUITE, candidate_sha256=candidate, checks=checks,
                         sources=sources))
    result = dict(candidate_sha256=candidate, cases=len(checks), violations=violations,
                  evidence_file="observations.json", evidence_sha256=sha(bundle),
                  missing=sorted(REQUIRED_CHECKS - checks.keys()), **counts)
    require(".." not in output.parts, "unsafe output path")
    output.mkdir()
    for filename, data in (("observations.json", bundle), ("reviewed.json", encode(result))):
        with (output / filename).open("xb") as stream:
            stream.write(data)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("supplements", nargs="+", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(merge(args.exe, args.receipt, args.supplements, args.output), indent=2))
    except (OSError, ValueError, KeyError, TypeError) as exc:
        sys.exit(f"Review aborted: {exc}")
