"""Run local executable checks and emit a partial, hash-bound regression receipt."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

import diagnosis_checks
import edge_checks
import lifecycle_checks
import link_checks
import process_checks
import search_checks
import storage_checks
from trial import REGRESSION_SUITE, REQUIRED_CHECKS


def encode(data):
    return (json.dumps(data, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf8")


def run(exe, suites):
    exe = exe.resolve(strict=True)
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    checks = {}
    for suite in suites:
        observations = suite.check(exe)
        if (not observations or not observations.keys() <= REQUIRED_CHECKS
                or observations.keys() & checks.keys()):
            raise ValueError("unknown, empty or repeated check group")
        for name, note in observations.items():
            if not isinstance(note, str) or not note.strip():
                raise ValueError("missing observation")
            checks[name] = dict(status="passed", observation=note)
    if hashlib.sha256(exe.read_bytes()).hexdigest() != digest:
        raise ValueError("executable changed during checks")
    evidence = encode(dict(suite=REGRESSION_SUITE, candidate_sha256=digest, checks=checks))
    receipt = dict(candidate_sha256=digest, cases=len(checks), failed=0,
                   undetermined_solvable=0, violations=[], evidence_file="checks.json",
                   evidence_sha256=hashlib.sha256(evidence).hexdigest(),
                   missing=sorted(REQUIRED_CHECKS - checks.keys()))
    return receipt, evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path, help="Trusted Sash executable to exercise")
    parser.add_argument("--with-pytest", action="store_true", help="Also run generated pytest cases")
    parser.add_argument("--with-rg", action="store_true", help="Exercise byte events and a concurrent writer")
    parser.add_argument("--with-links", action="store_true", help="Create temporary filesystem links")
    parser.add_argument("--output", type=Path, help="Create a new directory for both JSON files")
    args = parser.parse_args()
    if args.output and args.output.exists():
        parser.error("output directory already exists")
    suites = [search_checks, process_checks, storage_checks]
    if sys.platform == "win32":
        suites.append(lifecycle_checks)
    if args.with_rg:
        suites.append(edge_checks)
    if args.with_links:
        suites.append(link_checks)
    if args.with_pytest:
        suites.append(diagnosis_checks)
    receipt, evidence = run(args.exe, suites)
    if args.output:
        args.output.mkdir()
        (args.output / receipt["evidence_file"]).write_bytes(evidence)
        (args.output / "receipt.json").write_bytes(encode(receipt))
    sys.stdout.buffer.write(encode(receipt))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as exc:
        sys.exit(f"Candidate checks aborted: {exc}")
