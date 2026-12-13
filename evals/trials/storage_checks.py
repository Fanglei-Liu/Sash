"""Exercise result publication, retention and expiry using only a temporary store."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def require(condition, message):
    if not condition:
        raise ValueError(message)


def exercise(exe, base):
    work, state = base / "workspace", base / "state"
    work.mkdir()
    records = state / "results-v1"
    env = dict(os.environ, SASH_STATE_DIR=str(state))
    notes = {}

    def invoke(*args, status=0):
        p = subprocess.run([exe, *args], cwd=work, env=env, stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=30)
        data = json.loads(p.stdout)
        require(p.returncode == status and data["cli_exit"] == status, "wrong CLI status")
        return data

    def save(marker):
        child = "import sys; sys.stdout.buffer.write(sys.argv[1].encode())"
        data = invoke("run", "--json", "--", sys.executable, "-I", "-S", "-B", "-c", child, marker)
        require(data["code"] == 0 and data["stdout"]["complete"] is True
                and data["stdout"]["preview"] == marker, "child output or status lost")
        return data

    def read(key, marker=None, error=None):
        data = invoke("output", key, "--stream", "stdout", "--json", status=3 if error else 0)
        if error:
            require(data["error"] == error and "hex" not in data, f"expected {error}")
        else:
            require(data["id"] == key and bytes.fromhex(data["hex"]) == marker.encode(),
                    "wrong stored output")

    # Fill the count budget with tiny copies of an actual record. Only the
    # oldest and newest IDs need real child processes. Keep all ages below TTL.
    first = save("first")["id"]
    oldest = records / f"{first}.json"
    template = json.loads(oldest.read_bytes())
    before = oldest.stat().st_mtime - 3600
    os.utime(oldest, (before, before))
    for i in range(127):
        template["id"] = f"R{i:024d}"
        with (records / (template["id"] + ".json")).open("x", encoding="utf8") as f:
            json.dump(template, f)
    sentinel = records / "unrelated.json"
    sentinel.write_bytes(b"keep")
    original = set(records.iterdir())
    require(len(original) == 129, "unexpected initial store")
    read(first, "first")

    if os.name == "nt":
        # The Windows file handle denies deletion. Pruning must fail and
        # publication must roll back without changing the child's exit code.
        with oldest.open("rb"):
            failed = save("still visible")
        reason = failed.get("storage_error", "")
        require(failed["id"] is None and (reason == "state_permission_denied"
                or reason.startswith("state_io:")), "an unpublishable record got an ID")
        require(set(records.iterdir()) == original, "failed save left a record or partial file")
        read(first, "first")
        notes["write_failure"] = (
            "A locked eviction target caused a Windows save error. The child exited 0, "
            "its preview survived, no ID was issued and publication rolled back.")

    last = save("last")["id"]
    latest = records / f"{last}.json"
    require(set(records.iterdir()) == (original - {oldest}) | {latest}
            and sentinel.read_bytes() == b"keep", "incorrect count-based eviction")
    read(first, error="result_not_found")
    read(template["id"], "first")
    read(last, "last")
    notes["quota"] = (
        "Publishing record 129 evicted only the oldest ID. Two retained IDs were readable "
        "and an unrelated file survived. This checked the count limit only.")

    # Backdate only the disposable record, leaving its filesystem mtime fresh.
    expired = json.loads(latest.read_bytes())
    expired["saved_at"] -= 24 * 60 * 60
    latest.write_text(json.dumps(expired), encoding="utf8")
    read(last, error="result_expired")
    require(not latest.exists(), "expired record was retained")
    read(last, error="result_not_found")
    notes["expiry"] = (
        "Backdating saved_at by 24 hours caused result_expired on read without another save. "
        "A second read returned result_not_found.")
    return notes


def check(exe: Path) -> dict:
    try:
        with tempfile.TemporaryDirectory(prefix="sash-store-") as folder:
            return exercise(exe.resolve(strict=True), Path(folder).resolve())
    except (OSError, subprocess.SubprocessError, LookupError, TypeError, AttributeError) as exc:
        raise ValueError(f"storage check failed: {exc}") from exc


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    print(json.dumps(check(parser.parse_args().exe), indent=2))
