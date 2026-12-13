# Search comparison · Windows x64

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
