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
per build. Both commands use the tracked scope by default. Each run restores
eight old names, saves a baseline in a new state directory and replaces
the eight names before verification. Times include CLI startup, Git, snapshot
I/O and pipe reads. They exclude fixture setup, edits and Python checks.

Build both revisions with the same release profile, target and flags,
keeping the first executable in a separate location.

```powershell
python -B evals/strict_recheck.py $baseline $candidate --pairs 20 --warmups 2 --sizes 48 768 --seed 417
python -B evals/strict_recheck.py $baseline $candidate --scope working --pairs 20 --warmups 2 --sizes 48 768 --seed 417
```

Use `--scope working` to leave four of the eight edited files untracked.
The other four remain in the index. An extra file contains both names
and is ignored through `.git/info/exclude`. It contributes neither files
nor bytes to the reported size. The harness checks Git membership before
timing, then checks the ordered hits, exact content hashes and both
assertions against the same eight expected changes in either scope.
Each report records the scope and number of untracked edits.

### Tracked results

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

### Working results

The working scope includes tracked and non-ignored new files. The
0.7.0 build started Git separately for each set. The new build uses
`git ls-files -z --stage -t --cached --others --exclude-standard`. A
successful search followed by verification needs three listings, so this
saves three Git launches. A failed combined listing can still return
tracked evidence with an explicit gap.

On 2026-12-14 both local builds used Rust 1.100.1 for
x86_64-pc-windows-gnu with rust-lld, Git 2.55.0.windows.3 and Python 3.9.7.
These are development binaries. Use the command above with
`--scope working --pairs 20 --warmups 2 --sizes 48 768 --seed 417`.

| Files | 0.7.0 median ms | New median ms | 0.7.0 p95 ms | New p95 ms | Total time saved |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 255.1 | 159.7 | 267.4 | 170.6 | 36.8% |
| 768 | 737.5 | 621.3 | 810.7 | 715.2 | 14.6% |

Each row includes both search and verification. The new build was
faster in 20 of 20 pairs at 48 files and 19 of 20 at 768.
The [raw results](results/windows-0.7.0-dev-working.json)
include every pair and the normalized evidence digests. Larger trees
spend more time reading files, which still get two reads during
verification. The result applies to this CLI workload on a warm filesystem.
It cannot establish an agent's time per correct task.

An [earlier run](results/windows-0.7.0-dev-working-initial.json) before
the fallback for malformed tagged records showed similar total savings
of 36.6% and 15.1%. Absolute timings varied across the two runs.

### Windows release builds

On 2026-12-14 we repeated the working-scope run with the downloaded
Windows x64 [0.7.0](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.7.0)
and [0.8.0](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.8.0)
executables. Both used the MSVC target. We verified their provenance
and used the same flags, sizes, warmups, pair count and seed as above.

| Files | 0.7.0 median ms | 0.8.0 median ms | 0.7.0 p95 ms | 0.8.0 p95 ms | Total time saved |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 250.6 | 157.3 | 271.4 | 160.4 | 37.7% |
| 768 | 703.9 | 611.5 | 743.3 | 645.0 | 13.1% |

The new executable was faster in all 20 measured pairs at both sizes.
The [records](results/windows-0.8.0-working.json) contain the executable
hashes and evidence digests. This check asserts absence and presence.
See the [separate experiment](../docs/comparison.md#exact-replacement-and-staged-entries)
for byte-for-byte edits and staged entries.

### Checking a Git path once before reading

In the pre-change code the Git inventory checked each path component,
then the reader checked every component again. The new code opens a
validated path in the same worker. The check on the open file remains,
as do the second content read and the final inventory during verification.
When the candidate count exceeds the limit, the original two phases
still determine which paths qualify. Neither method provides a
transactional snapshot or protection against hostile concurrent writers.

On 2026-12-14 we built both revisions with the same local Windows GNU
toolchain and release profile. The baseline was the 0.8.0 code. With
the working command and seed 417 above, each size had 2 warmups and
20 measured pairs. Ordered hits, bytes, counts and assertions agreed.

| Files | Before median ms | After median ms | Before p95 ms | After p95 ms | Total time saved |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 156.4 | 146.2 | 162.6 | 151.3 | 6.5% |
| 768 | 609.5 | 503.4 | 661.5 | 554.2 | 17.7% |

The new build won all [40 measured pairs](results/windows-0.8.0-dev-paths.json).
A [separate build with seed 651](results/windows-0.8.0-dev-paths-repeat.json)
won 17/20 and 20/20, saving 6.5% and 16.9% respectively. These
development timings measure the same presence and absence assertions.
They do not measure the gap to a specialized static helper.

### Repeating the path check with release binaries

On 2026-12-14 we repeated the same working-scope comparison with the
downloaded Windows x64 MSVC builds. Each size had two warmups and
20 measured pairs, with seed 417. The [raw data](results/windows-0.9.0-working.json)
include hashes of both executables and of the normalized evidence.

| Files | 0.8.0 median ms | 0.9.0 median ms | 0.8.0 p95 ms | 0.9.0 p95 ms | Total time saved | Faster 0.9.0 pairs |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 159.7 | 153.4 | 170.1 | 164.2 | 4.2% | 19/20 |
| 768 | 637.5 | 526.6 | 738.4 | 578.6 | 18.7% | 20/20 |

The comparison includes all changes between the two releases. Use the
local build comparison above to isolate the path change. Each clock
covers the find and verification commands and excludes the edit.

### Checking the file name on the read handle

On 2026-12-14 we compared a local Windows GNU release build of 0.9.0
with two development builds. Both kept the root, ancestor and leaf
checks. For eligible Git paths the reader now checks the normalized
name on the same open file it will read. The second content check and
the final Git inventory still run independently. The second build
includes a regression test that reuses a path after opening it and a
small cleanup of the enumeration callback.

The working-scope procedure above ran two warmups and 20 measured
pairs per size and seed. Both builds produced the same normalized
evidence as the 0.9.0 release check.

| Seed | Files | Before median ms | After median ms | Before p95 ms | After p95 ms | Total time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [417](results/windows-0.9.0-dev-handle-417.json) | 48 | 150.7 | 146.7 | 157.0 | 175.0 | −1.6% | 14/20 |
| 417 | 768 | 513.7 | 460.3 | 591.6 | 543.7 | 10.1% | 19/20 |
| [651](results/windows-0.9.0-dev-handle-651.json) | 48 | 151.0 | 147.3 | 161.3 | 159.1 | 2.4% | 17/20 |
| 651 | 768 | 533.5 | 461.9 | 595.7 | 553.8 | 11.3% | 20/20 |

The 48-file results were mixed. In the first run the tail got slower
and total time increased despite a lower median. At 768 files both runs
saved time. These measurements cover the local CLI on a warm filesystem.

### Checking the leaf before reading

We compared 0.11.0 and a development build on 2026-12-14, both built
locally with the Windows GNU release profile. For verbatim drive paths
the reader now checks the last component on the open handle. It opens
the leaf with `FILE_FLAG_OPEN_REPARSE_POINT` and checks for reparse
points before reading. Each path still gets its own ancestor checks.
The verification step reopens the files and checks Git membership and
spelling again. This does not protect against hostile concurrent changes.

Each working-scope run used two warmups and 20 pairs per size. Ordered
hits, file hashes, counts and the two assertions agreed across both builds.
The median and p95 columns cover the two fresh CLI calls together. The
percentage compares sums across all timed attempts.

| Seed | Files | Before median ms | After median ms | Before p95 ms | After p95 ms | Total time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [417](results/windows-0.11.0-dev-leaf-417.json) | 48 | 143.0 | 139.0 | 149.7 | 153.0 | −1.0% | 16/20 |
| 417 | 768 | 447.2 | 385.3 | 483.4 | 403.2 | 14.4% | 20/20 |
| [651](results/windows-0.11.0-dev-leaf-651.json) | 48 | 142.4 | 138.9 | 150.1 | 144.4 | 1.2% | 17/20 |
| 651 | 768 | 448.6 | 388.9 | 509.6 | 449.6 | 13.4% | 19/20 |

The candidate won 39 of the 40 large pairs. The small fixture had a
lower median in both runs but a higher total and p95 with seed 417.
These are two orderings of the same fixtures. Editing time, model
decisions, cold filesystem performance and independent agent tasks
remain outside this measurement.

### 0.11.1 release binaries

We repeated the working-scope procedure with the two Windows x64
downloads on 2026-12-14. Each size had two warmup pairs and 20 measured
pairs with seed 417. The [raw data](results/windows-0.11.1-working.json)
include both executable hashes. The normalized evidence agreed with
the development measurements at each size.

| Files | 0.11.0 median ms | 0.11.1 median ms | 0.11.0 p95 ms | 0.11.1 p95 ms | Total time saved | Faster pairs |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 144.28 | 140.44 | 157.60 | 143.17 | 4.01% | 19/20 |
| 768 | 451.67 | 389.11 | 526.59 | 410.28 | 15.67% | 20/20 |

These timings cover search and two presence conditions in fresh CLI
processes. The comparison includes all changes between the releases.
In the [separate exact replacement check](../docs/comparison.md#exact-replacement-and-staged-entries)
the faster option depended on tree size. See the
[55 fixed checks](trials/README.md#windows-0111-receipt) for the scope
and encoding cases outside this timing fixture.

### Checking the final Git inventory without reading content

On 2026-12-14 we built 0.11.1 and the proposed change locally with
the same Windows GNU release profile. Both ran the working-scope
procedure above. At each size and seed we discarded two warmup
pairs and kept all 20 timed pairs. The hashes of normalized evidence
matched the published 0.11.1 run.

The final inventory now asks for metadata with zero data access on
eligible Windows drive paths. It checks the leaf type and exact file
name on one handle. It still checks the ancestors for each path,
reads the contents independently a second time before this inventory
and obtains a fresh Git listing. This does not cache directory names.
Changing only the case of a file can leave its bytes identical.

| Seed | Files | Verify median before ms | Verify median after ms | Verify time saved | Find + verify time saved | Faster pairs overall |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [417](results/windows-0.11.1-dev-inventory-417.json) | 48 | 65.48 | 63.92 | 2.23% | 1.06% | 13/20 |
| 417 | 768 | 247.94 | 224.58 | 7.94% | 5.66% | 16/20 |
| [651](results/windows-0.11.1-dev-inventory-651.json) | 48 | 64.37 | 63.61 | 1.39% | 1.04% | 14/20 |
| 651 | 768 | 246.39 | 224.28 | 8.94% | 7.10% | 19/20 |

Savings compare sums across timed pairs. The 48-file difference is
small. At seed 651 the combined p95 increased from 103.93 to 105.09 ms.
These are repeated measurements of two synthetic fixtures on a warm
filesystem. Compare within each run. Host conditions and absolute
times differ from the earlier release check.

### 0.12.0 release binaries

On 2026-12-14 we repeated the [working-scope comparison](results/windows-0.12.0-working.json)
with Windows x64 release downloads, seed 417, two warmups and 20
measured pairs per size. Normalized outcomes matched the previous
release comparison. Sums include fresh find and verify processes.

| Files | 0.11.1 median ms | 0.12.0 median ms | 0.11.1 p95 ms | 0.12.0 p95 ms | Total time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 133.03 | 130.53 | 149.49 | 146.49 | 0.29% | 8/20 |
| 768 | 462.66 | 431.56 | 507.23 | 516.02 | 4.37% | 18/20 |

The small change at 48 files is inconclusive. At 768 files verification
time fell by 6.53% in total while the combined p95 increased.

We also ran a separate [static UTF-8 comparison](results/windows-0.12.0-exact.json)
using [exact_control.py](exact_control.py) with the same pair counts and seed.
Both arms checked a literal edit and the staged entries. The Python
helper reads a static inventory once per call. Sash also checks for
concurrent changes. The sign below compares the sum of both calls per
pair with Python. Editing and grading were outside the timer.

| Files | Python + Git median ms | Sash median ms | Python + Git p95 ms | Sash p95 ms | Total time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 146.70 | 104.46 | 167.20 | 117.36 | 28.94% | 20/20 |
| 768 | 243.78 | 363.82 | 266.19 | 435.51 | −51.12% | 0/20 |

The larger static task remains a weakness. These are scripted fixtures
on one machine. Compare times within each table only.

## Reusing decoded text

On 2026-12-14 we compared [6df9308](https://github.com/Fanglei-Liu/Sash/commit/6df93084bfd1d4c5e27f839c882d392516a805b8)
with the change to reuse one validated input per file. Both Windows
x64 GNU builds used Rust 1.100.1, rust-lld and the locked release profile.
Git was 2.55.0.windows.3 and Python was 3.9.7.

The [two comparisons](README.md#decoding-during-saved-edits) each ran
twice. The table pools the timed pairs from seeds 417 and 651. Each arm
ran first in half the pairs per row. Values cover search plus recheck.
Savings use the sums of unrounded durations. Medians and nearest-rank
p95 are in milliseconds. All responses matched after excluding IDs
and timestamps.

| Input and check | Earlier median | Reuse median | Earlier p95 | Reuse p95 | Time saved | Faster pairs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GBK, exact | 459.2 | 365.7 | 495.7 | 400.5 | 20.46% | 20/20 |
| UTF-16, exact | 356.2 | 307.6 | 384.1 | 331.0 | 13.30% | 20/20 |
| UTF-8, exact | 280.2 | 247.9 | 291.2 | 264.4 | 11.88% | 20/20 |
| 48 small files, presence | 128.2 | 126.6 | 138.7 | 133.2 | 1.26% | 25/40 |
| 768 small files, presence | 434.1 | 430.5 | 478.8 | 449.7 | 1.93% | 23/40 |

For the eight large files per encoding the improvement held in
[run 417](results/windows-dev-encoded-417.json) and
[run 651](results/windows-dev-encoded-651.json). Each contains OLD and
requires a projection on both calls. For many small files the difference
was small and individual pairs often reversed in
[control 417](results/windows-dev-decoding-working-417.json) and
[control 651](results/windows-dev-decoding-working-651.json).
These comparisons use two builds of Sash on the same synthetic files.
They cannot establish an advantage over other tools or faster agent sessions.
