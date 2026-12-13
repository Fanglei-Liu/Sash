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

## Strict working-tree reads across two builds

The [cross-version check](strict_recheck.py) runs a fresh two-term
`find` and a single `verify --expect-all absent,present --no-store`
per build. Both commands use the tracked scope. Each run restores eight
old names, saves a baseline in a new state directory and replaces the
eight names before verification. Times include CLI startup, Git, snapshot
I/O and pipe reads. They exclude fixture setup, edits and Python checks.

Build both revisions with the same release profile, target and flags,
keeping the first executable in a separate location.

```powershell
python -B evals/strict_recheck.py $baseline $candidate --pairs 20 --warmups 2 --sizes 48 768 --seed 417
```

The Windows x64 run on 2026-12-13 compared 0.5.0 (`9fa1bca`) with
0.6.0-dev. Both used Rust 1.100.1, x86_64-pc-windows-gnu and rust-lld.
The host ran Git 2.55.0.windows.3 and Python 3.9.7. Each size had two
warm-up pairs and 20 timed pairs on a warm filesystem. The order was
shuffled across sizes, with each build going first ten times per size.

| Files | Operation | 0.5.0 median ms | Dev median ms | 0.5.0 p95 ms | Dev p95 ms | Total time saved |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 48 | Find | 67.5 | 57.1 | 71.9 | 59.9 | 16.0% |
| 48 | Verify | 115.5 | 97.7 | 125.1 | 136.2 | 12.9% |
| 48 | Both | 182.9 | 155.0 | 195.5 | 194.6 | 14.0% |
| 768 | Find | 358.3 | 214.6 | 380.3 | 239.4 | 39.7% |
| 768 | Verify | 698.8 | 395.9 | 742.9 | 465.8 | 41.7% |
| 768 | Both | 1,057.2 | 618.9 | 1,108.7 | 670.2 | 41.0% |

The [raw timings and hashes](results/windows-0.6.0-dev-strict.json)
include warm-ups. The combined rows use each run's sum before computing
percentiles. Savings use summed durations over timed pairs. The smaller
case had two slower rechecks and an 8.8% increase in verification p95.
With 20 pairs, nearest-rank p95 is the second slowest observation.

Each build returned all expected paths, coordinates, text, content hashes,
counts and deltas. The responses agreed after removing only the top-level
IDs and timestamps. These two synthetic file sets share a single edit
pattern. Disk contention, different file sizes and cold caches can change
the trade-off. The experiment measures Sash CLI versions only.
