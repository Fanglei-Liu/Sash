# Sash CLI checks

[简体中文](README.zh-CN.md) · [Agent trials](trials/README.md) · [Historical measurements](measurements.md)

Use these checks to reproduce a search result, investigate an edit verdict or
verify that a caller can retrieve saved output. Each check uses synthetic files
in temporary directories.

For complete agent sessions, see the [Windows study for the 1.0 release](../docs/benchmarks/windows-1.0.md).
It measured Sash 0.38.1. To plan a new study, follow the
[paired trial protocol](trials/README.md).

## Run the checks

From the source root, use Git, Python 3.9+ and a [source build](../docs/install.md).
You can skip the build and substitute the path to a trusted Sash executable.
The scripts run offline with the Python standard library. If ripgrep is on
`PATH`, the search runner also checks its results.

```powershell
cargo build --locked --bin sash
python -B evals/run.py --sash target/debug/sash.exe
python -B evals/exact_faults.py target/debug/sash.exe
python -B evals/output_pages.py target/debug/sash.exe --check
```

On Linux and macOS, use `python3` and `target/debug/sash`. Expect each command
to exit 0. Check the last lines of each script's output.

| Script | Expected result |
| --- | --- |
| [run.py](run.py) | `normal: 12/12 cases passed` and `edge: 8/8 cases passed`. A missing `rg` is reported as a skip. |
| [exact_faults.py](exact_faults.py) | `PASS` for the clean edit and three deliberately introduced faults. |
| [output_pages.py](output_pages.py) | `missing_navigation_checks 0`. Reading stdout and stderr pages never reruns the child. |

## What gets checked

[Twenty hand-labelled cases](cases.py) cover tracked and untracked paths,
ignore rules, UTF-8 and GBK, line endings, repeated matches and incomplete
reads. Git lists the candidates. The runner groups them by encoding, supplies
literal paths to Git and ripgrep, and converts byte positions to one-based
Unicode columns before checking every path, line and column.

For Sash, the runner also checks source byte ranges, context, coverage,
issue paths, totals, pagination and exit codes. It verifies edits including
a same-size rewrite with the original timestamp restored. It reads the
original second page twice after verification to check snapshot stability.

### Interpreting results

Append `--json` to the `run.py` command to find a failing case and inspect
individual exits. The runner exits 1 when a check fails. An expected nonzero
exit from a child can still pass the test. For `verify --expect absent` the
[verdict](../docs/adr/0001-evidence.md) depends on the evidence available.

| Evidence | Verdict | Sash exit |
| --- | --- | ---: |
| At least one match remains, even with unread files | `failed` | 1 |
| No match observed, but coverage is incomplete or the scope is empty | `unknown` | 2 |
| Complete coverage and no remaining match | `passed` | 0 |

Git and ripgrep report one list for the initial search and another for each
recheck. Exits within a list follow encoding order (`gbk`, then `utf-8`).
An empty list means there were no candidates to search. A missing file
can produce a ripgrep error alongside valid hits.

## Exact edit faults

The [48-file check](exact_faults.py) starts with a valid replacement. It
changes an unrelated line ending, moves one match and stages an intended
edit, one fault at a time. The literal counts stay the same. The first two
faults must fail the byte check. The last must fail the index check.
Verification must preserve the actual staged entries in every case.

## Reproduce a specific measurement

The [measurement notes](measurements.md) identify each build, input, command
and timing boundary. Compare timings within a run. These local checks do
not measure agent success rates or end-to-end task time.

| Question | Procedure and recorded results |
| --- | --- |
| <a name="literal-searches"></a>What evidence is available after one query? | [Literal searches](measurements.md#literal-searches) |
| <a name="stock-search-procedure"></a>How was the single-command lookup reproduced? | [Stock search procedure](measurements.md#stock-search-procedure) |
| <a name="compact-replies"></a>How much stdout does compact JSON save? | [Compact replies](measurements.md#compact-replies) |
| <a name="collecting-byte-ranges"></a>Can a plan recover more hits than saved pages? | [Collecting byte ranges](measurements.md#collecting-byte-ranges) |
| <a name="independent-line-ranges"></a>When can a caller batch reads? | [Independent line ranges](measurements.md#independent-line-ranges) |
| <a name="choosing-lines-after-the-search"></a>Can the caller choose protected lines after inspection? | [Choosing lines after the search](measurements.md#choosing-lines-after-the-search) |
| <a name="decoding-during-saved-edits"></a>How are different decoders checked across builds? | [Decoding during saved edits](measurements.md#decoding-during-saved-edits) |
| <a name="checking-staging-after-a-stop"></a>What can be checked after an edit stops before writing? | [Checking staging after a stop](measurements.md#checking-staging-after-a-stop) |
| <a name="git-patches-and-line-endings"></a>Did Git change bytes outside the edit? | [Git patches and line endings](measurements.md#git-patches-and-line-endings) |
| <a name="git-filenames-on-windows"></a>Did Git receive the original filenames? | [Git filenames on Windows](measurements.md#git-filenames-on-windows) |
| <a name="native-byte-transport"></a>Did the receiver get every byte? | [Native byte transport](measurements.md#native-byte-transport) |
| <a name="native-argument-handoff"></a>Did the child receive the exact argument array? | [Native argument handoff](measurements.md#native-argument-handoff) |
| <a name="powershell-command-selection"></a>Which arguments need a JSON pipe? | [PowerShell command selection](measurements.md#powershell-command-selection) |
| <a name="git-for-windows-startup"></a>How much time did the Git wrapper add? | [Git for Windows startup](measurements.md#git-for-windows-startup) |
| <a name="windows-0150-download"></a>Which measurements were repeated with the 0.15.0 release? | [Windows 0.15.0 download](measurements.md#windows-0150-download) |
