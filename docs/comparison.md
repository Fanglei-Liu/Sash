# Search comparison · Windows x64

## Clean rename with file discovery

**For quick lookups in ordinary text, ripgrep was the fastest tool here.**
On 2026-12-14 the [rename check](../evals/rename_control.py) ran eight
measured rounds per size with the Windows 0.6.0 release, Git 2.55.0.windows.3,
ripgrep 15.2.0 and Python 3.9.7. Each cell shows the median combined time
of two calls in milliseconds. All four workflows returned the eight
expected paths, lines and texts both before and after the edit.

| Workflow | 48 files | 768 files | Median bytes at 768 files |
| --- | ---: | ---: | ---: |
| ripgrep twice | 43.93 | 106.40 | 738 |
| Git grep twice | 71.16 | 184.26 | 706 |
| Sash directory find then verify | 52.63 | 370.09 | 5,401 |
| Sash tracked find then verify | 153.93 | 614.29 | 5,397 |

Every source file in the synthetic checkout was tracked, readable UTF-8
and eligible in all four modes. The runner changed eight lines in eight
files, from `OLD_FLAG` to `NEW_FLAG`. Each command searched for both names.
The two conventional searches rediscovered files and returned matching lines
each time. Sash also persisted the original result, compared file contents,
rechecked membership and evaluated both assertions against one observation.
Its extra checks had a cost even though every file was valid here.

The timer includes discovery, fresh process startup, capturing stdout
and parsing matches. It excludes fixture creation, rewriting files and
grading against the known answer. Two warmup rounds preceded the measured
rounds. Each tool occupied each position twice. See the
[rounds, timings and build hash](../evals/results/windows-0.6.0-rename.json).

These runs measure a clean edit. They do not price a false conclusion
or a model retry. A missing file or invalid byte sequence changes which
evidence is sufficient. See [first-call evidence](#first-call-evidence)
for that separate question with the candidate names supplied.

## Literal location checks

On 2026-12-13, the Sash 0.1.0 release build, Git 2.55.0.windows.3 and
ripgrep 15.2.0 ran the [same synthetic fixtures](../evals/README.md)
on Windows with Python 3.9.7. The adapters supplied the same declared
candidate names and encodings. The empty case ran no baseline search.
See the [recorded process exits](../evals/results/windows-0.1.0.json).

| Check | Git grep | ripgrep | Sash |
| --- | --- | --- | --- |
| Routine locations | 12/12 | 12/12 | 12/12 |
| Edge locations with candidates | 7/7 | 7/7 | 7/7 |
| Empty tracked scope | Adapter stopped | Adapter stopped | Unknown on recheck |
| Invalid UTF-8, no hit | Exit 1 | Exit 1 | Unknown on recheck |
| Tracked file removed after finding a match | Exit 1 | Exit 2 | Unknown on recheck |
| Another hit survives a deletion | Exit 0 | Exit 2 | Failed assertion and explicit gap |

The last three rows show the recheck. A search process exit and an assertion
exit have different meanings. Both baselines found all expected locations
in these cases. For example, ripgrep reported the missing path while
preserving a hit. To decide whether the rename was complete a caller also
needs scope, decoding policy and the prior observation. Sash carries these
forward under one ID.

Sash passed 12 routine and 8 edge cases including its own byte, context,
pagination, gap and verdict checks. We have no held-out model runs or
time-per-correct-task data. This public development set cannot establish
a performance ranking.

## 0.4.0 regression check

On 2026-12-13 the Windows x64 0.4.0 release candidate passed the same 20
cases using the Git, ripgrep and Python versions above. The JSON output of
`python -B evals/run.py --sash target/release/sash.exe --json` reproduced the
existing [exit records](../evals/results/windows-0.1.0.json) byte for byte.
These cases cover literal searches. Additional checks for multi-pattern
queries, ambiguous UTF-16 and pinned Git trees live in the
[verification tests](../tests/verification.rs) and
[Git fixture](../scripts/changes-smoke.py). The [paired trial protocol](../evals/trials/README.md)
requires separate observations of real agent sessions.

## First-call evidence

On 2026-12-14, the [first-call check](../evals/first_call.py) ran the
released Windows x64 Sash 0.6.0 executable, Git 2.55.0.windows.3, ripgrep
15.2.0 and Python 3.9.7. The question was which named files still contained
a literal and which could not be checked as UTF-8. A match inside an invalid
document was outside the requested definition. See the
[measurements and tool versions](../evals/results/windows-0.6.0-first-call.json).

| Command | Routine exact | Routine ms | After edits exact | With validation | After edits ms, first / final | After edits bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Git grep | 12/12 | 30.87 | 3/8 | 8/8 | 31.33 / 31.84 | 12 |
| ripgrep | 12/12 | 12.59 | 5/8 | 8/8 | 16.22 / 16.51 | 13 |
| Sash find | 12/12 | 10.41 | 8/8 | 8/8 | 10.55 / 10.55 | 625 |
| Python script | 12/12 | 33.55 | 8/8 | 8/8 | 33.51 / 33.51 | 41 |

The routine tasks use the 12 public fixtures at their final state with
valid readable text guaranteed. The eight additional tasks share the same
two tracked paths and search term. They vary content, missing files and
invalid UTF-8. Both the matching and unchecked path sets must match the
handwritten answer. Each tool gets the same candidate list in advance.
File discovery, fixture setup and grading are outside the clock.

Git and ripgrep use literal byte searches with NUL-delimited file names.
The adapter credits paths reported on stderr as gaps. For the eight
unrestricted cases it then attempts to read and strictly decode both files
in the driver, discarding any hits in invalid files. This adds no process
and performs no second search. The Python control searches and validates
in one process. Sash uses directory scope, literal path filters, zero
context and no saved state.

**Why checking the output matters.** A missing tracked file, an invalid
file and a clean edit all produced identical empty Git output and exit 1.
Ripgrep distinguished the missing file. Both byte searches returned the
same matching path for a valid occurrence and a byte match inside an invalid
file. Identical raw responses for different answers affected eight Git
and six ripgrep cases. A reader cannot resolve those pairs from the command
response alone. An exact answer in one case can still be ambiguous.
Different responses alone also prove little since they can include timestamps.

Times and combined stdout and stderr bytes are medians over four timed
rounds per case after one warmup. Every command ran in a fresh process
on a warm filesystem. Each tool occupied each position once. Timing includes
launch, output capture, parsing and any indicated validation. The larger
Sash reply also returns counts, coordinates and coverage details. Tiny files
favor low startup costs. These results cannot establish repository-scale
throughput, model retries or a Windows versus macOS task-time difference.

## Exact replacement and staged entries

**The faster option changed with the number of files.** For a fixed
UTF-8 rename, Sash 0.8.0 took 9.5% less total time than a ready-made
Python helper at 48 files. At 768 files the helper finished in less than
half the time. Both found the eight edit sites and rejected three types
of mistakes that leave literal counts unchanged.

| Files | Python median ms | Sash median ms | Python p95 ms | Sash p95 ms | Faster Sash pairs |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 48 | 172.5 | 156.4 | 182.0 | 161.9 | 20/20 |
| 768 | 275.9 | 621.1 | 298.3 | 693.5 | 0/20 |

On 2026-12-14 we ran the [published Windows x64 executable](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.8.0)
with Git 2.55.0.windows.3 and Python 3.9.7. The same Git directory came
first on PATH. Both workflows started two processes in a temporary
checkout. The helper used `python -I -S -B` with the task literals built
in. Sash used `--scope working --compact`, then `--exact-replacement
--same-index --compact`. The timer covers both calls, excluding edits,
grading and the cost of writing the helper. The two replies together
used 584 and 586 bytes for Python, and 2,441 and 2,445 bytes for Sash,
respectively. These are raw stdout bytes.

The helper assumes a static checkout with readable regular files.
Sash does extra work to check for changes during verification, detect
path and encoding problems and keep results for later. The experiment
cannot isolate the cost of any one safeguard. It also leaves open
whether an agent would choose either workflow or need fewer attempts.
See the [procedure](../evals/README.md#exact-replacement-control) and
[all timed pairs and warmups](../evals/results/windows-0.8.0-exact.json).
