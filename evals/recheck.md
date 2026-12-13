# Checking both sides of one edit

Two separate checks can observe different workspace states and repeat
the same file reads. This experiment measures the cost of asking Sash to
evaluate both conditions against the same observation interval.

```powershell
cargo build --release --locked
python -B evals/paired_recheck.py target/release/sash.exe
```

The [harness](paired_recheck.py) creates 48 UTF-8 files with ASCII and
Chinese paths in a temporary repository, captures one baseline per scope,
then changes eight files. Each request must report all 48 files read,
zero confirmed old names, eight new names and both conditions passing.
The comparison uses a single optimized 0.5.0-dev binary.

- Separate calls use `--pattern 0 --expect absent` then `--pattern 1 --expect present`.
- A combined call uses `--expect-all absent,present`. It returns numeric
  deltas for each pattern without repeating the changed path lists.
- Both use the same pre-edit ID, `--no-store` and `--json`. The clock includes
  process startup and pipe reads. It excludes setup, editing, the original
  search and the Python checks. No tools stay resident between calls.

## Windows x64 · 2026-12-13

Git 2.55.0.windows.3, Windows GNU build with rust-lld, Python 3.9.7.
Each scope had three warm-up pairs and twenty timed pairs. Each arm ran
first ten times per scope. Times in milliseconds are rounded to one decimal.
Savings are based on the sum of the unrounded durations for each arm.

| Scope | Separate median | Combined median | Separate p95 | Combined p95 | Time saved |
| --- | ---: | ---: | ---: | ---: | ---: |
| Tracked | 212.5 | 106.8 | 218.0 | 111.8 | 49.3% |
| Directory | 63.0 | 31.9 | 66.1 | 34.3 | 49.3% |

[Per-pair observations and hashes](results/windows-0.5.0-dev-recheck.json)
include all warm-ups. The combined call finished sooner in every timed
pair on this machine. This is one synthetic task on a warm filesystem.
It cannot establish a speedup for another tool, a cold checkout, an
MCP client or a complete model session.
