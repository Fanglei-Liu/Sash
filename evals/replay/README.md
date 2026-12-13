# Scripted edits on real repositories

This is a public development workload. The source text and identifiers
come from real projects. We designed the edits, including the mistakes.
None of the rows is a model session, an independent historical issue or a
held-out task.

## Reproduce

Use a Sash clone containing [v0.5.0](https://github.com/Fanglei-Liu/Sash/tree/9fa1bca5be98216548fb576cbd8525a0bf714b84)
and a local Git repository containing the pinned
[paper-preflight tree](https://github.com/Fanglei-Liu/paper-preflight/tree/9e151c71674b906f6970897db06f759953196fcb).
Python 3.9+, Git, ripgrep and a Sash binary with `--expect-all` are required.
To prepare a fresh bare repository outside the Sash clone and run on Windows:

```powershell
git init --bare ../paper-replay.git
git -C ../paper-replay.git fetch --depth=1 --no-tags https://github.com/Fanglei-Liu/paper-preflight.git 9e151c71674b906f6970897db06f759953196fcb
python -B evals/replay/test_replay.py
python -B evals/replay/run.py --paper ../paper-replay.git --sash target/release/sash.exe
```

The harness reads local regular blobs, verifies their Git IDs and materializes
two fresh temporary working trees. It excludes one GIF from paper-preflight.
It does not check out or run either project's code. The optional
`--reference PATH` includes another Sash build in the paired schedule.
Use `--sash-only` to skip the two external controls. Standard output is a
single JSON document. An unexpected command result or mismatch aborts the
experiment. Treat a failed run as a failure, even if no timing file is emitted.

## Task and scoring

- For each of [twenty term pairs](fixtures.py), locate all occurrences,
  apply the identical edit and check that the old name disappeared and
  the new one exists. The independent byte oracle compares path, line,
  term, multiplicity, missing paths and each verdict. Sash must also report
  full file accounting, the saved baseline, confirmed counts and exit status.
- Twelve routine cases replace all references. Eight edge cases leave a
  reference, delete a tracked file, combine both or remove the old term
  without adding its replacement. The two worktrees contain only tracked
  UTF-8 text. No process changes files during an observation.
- [Control commands](controls.py) combine two literal patterns and run
  `git ls-files --deleted` concurrently with each search. This is sufficient
  for missing paths in these controlled fixtures. The ripgrep arm includes
  hidden and ignored paths except Git metadata. It relies on the fixture's
  exact membership. Sash performs a content reread and final enumeration on
  verification and returns evidence beyond what this shared task requires.
- Each task has three repeats, interleaved by seeded shuffle within its
  repository. The p95 uses nearest rank. Timings combine both observations
  including command startup, output capture, parsing and deriving verdicts.
  They exclude the patch, restoration, independent grading and original
  repository setup. Files are warm and CLI processes are new each time.
  These small samples do not estimate agent throughput or a population p95.

## Windows x64 baseline · 2026-12-13

Sash 0.5.0 from the public release, Git 2.55.0.windows.3, ripgrep 15.2.0
and Python 3.9.7. All 180 scripted runs satisfied the checks. Each cell is
the median combined time in milliseconds. See [all rows](../results/windows-0.5.0-replay.json).

| Repository and group | Tasks | git grep + index | rg + index | Sash |
| --- | ---: | ---: | ---: | ---: |
| paper-preflight, 772 files, routine | 6 | 219.9 | 155.9 | 1414.8 |
| paper-preflight, edge | 4 | 224.0 | 153.7 | 1441.0 |
| Sash, 72 files, routine | 6 | 100.5 | 76.1 | 255.7 |
| Sash, edge | 4 | 98.5 | 75.5 | 244.9 |

The fastest control here was ripgrep plus a Git inventory. The gap widens
on the larger tree. Profile the filesystem operations before introducing
an index. Keep the original results available for future comparisons.
