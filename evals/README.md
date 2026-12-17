# Sash development checks

For full agent sessions, see the [offline paired trial protocol](trials/README.md).
The checks below cover CLI results and cannot establish agent throughput.

## Windows 0.15.0 download

On the [verified executable](trials/README.md#windows-0150-receipt), we
repeated both comparisons below with the same scripts and fixtures. The
[byte ranges](results/windows-0.15.0-plan-pages.json) comparison measures
collection without writing. The [Git entry](results/windows-0.15.0-git-entry.json)
comparison includes a prepared edit and exact check. Times are medians in
milliseconds from a single Windows host.

| OLD matches | Full pages | Compact then plan | First-call plan |
| ---: | ---: | ---: | ---: |
| 48 | 32.69 | 87.99 | 54.86 |
| 250 | 52.32 | 90.11 | 54.73 |
| 950 | 125.77 | 90.42 | 56.55 |

At 2,100 occurrences, both plans supplied all locations. The page cache
retained 2,048. This row was excluded from timing.

| Files in scope | Default | Direct | Median paired saving | Direct faster |
| ---: | ---: | ---: | ---: | ---: |
| 5 | 98.80 | 71.98 | 26.66 | 12/12 |
| 1,029 | 396.18 | 367.81 | 26.58 | 11/12 |

These runs measure local tools. A fixed number of saved milliseconds
has a smaller effect as file processing grows. Neither comparison
includes agent choices, model time or the cost of writing a script.

## Git for Windows startup

[Git for Windows](https://gitforwindows.org/git-wrapper.html) documents
two executable entry points. The wrapper on PATH prepares environment
variables and launches the underlying program. For a controlled host
using the same installation, try the [explicit executable](../docs/cli.md#select-a-git-executable).
Keep the wrapper when required by your host.

Run `python -B evals/git_entry.py SASH_EXE DIRECT_GIT_EXE NEW_REPORT.json`
with Python 3.9+, Sash 0.15.0 or later, `cmd\git.exe` on PATH and
the absolute path to its trusted `mingw64\bin\git.exe`. The
[recorded run](results/windows-git-entry.json) uses a GNU release build
from development sources and Git 2.55.0.windows.3. The released 0.14.0
executable does not read this setting. An invalid-path control catches
builds that ignore the override.

| Files in scope | Default median | Direct median | Median paired saving | Faster pairs |
| ---: | ---: | ---: | ---: | ---: |
| 5 | 96.27 ms | 70.68 ms | 25.52 ms | 12/12 |
| 1,029 | 399.76 ms | 375.49 ms | 26.33 ms | 9/12 |

Each total adds the time for a full `find`, a prepared Python edit of
48 occurrences and `verify --exact-replacement --same-index --compact`.
Both CLI processes include startup, output capture and exit. The driver
excludes JSON parsing, fixture setup, independent checks, model decisions
and shell startup. Each size has one warmup per method and twelve pairs
in alternating order. The fixtures include mixed encodings, an ignored
file, an untracked target and a target with staged and unstaged changes.
The driver checks the original offsets, file hashes, final bytes and
unchanged Git index. The small and larger fixtures share the same edit.
This measures a fixed cost on one machine. Other launch environments
may use different Git configuration or ignore rules.

## Collecting byte ranges

Use Sash 0.15.0 or later with [byte plans](../docs/cli.md#plan-literal-edits),
Python 3.9+ and Git. Run
`python -B evals/plan_pages.py target/release/sash.exe NEW_REPORT.json`.
The [Windows results](results/windows-plan-pages.json) use an optimized
GNU development build after 0.14.0. Its version string still says 0.14.0.
The published 0.14.0 binary lacks these commands.

| OLD matches | Full pages | Compact then plan | First-call plan |
| ---: | ---: | ---: | ---: |
| 48 | 1 call · 32.04 ms | 2 calls · 87.18 ms | 1 call · 54.26 ms |
| 250 | 3 calls · 50.10 ms | 2 calls · 88.27 ms | 1 call · 54.89 ms |
| 950 | 10 calls · 120.35 ms | 2 calls · 89.71 ms | 1 call · 55.26 ms |
| 2,100 | 2,048 recovered | 2,100 recovered | 2,100 recovered |

All methods select OLD with 100 hits per page. Each disposable Git fixture
includes UTF-8, both UTF-16 byte orders, GBK, existing NEW text and an
untouched file. The driver independently computes the original ranges
and reconstructs all complete target images in memory. It checks the
working files and staged index for unexpected writes. The final row tests
coverage only. Retention limits apply to displayed hits. Plans use the
full scan with their own size limits.

Times are medians of six sums of process durations after a warmup, once
per ordering. Each CLI process runs directly from launch through output
capture and exit. At 950 occurrences, full pages returned 263,882 bytes
of ASCII JSON, the first-call plan 12,473. Pages include excerpts.
The first-call plan checks file and inventory stability. Only the separate
plan compares against an earlier search. These measurements exclude host
parsing, setup, independent checks, edits, verification and model decisions.
They cannot predict a crossover point for other machines or projects.

## Independent line ranges

Run `python -B evals/read_ranges.py target/release/sash.exe NEW_OUTPUT.json`
on Windows with PowerShell 7 and Sash 0.14.0 or later. Four known line
ranges span three files, including two ranges in the same file, a GBK
path with spaces and brackets, UTF-16LE and a missing final newline.
Every arm must reproduce the same text, encoding, line numbers, order,
full-file SHA-256 and continuation state.

| [Windows x64, PowerShell 7.7](results/windows-dev-read-ranges.json) | Median elapsed |
| --- | ---: |
| Four new shells, one read each | 741.94 ms |
| One new shell, four reads | 204.37 ms |
| One new shell, one range batch | 186.60 ms |
| Four direct reads | 52.13 ms |
| One direct range batch | 13.27 ms |

One warmup per mode precedes six rounds. Each hosted order appears once.
Direct calls alternate order. All modes use the same binary. Timing ends
after the last process exits and its output is captured. The host checks
results outside the timed region. The measurement excludes persistent
sessions, search, optional digest checking against an earlier search,
model decisions and editing. The largest saving here comes from starting
fewer shells. A caller that already combines four reads in one shell sees
a much smaller difference.

## Prepared range readers

The [Windows 0.14.0 download](results/windows-0.14.0-read-ranges.json)
repeated the four-range test above. The median was 747.95 ms with four
fresh PowerShell processes. Keeping one fresh shell for all four commands
took 206.36 ms. Batching inside that shell took 184.11 ms, a further
10.8% reduction. With no shell, four CLI processes took 55.97 ms and
one took 13.69 ms.

For a separate comparison using the same fixture and downloaded binary,
run `python -I -B -S evals/read_range_controls.py PATH_TO_SASH NEW_OUTPUT.json`
on Windows with Python 3.9+ and PowerShell 7. Each reader knows the
ranges and encodings. Before timing, change all three files and restore
them. Check the text and hashes in all three states. In ten rounds each
reader occupies each position twice and follows each other reader twice.

| [Prepared reader](results/windows-0.14.0-read-controls.json) | Median per call | One observed startup |
| --- | ---: | ---: |
| Native Sash CLI | 14.06 ms | included |
| Python script | 44.06 ms | included |
| PowerShell 7.7 with .NET | 380.05 ms | included |
| Persistent Python | 0.38 ms | 43.61 ms |
| Sash over persistent MCP | 0.76 ms | 15.61 ms |

Fresh process time includes launch, exit and output capture. Persistent
time runs from writing a request to receiving a line. Both persistent
readers reopen the files. Python receives a three-byte trigger for a
fixed request. MCP receives 286 or 287 bytes including the request ID
and framing. It returns text and structured content. Its startup includes initialization
and tool discovery. These differences prevent isolating protocol overhead.

This small warm-file test excludes writing the scripts, deciding what to
read, client-side validation and model turns. A prepared persistent Python
worker was fastest per request. Most of the shell saving is also available
to callers that combine ordinary commands. Use one batch when the ranges
are known. Use the [guarded form](../docs/cli.md#require-unchanged-bytes)
when a stale search result could lead to a wrong edit. Guarding against a
prior search was outside this timing test.

## Git patches and line endings

Run `python -B evals/git_line_endings.py target/release/sash.exe NEW_OUTPUT.json`
with Sash 0.14.0 or later and Git. Each disposable repository starts with
known bytes, an unrelated partially staged file and a saved two-term
search. A fixed patch arrives through raw stdin. The harness checks the
working files and index before and after verification. It independently
computes possible line ending conversions from the actual bytes.

| [Windows run](results/windows-dev-git-line-endings.json) with Git 2.55.0.windows.3 | Cases | Sash verdict |
| --- | ---: | --- |
| Expected bytes | 16 | Passed |
| Matching after a line ending conversion only | 2 | Failed, direction reported |
| Undecodable UTF-16 after conversion | 2 | Unknown |

All 20 patches passed Git's applicability check and applied successfully.
The five settings cover `core.autocrlf` and per-repository attributes.
This fixture deliberately sets policy **after** staging the original
bytes. It tests [Git's conversion behavior](https://git-scm.com/docs/gitattributes)
against an additional requirement to preserve every unrelated byte.
The script allows other Git versions to reject patches. Separate controls
force each conversion direction and an additional unrelated byte change.
They require a hint only when that conversion reproduces the exact bytes.
This measures detection after writing. It does not predict the prevalence
of these cases, repair files or measure agent time.

## Git filenames on Windows

A successful Git exit can hide a damaged filename. In this
[Windows x64 check](results/windows-0.36.0-git-attributes.json),
`git ls-files -z -- work/` sent tracked paths to
`git check-attr --cached --stdin -z eol`. Both programs exited zero
in all eight tests. Windows PowerShell 5.1 inserted an extra record and
turned Chinese characters into question marks. With explicit overrides,
Git saw `??.cmd` in place of `启动.cmd` and returned `crlf` where the
indexed attributes specified `lf`.

| Default shell | Native pipe, exact replies | Sash 0.36.0 saved stdout, exact replies |
| --- | ---: | ---: |
| Windows PowerShell 5.1 | 0/4 | 4/4 |
| PowerShell 7.7 | 4/4 | 4/4 |

Run `python -I -B evals/git_attributes.py PATH_TO_SASH NEW_RESULT.json`
on Windows with Git and both shells installed. The [test](git_attributes.py)
uses fresh checkouts with ASCII or mixed-language filenames and either
extension defaults or explicit overrides. It checks the index, working
tree, process exits and attributes. A second native pipe repeats the
listing into `git hash-object --stdin` to check the bytes independently.
Sash uses [two authorized calls](../docs/run.md#send-saved-stdout-as-bytes)
and a private saved result. These cases measure correctness only.

## Native byte transport

On Windows, run `python -B evals/byte_handoff.py target/release/sash.exe NEW_OUTPUT.json`
with Sash 0.14.0 or later. Two Python processes emit and hash 12 synthetic
byte streams. Cases include missing and mixed line endings, UTF-8, GBK,
UTF-16 in both byte orders, NUL, all byte values, a stream larger than
the preview and a patch-shaped payload. A match requires both the original
length and the receiver's SHA-256. The saved route also checks source
identity, write completion and exit status.

| [Windows x64 run](results/windows-dev-byte-handoff.json) | Native pipe | Saved stdout via `--stdin-from` |
| --- | ---: | ---: |
| Windows PowerShell 5.1 | 1/12 | 12/12 |
| PowerShell 7.7 | 12/12 | 12/12 |

Each shell ran without a profile and kept its default encodings. The
CRLF sample was the only exact direct transfer in this 5.1 run. The
test records whatever the shell actually delivers and requires all
saved transfers to match. No timing or agent speed comparison is implied.
The saved route starts two Sash processes and stores the source locally.
For a working native pipe, direct invocation avoids those costs.

## Checking staging after a stop

Run `python -B evals/index_only.py target/release/sash.exe NEW_OUTPUT.json`
with Sash 0.14.0 or later. A working search encounters an untracked file
with invalid UTF-8. The task stops without writing. The only remaining
question is whether the Git staged entries changed.

The [Windows GNU run](results/windows-dev-index-only.json) used the same
saved ID for one warmup pair and six measured pairs per size, reversing
order each time. Each measurement starts a fresh verify process and
includes compact ASCII JSON output. Search, grading and fixture setup
are excluded. Both commands detected a staged change outside the filter
in a separate control. Only the combined check rescans files and stores
a new result. Its replacement failure is expected here.

| Readable files | Combined median (ms) | Index only median (ms) | Total time saved | Median stdout (bytes) |
| ---: | ---: | ---: | ---: | ---: |
| 16 | 59.76 | 47.41 | 20.72% | 3897 → 207 |
| 256 | 119.76 | 49.75 | 59.32% | 3900 → 207 |

This comparison applies only when file content verification is unnecessary.
Use the combined check after an actual replacement.

## Choosing lines after the search

Run `python -B evals/selected_lines.py target/release/sash.exe NEW_OUTPUT.json`
with Sash 0.14.0 or later for `verify --keep-line`. The
[Windows x64 GNU run](results/windows-dev-selected-lines.json) uses one
executable, 48 UTF-8 files, eight changes, and two historical lines to keep.
Each approach sees identical input and edits. One warmup precedes two
rounds of all six orders, shuffled with seed 417. Each call starts a fresh
process. Times include compact ASCII JSON output and exclude writing and
grading. Checks include the original and final index, file bytes, changed
paths, remaining positions, planned changes and verdicts.

| How the agent selects lines | CLI calls | Median time (ms) | Total over 12 runs (ms) | Median stdout (bytes) |
| --- | ---: | ---: | ---: | ---: |
| Known before the first search | 2 | 104.30 | 1264.31 | 3744 |
| Inspect hits and repeat the search | 3 | 137.87 | 1723.42 | 5792 |
| Inspect hits and pass lines to verification | 2 | 103.95 | 1260.40 | 3593 |

Passing the lines to verification cut total CLI time by 26.87% against
repeating the search. The two-call paths had similar times. Keep using
the first path when the plan must be fixed before editing. This single
warm fixture measures neither model decisions nor end-to-end task time.

## Native argument handoff

Run `python -B evals/shell_handoff.py target/release/sash.exe` on Windows
with Windows PowerShell 5.1 and PowerShell 7 available. Elsewhere use
`python3 -B evals/shell_handoff.py target/release/sash`. CI uses zsh on
macOS and Bash on Linux. The test makes 12 separate direct calls and
12 separate calls through the Sash JSON argument pipe per shell, in a
temporary directory. Python echoes the arguments as ASCII JSON. Samples
that look like flags, paths or code are only data.

The PowerShell calls start from the same string arrays. The Unix
controls use shell-quoted arguments and the pipe receives pre-serialized
JSON. Each route has to preserve the entire array in order. The test
reports direct changes even on exit zero and fails on a pipe mismatch
or an unsuccessful invocation. These are deliberately selected examples.
They do not estimate the frequency of a problem in developer sessions.

## PowerShell command selection

On Windows, run `python -B evals/shell_choice.py target/release/sash.exe`
using 0.7.0 or later. This check reuses the twelve argument lists
above but writes directly quoted tokens into fixed command source. The
selection rule considers the argument values and the shell mode before
launch. It uses the pipe for empty values, embedded double quotes and
paths with whitespace and a trailing backslash in older or unknown modes.
Each Python child appends a unique byte. The driver requires exactly one
invocation for each list before running independent controls.

| Local shell mode | Direct calls | Piped calls | Intact lists | Altered lists in four direct controls |
| --- | ---: | ---: | ---: | ---: |
| Windows PowerShell 5.1 | 8 | 4 | 12/12 | 4 |
| PowerShell 7.7 Windows | 12 | 0 | 12/12 | 0 |
| PowerShell 7.7 Legacy | 8 | 4 | 12/12 | 3 |

The Windows x64 run used Python 3.9.7. A fifth control sent the compiler
flag without quotes. All three split it into two values. The script also
checks file globs and the JSON exit for a missing path. These are fixed
invocations through PowerShell. The rule is guidance for a caller, and
Sash does not automatically intercept native commands or retry them.

The same test adds two temporary directories to each child shell's PATH
with a copy of the executable under the same test name. It checks that
both are discoverable and that the [guide](../docs/agents.md) selects
one path in the expected directory. It never launches either copy.

## Stock search procedure

Use the [two release binaries and commands](../docs/comparison.md#stock-command-line-search).
Check their SHA-256 digests against the [recorded sample](results/windows-0.23.0-stock-search.json).
Use a new Git root for each size, with automatic line-ending conversion
disabled. Track all files. Save the inputs as UTF-8 without a BOM, with
CRLF after every line, including the last.

- For each size N (128 then 1,024), number files from 0 through N minus 1.
  Use four decimal digits in the filename, for example `src/c0003.ini`.
- For index i, write three lines, `# profile i`, `[server]` and
  `idle_timeout_ms=i`. Substitute the unpadded decimal index for i.
  Where i modulo (N / 8) equals 3, use `cache_timeout_ms` as the key.
- Add a tracked `outside.ini` in the root containing `cache_timeout_ms=0`.
  It must never appear in the result.

Run each command once per pair from the root. Alternate the starting
product over twelve pairs, starting with Sash at 128 files and fastsh
at 1,024. Use a private `SASH_STATE_DIR` outside the worktree and
`FASTSH_NO_METRICS=1` for usage privacy. Keep all timings, including
first launches, without clearing system caches. Check exit status,
empty stderr, all eight matching paths, line numbers and original text
after timing. Verify the input files and staged entries are unchanged.

## Passing the same arguments through fastsh

This [archived shell experiment](../docs/comparison.md#powershell-argument-handoff)
used custom quoting and dispatch. Its results are excluded from product
comparisons.

## Compact replies

Run `python -B evals/compact_replies.py target/release/sash.exe` to
compare full and compact JSON from the same build. In the local
[Windows development run](results/windows-compact.json), the 48-file
fixture had eight edits. Search returned 2,590 bytes in full or 1,559
in compact form. Verification of the exact replacement returned 2,854
or 812 bytes. Together the two replies went from 5,444 to 2,371 bytes.

The script checks the evidence against the known bytes and reads both
original pages back. Each additional page costs about 2,600 bytes here,
excluded from the two-call totals. Prefer full JSON when you need hashes
or byte ranges immediately. The measurement counts raw stdout, including
the final newline. It does not measure token usage, storage or elapsed time.

## Literal searches

To include discovery before and after a clean rename, run
`python -B evals/rename_control.py target/release/sash.exe` with Git
and ripgrep on PATH. The [workflow comparison](../docs/comparison.md#clean-rename-with-file-discovery)
uses the same generator as the [strict recheck experiment](recheck.md).

To check what one command reveals before any supplemental validation, run
`python -B evals/first_call.py target/release/sash.exe` with Git and ripgrep
on PATH. See the [Windows results and method](../docs/comparison.md#first-call-evidence).
The command writes JSON to stdout. It checks current text in named files.
The earlier location and saved-observation checks below have different goals.

Run from the repository root with Python 3.9+, Git and optionally ripgrep on
`PATH`. The runner uses the standard library, temporary Git indexes and synthetic
files. Each case has its own worktree and a sibling `SASH_STATE_DIR`. No network,
commits or changes to your checkout are required.

```sh
python -B evals/run.py --baseline-only
python -B evals/run.py --sash target/release/sash.exe
```

On Unix use `target/release/sash`. Add `--json` for per-case exit codes. The
runner exits 1 on any failed check. Missing ripgrep is a skip.

## What gets checked

[cases.py](cases.py) labels 12 routine and 8 edge cases by hand. The common
check compares every literal occurrence by path, line and Unicode scalar column.
Git supplies the candidate list for both baselines. The adapter passes literal
paths, groups files by the declared encoding and feeds `git grep -F` the encoded
pattern on stdin. It gives `rg -F --json` the same encoding with `--encoding`.
This allows both tools to search mixed GBK and UTF-8 inputs. The adapter converts
byte columns using the original Git worktree line or ripgrep's decoded line.

For Sash, the runner also checks original byte ranges, one line of context,
coverage, issue paths, totals, pagination, JSON verdicts and process exits. It
rechecks after edits, including a same-size rewrite with the timestamp restored.
It reads the original second page twice after a fresh verification. Malformed
UTF-8 and missing tracked files simulate gaps without depending on local ACLs.
One surviving match refutes absence even when another file is missing.

## Exact replacement control

Run this on a trusted machine with Git and Python 3.9+.

```powershell
python -B evals/exact_control.py PATH_TO_SASH --pairs 20 --warmups 2 --sizes 48 768 --seed 417
```

Both arms get a warm, static UTF-8 tree, eight replacements, four
untracked edit targets and an ignored decoy. Each starts two fresh
processes with a private baseline. The timer includes startup, Git,
reading, state writes and stdout capture. It excludes the common edit,
independent grading and fault injection. The schedule balances the
first arm at each size for even pair counts.

The specialized [Python control](python_exact.py) assumes regular
readable files and no concurrent writers. It uses one Git listing
and one read per path per call. It saves the expected byte digests
and the staged entries digest. Sash also rereads the current files,
repeats the listing and saves a retrievable verification. The test
compares the time to answer this fixed question on static inputs.
It does not establish equivalent safeguards on other inputs.

The [driver](exact_control.py) checks locations, counts, staged entries
and both verdicts. After timing, it changes an unrelated line ending,
moves one untracked reference and stages an intended edit, one at a time.
Each operation preserves the literal counts. Both arms must reject the
affected assertion and still confirm the other one. The report includes
all runs, SHA-256 hashes, medians, nearest-rank p95 and paired wins.

## Decoding during saved edits

Build both revisions with the same release profile, target and linker.
Both must support `edit_summary`. Use fresh output paths and run one
comparison at a time. Repeat with seed 651 and distinct filenames.

```powershell
python -I -B evals/encoded_compare.py BASELINE CANDIDATE --pairs 10 --warmups 2 --seed 417 --output encoded-417.json
python -B evals/strict_recheck.py BASELINE CANDIDATE --scope working --sizes 48 768 --pairs 20 --warmups 2 --seed 417
```

The [encoding comparison](encoded_compare.py) builds eight tracked files
of about 2 MiB each per encoding. Each file contains a protected OLD,
an existing NEW and two OLD occurrences to replace. UTF-16 alternates
little and big endian with BOMs. The GBK fixture uses an explicit rule.
Every arm saves the search and rechecks the exact bytes and staged
entries. The driver checks both replies against independent counts,
positions, content hashes, file lists and current OLD locations. It
also compares the complete responses across arms after removing only
timestamps and generated IDs. Any disagreement aborts the run.

The [small-file control](strict_recheck.py) uses a saved search, eight
edits and a presence recheck without saving that second result. It
includes untracked targets. Each driver times fresh CLI processes on
a warm filesystem, including stdout capture. The shared edits and
independent grading are outside the timer. [See the measurements](recheck.md#reusing-decoded-text).

## Interpreting results

Each baseline exit list contains one entry per observation, first the initial
search and then any recheck. Inner lists contain process exits in encoding order
(`gbk` before `utf-8`). An empty list means there were no candidate files and
the adapter ran no search. Git and ripgrep exits are preserved as observed.
For example, a missing file can produce a ripgrep error alongside valid hits.
Sash has separate checks for its own verification and snapshot contract.

These are reproducible CLI checks on a public development set. They establish
neither an agent success rate nor an end-to-end performance advantage.
