# Windows x64 comparisons

## Stock command-line search

In a single-command search test on one Windows host,
**fastsh 1.5.0 finished before Sash 0.23.0 in all 24 pairs**.
Both products returned the eight expected paths, line numbers and
matching lines in every run. The [individual timings and executable hashes](../evals/results/windows-0.23.0-stock-search.json)
are from 2026-12-15.

| Tracked files under src | Sash 0.23.0 median | fastsh 1.5.0 median | Correct runs per product |
| ---: | ---: | ---: | ---: |
| 128 | 46.21 ms | 29.67 ms | 12/12 |
| 1,024 | 96.75 ms | 77.23 ms | 12/12 |

We launched the released [Sash CLI](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.23.0)
and [fastsh CLI](https://github.com/QwinkleTee/fastsh/releases/tag/v1.5.0)
directly, using fastsh's bundled search command. Each invocation started
a new process. Timing included startup, output capture and exit.
The first Sash invocation took 208.86 ms and remains in the sample.

```powershell
sash.exe find cache_timeout_ms --path src
fastsh-windows-x86_64.exe run "rg -n cache_timeout_ms src"
```

Sash also checked tracked scope and saved a record by default. We kept
that cost in the measurement. The [fixture and procedure](../evals/README.md#stock-search-procedure)
cover a single lookup. A full agent task also includes decisions,
edits, retries and verification. We have no task-level timing result
from this test.

## Reading the Windows results

The first table measures one command per product in each pair. The
experiments below use older releases and ask different questions.
Each experiment used synthetic inputs on one Windows host. Compare
timings only within the same table.

## Clean rename with file discovery

**Two ripgrep searches finished fastest at both tested sizes.**
On 2026-12-14 we ran eight measured rounds per size using the Windows
Sash 0.6.0 release, Git 2.55.0.windows.3 and ripgrep 15.2.0. Each cell
shows the median combined time of two calls in milliseconds. All four
routes returned the eight expected paths, lines and texts both before
and after the edit.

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

For Git and ripgrep we ran the same command before and after the edit.
For Sash we ran the first command once per scope, then used the resulting
ID in the second. Replace `SCOPE` with `tracked` or `directory`.

```powershell
git -c core.quotePath=false grep --no-color --no-textconv -n -F -e OLD_FLAG -e NEW_FLAG --
rg --no-config --no-heading --color never -n -F -e OLD_FLAG -e NEW_FLAG .
sash.exe find OLD_FLAG --also NEW_FLAG --json --scope SCOPE
sash.exe verify ID --expect-all absent,present --json --no-store
```

The timer includes discovery, fresh process startup, capturing stdout
and parsing matches in Python 3.9.7. It excludes fixture creation,
rewriting files and grading against the known answer. Two warmup
rounds preceded the measured rounds. Each route occupied each
position twice. See the [timings and build hash](../evals/results/windows-0.6.0-rename.json).

The [first-call evidence](#first-call-evidence) below covers missing
files and invalid bytes when the caller already knows the paths.

## Literal location checks

On 2026-12-13 the Sash 0.1.0 release build, Git 2.55.0.windows.3 and
ripgrep 15.2.0 ran on the [same Windows fixtures](../evals/README.md#what-gets-checked).
The test supplied candidate paths and encoding groups to Git and
ripgrep, then converted byte positions to Unicode scalar columns.
Both commands yielded every expected location in the 12 routine cases
and the seven edge cases with candidates. On the empty candidate list
neither command ran.

The [recorded exits](../evals/results/windows-0.1.0.json) illustrate why a
caller must also check coverage. When a tracked file disappeared and
another file still had a match, Git exited 0 and ripgrep exited 2.
Sash reported both the failed absence assertion and the gap. When an
invalid UTF-8 file had no hit, Git and ripgrep exited 1 and Sash
reported an unknown verdict. Search exits and assertion verdicts
answer different questions.

Sash passed 12 routine and 8 edge cases including its own byte, context,
pagination, gap and verdict checks. These fixtures measure correctness.
They cannot establish time per successful agent task.

## 0.4.0 regression check

On 2026-12-13 the Windows x64 0.4.0 release candidate passed the same 20
cases with Git 2.55.0.windows.3, ripgrep 15.2.0 and Python 3.9.7.
The JSON output of
`python -B evals/run.py --sash target/release/sash.exe --json` reproduced the
existing [exit records](../evals/results/windows-0.1.0.json) byte for byte.
These cases cover literal searches. Additional checks for multi-pattern
queries, ambiguous UTF-16 and pinned Git trees live in the
[verification tests](../tests/verification.rs) and
[Git fixture](../scripts/changes-smoke.py). The [paired trial protocol](../evals/trials/README.md)
requires separate observations of real agent sessions.

## First-call evidence

This table uses the [first responses](../evals/results/windows-0.6.0-first-call.json)
from the three listed releases in a Windows x64 experiment on 2026-12-14.
Each command received a literal and a list of paths. An exact answer
had to identify both the matching files and every file that could not
be checked as UTF-8. A byte match in a file that failed decoding did not count as a
valid text match.

| Command | Routine exact | Routine median ms | After edits exact | After edits median ms | After edits median bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Git grep 2.55.0.windows.3 | 12/12 | 30.87 | 3/8 | 31.33 | 12 |
| ripgrep 15.2.0 | 12/12 | 12.59 | 5/8 | 16.22 | 13 |
| Sash 0.6.0 | 12/12 | 10.41 | 8/8 | 10.55 | 625 |

The 12 routine fixtures guaranteed readable, valid text. The eight
post-edit fixtures used the same two tracked paths and the same literal,
`OLD`. File contents, missing files and invalid UTF-8 varied. The
following command forms show how those two paths were supplied.
Git read the literal and a newline on stdin. For working-scope routine
fixtures, Git also received `--untracked --exclude-standard` before `-f`.

```text
git --literal-pathspecs grep --no-color --no-textconv -a -F -l -z -f - -- src/app.txt src/other.txt
rg --no-config --encoding none --text -F -l -0 -e OLD -- src/app.txt src/other.txt
sash.exe find --scope directory --path src/app.txt --path src/other.txt --context 0 --no-store --json --limit 100 -- OLD
```

Git and ripgrep searched for literal bytes. A supplied path appearing
in stderr counted as a gap. Sash reported paths in `hits` and `issues`.
The table uses only that command's output, without reading files again.
The after-edit scores reflect a strict text requirement. They do not
measure the accuracy of a byte search.

A missing tracked file, an invalid file and a clean edit all produced
identical empty Git output and exit 1. Ripgrep distinguished the missing
file. Both byte searches returned the same matching path for a valid
occurrence and a match inside an invalid file. Different expected answers
shared identical raw responses in eight Git and six ripgrep cases.

The original experiment had one warmup and four timed rounds per case.
Each command ran in a fresh process on a warm filesystem. The medians
include launch, capture and parsing, with combined stdout and stderr
for byte counts. They exclude path discovery, fixture setup and grading.
Sash also returned counts, coordinates and coverage details. The small
files and supplied path lists limit what these results tell us about
larger repositories.

The [current procedure](../evals/README.md#literal-searches) rotates
the three commands over three timed rounds. The table above retains
the historical four-round timings.

## Sash release regressions

For paired timings of two Sash builds running the same checks, see
[Windows recheck measurements](../evals/recheck.md). These comparisons
keep the search scope and assertions fixed across versions.

### 0.9.1 release check

On 2026-12-14 we tested the downloaded Windows x64 binaries. In the
[working-scope comparison](../evals/results/windows-0.9.1-working.json)
with 0.9.0, the time for a search and two presence conditions increased
0.48% at 48 files and fell 9.19% at 768. These warm fixtures exclude
editing, model time and grading. They contain no nested checkouts.
See the [coverage correction](PROGRESS.md#2026-12-14--untracked-git-directories-and-recursive-searches)
before relying on an older working-scope result.
