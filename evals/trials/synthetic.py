"""SYNTHETIC ONLY. Exercise the protocol with invented numbers, never real results."""

import json
from pathlib import Path
import tempfile

import trial


def fixture(root, n=20):
    def marker(name):
        (root / name).write_text(f"SYNTHETIC TEST FIXTURE {name}\n", encoding="utf8")
        return name

    arms = {name: marker(name) for name in ("example", "native", "selected", "other")}
    shared = {k: marker(k) for k in ("source", "prompt", "checker")}
    tasks = [
        dict(
            id=f"synthetic-{i}", batch=str(i % 3), repo=f"synthetic-repo-{i % 5}",
            scenario=("rename" if i % 2 == 0 else "preserve"),
            brief=marker(f"brief-{i}"), kind="normal" if i < n * 3 // 5 else "edge",
            language="zh" if i % 2 else "en", cache="warm" if i % 4 < 2 else "cold",
            **shared,
        )
        for i in range(n)
    ]
    spec = dict(
        mode="synthetic", model="SYNTHETIC-NO-MODEL", host="synthetic", workflow="synthetic",
        seed=17, arms=arms, conditions=marker("conditions"), development_repos=[],
        candidate="example", native="native", preselected="selected",
        competitors=["selected", "other"], tasks=tasks,
        budget=dict(timeout_ms=10000, max_tokens=100, max_cost_microusd=0),
    )
    lock = trial.freeze(spec, root)
    rows = [
        dict(
            slot, sha256=lock["sha256"], session=f"synthetic-{slot['slot']}",
            status="ok", first_ok=True, used=True, violations=[],
            elapsed_ms={"example": 800, "selected": 1200, "native": 1500, "other": 1000}[slot["arm"]],
            cost_microusd=None, tokens=None,
        )
        for slot in lock["schedule"]
    ]
    return lock, rows


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="synthetic-") as folder:
        root = Path(folder)
        lock, rows = fixture(root)
        report = trial.report(lock, rows, root)
        print(json.dumps(dict(
            notice="SYNTHETIC ONLY. Invented values for checking the calculation.",
            tasks=report["tasks"], sessions=report["sessions"], primary_gate=report["primary_gate"],
            comparison=report["comparisons"]["other"], billing_complete=report["billing_complete"],
        ), indent=2))
