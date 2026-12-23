# Development log

## 2026-12-24 · Verify the Windows 1.0.0 download

The [published archive](https://github.com/Fanglei-Liu/Sash/releases/tag/v1.0.0)
passed [57 checks](../evals/trials/protocol.md#windows-100-receipt).
We also verified the two PowerShell guides, the four read-only MCP tools,
mixed writer refusal and rollback to the matching 0.38.1 pair.

[正式下载件](../evals/results/windows-1.0.0-regressions/reviewed.json)的 57 项检查全部通过。
另已核验双语快速上手、只读 MCP、写入器混装拦截与整套回退。

## 2026-12-24 · Windows release evaluation

All 1,080 sessions passed record review. On routine tasks, the agent with
Sash 0.38.1 completed 135 of 144 attempts. On edge tasks it completed
27 of 36. The [study report](benchmarks/windows-1.0.md) covers scoring,
host refusals, interruptions and results for all six configurations.

[中文报告](benchmarks/windows-1.0.zh-CN.md)列出了全部六组的成功次数、计时与限制。
参评的是已发布的 0.38.1。1.0 沿用其命令和核验逻辑，发行包另行检查。

## 2026-12-22 · Prepare the Windows 1.0.0 package

The [installation guide](install.md) checks the paired writer without
starting it. In a local Windows x64 build, Windows PowerShell 5.1 and
PowerShell 7.7 both stopped on duplicate checksums, an incorrect digest
and a mismatched writer. Both ran the [argument example](releases/v1.0.0.md)
and found the saved result. The [0.38.1 download checks](../evals/trials/protocol.md#windows-0381-receipt)
remain specific to that earlier build.

## 2026-12-22 · Check Windows PowerShell module lookup

On a Windows host running PowerShell 7.7.0, a 5.1 child launched through
Sash 0.38.1 could not resolve two built-in commands. The
[read-only probe](run.md#when-windows-powershell-cannot-find-a-built-in-command)
found both with a child-only environment override. Removing the override
reproduced the failure. A 5.1 parent passed both ways.

## 2026-12-22 · Verify the 0.38.1 download

The [Windows download](../evals/trials/protocol.md#windows-0381-receipt)
passed all 57 fixed checks. The host clipped a command's output, but the
agent could still search it and read the missing bytes twice from one run.
The private guide preview refused a mixed pair and worked again after
both programs were rolled back to 0.38.0.

## 2026-12-22 · Prepare the Windows 0.38.1 preview

The [quick start example](releases/v0.38.1.md) keeps two matches on
one line. The package tests also change a selected file with no matches.
That leaves the counts unchanged, but a later verification catches the edit.

## 2026-12-20 · Separate operator waits from Windows trial time

The [v2 clock](../evals/trials/protocol.md#effective-session-time) pauses when
a session is blocked on an operator response or an external reconnection.
Model calls, automatic review, commands and verification still count toward
the 180-second limit. Earlier calibration runs remain diagnostic only.

[新版计时规则](../evals/trials/protocol.md#effective-session-time)保留每场的实际总时长。
只有等待人工回复或外部重连导致任务停顿时才暂停计时。模型调用、自动审核、
命令执行和核验都计入 180 秒限时。旧版校准数据仅用于排查问题。

## 2026-12-20 · Separate API trials from Codex compatibility checks

The [Windows evaluation protocol](../evals/trials/protocol.md#direct-windows-studies)
now pins one shared collector and each product's function declaration.
It preserves the original interpretation of earlier Codex studies.
This change defines how to evaluate a future run. It provides no new
performance result.

## 2026-12-19 · Verify the 0.38.0 download

The [Windows CLI](../evals/trials/protocol.md#windows-0380-receipt)
passed 57 fixed checks. A separate position-only search retained
2,048 of 2,500 matches and reported the limit on the last page.
Rolling back both programs to 0.37.0 restored bilingual skill export.

## 2026-12-19 · Prepare the Windows 0.38.0 preview

The [position examples](releases/v0.38.0.md) show how to collect coordinates
and check for gaps without including source lines in each reply. The
Windows quick start and the full writer reference share the same tested
replacement commands. Saved results still contain the original text.

## 2026-12-17 · Verify the 0.37.0 download

The [published Windows CLI](../evals/trials/protocol.md#windows-0370-receipt)
passed 57 fixed checks. When the host clipped a result, one search and two
byte reads found the hidden marker without starting the child again.
A rollback to the full 0.36.0 pair restored skill export in both languages.

## 2026-12-17 · Prepare the Windows 0.37.0 preview

The [release notes](releases/v0.37.0.md) cover two ways to find errors
in a saved log and the change to live input handling. Keep both programs
from one verified package when upgrading.

## 2026-12-17 · Review unexpected lines in saved logs

[Exclude a known pattern](run.md#review-lines-outside-a-known-pattern)
from both pipes while keeping partial lines and undecodable bytes.
Long saved runs now show how to search before printing either preview.
The CLI also explains the 65536-byte limit when a read is too large.

## 2026-12-17 · Flag incomplete input before interpreting test results

When a child closes stdin early, it may still print a passing summary.
[Live and saved diagnostics](run.md#inspect-failing-tests) now preserve
that text but flag the incomplete delivery. A zero child exit with
unfinished live input gives Sash exit 2, matching saved input forwarding.

## 2026-12-17 · Search saved command output

[Find a literal in either pipe](run.md#search-a-saved-log) without
running the command again. Results give original byte offsets and keep
both streams visible even when stdout has many hits. An incomplete
search can report a match but cannot rule one out.

## 2026-12-17 · Check the 0.36.0 Windows download

The [published CLI](../evals/trials/protocol.md#windows-0360-receipt)
passed 57 fixed checks. We also tested personal skill export and rollback.
A [Git attribute example](../evals/README.md#git-filenames-on-windows)
shows how a successful PowerShell pipeline can return the wrong line
ending for a Chinese filename.

## 2026-12-17 · Prepare the 0.36.0 Windows preview

The [release notes](releases/v0.36.0.md) show how to preview the skill
in either language and return to the 0.35.0 guide. Keep one private copy
per installation and retire it when the programs change. Each write
still needs separate approval.

## 2026-12-17 · Export a private Windows writer skill

The [optional skill](agents.md#optional-personal-skill) reuses the paired
writer preview across projects. The export requires `--local-paths`.
It checks the adjacent writer at export time, prints the Markdown and
leaves installation to the user. Both guides now state when the receipt
compares staged entries.

## 2026-12-17 · Verify the 0.35.0 Windows download

The [downloaded CLI](../evals/trials/protocol.md#windows-0350-receipt)
passed 57 fixed checks. Both PowerShell versions refused to overwrite
an installation. Changing a single byte in the writer blocked the private
preview. Restoring the matching writer made the preview available again.

## 2026-12-17 · Prepare the Windows 0.35.0 preview

The [installation example](install.md) starts the CLI and leaves the
editor idle. The [private guide](releases/v0.35.0.md) shows how to
check the adjacent editor, keep the paths private and switch back to
0.34.1. The package test changes one byte in a separate copy and
requires a refusal. Review the exact write separately and keep the
installation fixed. The default guides and read-only MCP tools are unchanged.

## 2026-12-17 · Check the Windows writer during setup

The [package build](../scripts/package.ps1) now builds the writer first
and includes its size and SHA-256 in the CLI. The [private preview](agents.md#private-windows-preview)
checks the writer without running it. With an unchanged trusted installation,
the agent can reuse that result and skip separate version checks.
The archive test also substitutes a writer with one changed byte and
requires a refusal with no paths. Use `-SkipBuild` only to retest an
existing paired package build. Plain Cargo builds retain the manual
verification reminder. The 0.34.1 download is unchanged.

## 2026-12-17 · Preview the two Windows paths with the guide

On the development branch, `guide --agent writer --local-paths` and
`guide --agent rename --local-paths` print the two program paths with
the existing guide. [Review the text privately](agents.md#private-windows-preview).
The command neither starts the writer nor installs instructions.
The default guides remain portable.

## 2026-12-17 · Choose what to read during a review

Windows help now shows how to keep a folder filter and request just
the first line of files with OLD hits. The review itself already includes
the matching lines. If an explicit file is missing from the saved search,
the [CLI](cli.md) explains the options in English or Chinese without
opening more files. Byte-limited replies stay unchanged. This change
is on the development branch after the 0.34.1 download.

## 2026-12-17 · Verify the 0.34.1 Windows download

The [published programs](../evals/trials/protocol.md#windows-0341-receipt)
passed all 57 fixed checks. In the two-file example, a change to the file
without matches blocked writing even with its original length and timestamp.
Both versions preserved staged entries in separate rollback checks.

## 2026-12-17 · Prepare the 0.34.1 Windows preview

The [two-file example](releases/v0.34.1.md) shows why the file count
can exceed the number of matching files. In local checks with Windows
PowerShell 5.1 and PowerShell 7, changing the other file after review
stopped the write even with the same file size and modification time.
The [upgrade notes](install.md#upgrade-rollback-and-removal--升级回退与清理)
cover older Node.js hosts.

## 2026-12-17 · Account for files without matching lines

A review can check four files and show rows for only three. The
[decoder summary](encoding.md#check-files-without-old) counts all four
in the original scan. It exposes no extra paths. Both the CLI and the
read-only MCP review withhold it on a coverage gap. The Windows
writer test checks that a NUL in an unmatched file stops the review
and that verification still covers that file after its text is fixed.
The [Node host](../examples/review/README.md) cross-checks the counts
against the displayed files. Use the matching host for paired approvals.

## 2026-12-17 · Report verified edits directly

The [English](writer.en.md) and [Chinese](writer.zh-CN.md) writer
guides explain when the receipt answers the task. A separate Git call is unnecessary for
staged entries already checked against the review. The bilingual
[selective edit](releases/v0.34.0.md) now runs in the packaging tests
with identical working files in both cases. Staging a change outside
the search after review stops the edit before any write.

## 2026-12-17 · Verify the Windows 0.34.0 download

The [published binaries](../evals/trials/protocol.md#windows-0340-receipt)
passed 57 fixed checks. In separate PowerShell tests, both language
examples preserved the intended match as its column shifted. The writer
stopped before editing when the protected file or Git index changed.

## 2026-12-17 · Prepare the 0.34.0 Windows preview

The [bilingual walkthrough](releases/v0.34.0.md) combines a protected
file and a protected match. Review the whole directory, approve one
replacement and check all three remaining positions. The
[rollback instructions](install.md#upgrade-rollback-and-removal--升级回退与清理)
explain which choices need a matching version of the Windows writer.

## 2026-12-17 · Keep a match on a line that also changes

Upgrading the first value in `live=topic topic.v2` must leave the second
value alone. The [Windows writer](edit-host.md#keep-one-original-match)
can now keep a specific original match after a complete single-rule
review. The whole-line preview still refuses a mixed line.

Use the original line and Unicode scalar column in the approval. The
planner checks fresh matches against the saved rows. Verification
reconstructs the original bytes, checks the decoder and coordinates,
then reapplies the selection. The receipt reports final positions.
The read-only CLI and MCP checks accept the same temporary exceptions.
Both built-in Windows writer guides include the original-position
syntax and its eligibility flag within the existing 1,400-byte limit.
Regressions cover shifting columns, altered records, UTF-16, GBK,
staged content, protected files and unrelated changes in scope.

## 2026-12-17 · Keep compatibility files in a migration

Two configurations can have the same keys and values. Protecting a
key by prefix in both files can produce the right edit count with the
wrong targets. The [CLI](cli.md#keep-a-compatibility-file-in-scope) and
read-only MCP server can now preview exceptions by exact file path.

The [Windows writer](edit-host.md#keep-an-entire-file) accepts a separate
file exception even without a preview. The named file stays in the
verification scope. A change to an unrelated line in it stops the write.
The regression suite checks staged content, repeated hits, overlapping
rules and the combined limit of 128 protected lines.

## 2026-12-17 · Choose when to request file text

The Windows writer guide starts with matching rows and a verified
receipt. When a decision depends on surrounding text, the
[review options](cli.md#read-named-files-with-a-review) let the caller
keep the full search scope. A misplaced filename after a read flag now
gets a hint in English or Chinese. The command still stops before search.

A Windows regression checks a directory and a named file together,
with and without text. Both paths check the same staged entries and
selected files. Changing an unmatched file inside the selection after
review stops the writer before it edits either target.

## 2026-12-17 · Verify the Windows 0.33.2 download

The [Windows preview](../evals/trials/protocol.md#windows-0332-receipt)
passed 57 fixed checks. A separate mixed-encoding test confirmed that
automatic review counts a UTF-16 file even when it has no hit.
With UTF-8 required, the review retained the known hit and reported
incomplete coverage in both PowerShell versions.

## 2026-12-17 · Prepare the 0.33.2 Windows preview

The [patch preview](releases/v0.33.2.md) brings together the review
diagnostics and the revised writer guide. The installation notes cover
switching both executables together and keeping UTF-8 rules on rollback.
The next check is to compare the published archive with its build record
and repeat the examples in both PowerShell versions.

## 2026-12-17 · Review a replacement and choose exceptions

The [Windows writer guide](agents.md#describe-the-installed-tools) explains
how to count replacements, keep multiple lines and omit fully protected
files from the write list. A bilingual regression checks a staged file
with two edits on one line and two protected lines across two files.
It also checks that explicit UTF-8 rules reject an unmatched UTF-16 file.

The CLI now explains how to recover from a missing replacement target.
Successful CLI and read-only MCP reviews can flag automatically decoded
[UTF-16 files without source hits](encoding.md#check-automatic-decoding-during-review).
Automatic decoding still accepts a UTF-16 BOM. Require UTF-8 explicitly
when the task calls for it. End-to-end performance against other tools
remains unverified.

## 2026-12-16 · Verify the Windows 0.33.1 download

The [download checks](../evals/trials/protocol.md#windows-0331-receipt)
cover 57 fixed cases. In a separate test, switching to a temporary
index after review stopped the writer before it changed the file.
Both indexes stayed intact. With the default index, three fresh
reviews and edits passed across an upgrade, rollback and return
to 0.33.1.

## 2026-12-16 · Prepare the 0.33.1 Windows preview

The [patch release](releases/v0.33.1.md) covers redirected Git indexes
and multibyte filenames. A separately tested [scorer update](../evals/trials/README.md)
checks each reviewed preselection or holdout prompt, including interrupted
slots. The synthetic checks provide no new performance measurements.

## 2026-12-16 · Check non-ASCII names in file and encoding globs

The [encoding example](encoding.md#multibyte-filenames) shows how a
complete CSV scan can miss a reference when a decoder rule uses
`??.csv`. CLI and read-only MCP results can now explain byte matching
without changing the selected files, counts or saved verification.

## 2026-12-16 · Stop when the host redirects Git

In a local Windows checkout with an alternate empty index, Git listed
a staged deletion. Version 0.33.0 checked the default index, reported a
clean checkout and allowed a reviewed edit. The development writer now
stops before the first write. Both index files and the target stayed
unchanged in the regression. See [Git context](cli.md#check-the-git-context)
for the affected operations and the limits of the staging check.

## 2026-12-16 · Read the right fields after a missing edit reply

The [Windows recovery guide](edit-host.md#failures-and-limits) maps the
short writer receipt to a fresh read-only check in English and Chinese.
The smoke test now checks that the original review ID, files checked and
replacement count agree across the two formats, including protected lines.
No output fields changed.

## 2026-12-16 · Verify each approved write in a trial

The [trial guide](../evals/trials/protocol.md#verify-each-approved-write)
now covers one patch and separate writes to the same set of files. In a
local Windows exercise, both routes produced the expected three files and
preserved the Git index. With the first write reply withheld, only one file
changed and the session stopped without a retry. The exercise checked
the review procedure on one development task. Comparative performance
still needs independent tasks.

## 2026-12-16 · Describe Sash in project instructions

The [agent guide](agents.md#describe-the-installed-tools) includes an optional
one-line description in English and Chinese for projects with both Windows
executables. The local Codex check verifies that each description follows
the existing project rule and precedes the task. Tool choice and write
approval remain separate decisions.

## 2026-12-16 · Check the role of every holdout control

The [trial preflight](../evals/trials/protocol.md#freeze-before-collecting-observations)
and final report flag any control missing its role. In a five-arm fixture,
leaving the fastest stock product off the competitor list could hide an
inconclusive quality comparison. The result now stays preliminary, with
all observations and comparisons retained.

## 2026-12-16 · Match each command return to its request

The [serial history check](../evals/trials/protocol.md#check-the-input-history-between-commands)
compares the complete tool request with the next input and checks the
result against client events. It stops on missing requests, additional
calls and changes to an earlier receipt. The check is optional and leaves
the trial scoring rules and release binaries unchanged.

## 2026-12-16 · Check command starts and completions

An [offline trial helper](../evals/trials/protocol.md#check-a-serial-command-trace)
compares a single turn of serial commands with independent dispatch and
return records. It detects missing starts, changed results and earlier
events replaced after review. The scoring program and binaries are unchanged.

## 2026-12-16 · Check an incomplete search and a missing edit reply

The [MCP checks](mcp.md) cover Unicode columns, byte offsets and a zero
with an unreadable file. The [writer check](edit-host.md#failures-and-limits)
uses the original review and approved lines to verify the result again.
Changing a protected file afterwards fails verification even when all
match counts stay the same.

## 2026-12-16 · Verify the 0.33.0 Windows download

The [download receipt](../evals/trials/protocol.md#windows-0330-receipt)
covers 57 checks. With a 16 KiB reply limit, a short receipt returned a
15,450-byte edited file in one call. The full report required a separate
read by ID. A [rollback](install.md) across three fresh checkouts
preserved each Git index. The older writer rejected the new flag.

## 2026-12-16 · Prepare the 0.33.0 Windows preview

The [release example](releases/v0.33.0.md) keeps a literal JSON key intact
from search through write approval. Both language versions use the commands
checked by the [PowerShell test](../scripts/quoted-edit-smoke.py).
The older example still checks the default full response. The
[rollback guide](install.md#upgrade-rollback-and-removal--升级回退与清理)
explains which flag to omit when switching back to 0.32.0.

## 2026-12-16 · Keep quoted rename receipts short

When the Windows handoff sample loses its JSON spelling, `doctor`
now points to [typed input for quoted terms](edit-host.md#preserve-double-quotes-in-a-rename).
After reviewing a single rule, callers using `--terms-stdin` or explicit
`--old` and `--new` can opt into `--receipt --brief` for the same
`edit_receipt` as `--replace`. The default full report is unchanged.
All approval fields, verification checks and failure details still apply.

In disposable Windows checkouts using fixed local client responses,
one quoted key change returned 261 bytes with the option and 903 without.
Keeping one line and reading the verified file returned 612 and 1,347
bytes respectively. These are ASCII JSON sizes before the final newline.
The wrong terms produced an unchanged refusal before any write.
In a [separate readback test](../scripts/writer-smoke.cjs), a 15,450-byte
file fit the same 16 KiB output limit with the short receipt. The full
report needed a guarded read to return the text.
The exercise did not measure model choice or task time.

## 2026-12-16 · Read command output directly in a restricted Windows host

The [first search](../README.md) now returns JSON directly to the agent.
PowerShell can fail to open a .NET pipe when it captures a native command
in a variable or sends it to a cmdlet. The [CLI guide](cli.md#reading-an-observation)
shows how to read the result without an output pipeline.
The change leaves input handling and write approvals in place.

## 2026-12-16 · Keep startup delays visible in trial reports

The [offline scorer](../evals/trials/protocol.md#optional-startup-observations)
can now separate the wait for host entry, prompt delivery and the remaining
work through grading. Reviewers check both offsets against the observation
for every instrumented slot. The report shows which sessions lacked timing
and keeps interrupted blocks visible in a separate summary. The original
full-duration scoring, timeout charges and comparison rules still apply.

## 2026-12-16 · Locate invalid UTF-8 in the first search

A malformed sequence after an apparent match can invalidate the entire
file. Search issues now carry the same zero-based byte offset as the
reader, including a BOM. The decoder already has this position. No second
read is needed. Saved pages keep their original observations and a new
verification reports the bytes it examined.

In a Windows replay of 14 read-only MCP search previews, three invalid
UTF-8 inputs gained offsets of 0, 13 and 0. The remaining fields matched
0.32.0 after ignoring IDs and timestamps. The [CLI tests](../tests/read_utf8.rs)
cover a file that changes after search and a saved issue without an offset.
These checks measure the evidence returned by each call. Agent time and
request savings remain unmeasured.

## 2026-12-16 · Check costs before reporting a holdout decision

The offline scorer compares usage with the independent review in every
mode. With a positive cost ceiling, missing token or cost totals keep
the result preliminary, even on an edge task.
The regression fixtures use invented results and incur no API charges.

## 2026-12-16 · Separate control selection from the holdout

The [offline planner](../evals/trials/protocol.md#select-a-control-on-development-tasks)
can schedule one session per development task and arm before a control
is chosen. A four-arm selection uses 80 sessions. The same four arms
on a 60-task holdout still require 720. The scorer lists safety events
for every arm, including those in interrupted blocks. A control violation
prevents a definitive holdout decision while preserving the original
speed comparisons. These checks use synthetic results.

## 2026-12-16 · Distinguish setup and teardown in long pytest logs

In five Windows pytest fixtures, a build step printed over 8 KiB both
before and after the test. With [focused capture](run.md#focus-on-failures-inside-a-long-log),
the 0.32.0 download retained a file and explicit stage clue for the
assertion case. The local build also retained headings for collection,
setup, teardown and a combined failure. All five truncated results
remained unknown. Reading the saved evidence twice left one invocation
per run. These fixtures check what the first response contains. They
do not measure how often an agent reruns a test.

The [CLI regression](../tests/pytest_heading.rs) checks the original
stderr offsets and bytes without installing pytest.

## 2026-12-16 · Reuse the first review for a selective edit

The [CLI guides](agents.md) now show how to keep original lines with
the first review ID. A [regression](../tests/selective_cases.rs) runs
both translations with 13 matches. The last two are beyond the usual
first page. Preserving both returns a receipt with the original ID.
Omitting one exception fails the byte check. Staging an unrelated edit
fails the index check even when all file bytes are correct.

## 2026-12-16 · Verify the Windows 0.32.0 download

The [downloaded CLI](../evals/trials/protocol.md#windows-0320-receipt)
passed 57 regression checks. In the versioned rename, the second match
moves three columns after the first edit. Both PowerShell versions
preserved the space after `# keep`, so `# keeper` remained eligible
for editing. On rollback, manually reviewing each exception on 0.31.0
produced the same final bytes and preserved the staged entry.

## 2026-12-16 · Windows 0.32.0 preview

The [release example](releases/v0.32.0.md) has six matches for the
original name. Only two need a change. The Windows package check
compares both translations with fixed test commands, exercises the
mixed-line refusal, and checks all six positions after writing. The
staged copy of the edited file must still contain its original bytes.

## 2026-12-16 · Keep names that already have the new suffix

A prefix can protect historical lines while leaving existing versions
on active lines exposed to another rename. The [new preview](cli.md#keep-existing-copies-of-the-new-name)
uses original match positions to suggest which lines to keep. If a line
needs both a replacement and an exception, the preview stops and keeps
the review visible. The writer still requires separate approval.

Windows help also distinguishes a staged-entry check at the end of an
incomplete search from a later comparison. The [writer checks](../scripts/writer-smoke.cjs)
stage an unrelated file after a stopped search to test the distinction.

## 2026-12-16 · Locate a failed UTF-8 read

A literal U+FFFD in valid text can look just like a character inserted
while decoding damaged input. Sash preserves the literal character and
refuses malformed UTF-8. [Read results](cli.md#read-different-ranges-together)
now give the original byte offset of the first invalid sequence using
the same decoder pass. This also covers errors beyond a requested line.
The CLI and [MCP checks](../scripts/mcp-smoke.py) cover truncated input,
a byte order mark and failures at byte zero.

## 2026-12-16 · Check that reading a failure never runs the test again

The [diagnosis check](../scripts/test-diagnosis.py) counts executions
through the last read of the original bytes. Even a second run with
identical output must fail this check. The Windows release workflow now
runs normal and quiet Rust test failures against the extracted CLI.

On the 0.31.0 download, both Rust runs located the assertion at line 5.
Four separate pytest cases covered an ordinary failure, a parameterized
test, GBK output and conflicting results. The last two remained unknown.
In a temporary Codex profile the [RPC check](../scripts/codex-smoke.py)
also exercised all four read-only tools without a model request.

## 2026-12-16 · Verify the Windows 0.31.0 download

The [downloaded CLI](../evals/trials/protocol.md#windows-0310-receipt)
passed 57 regression checks. In four PowerShell configurations the
[quoted key example](releases/v0.31.0.md) located the key in `keys.json`
and preserved the staged entry. On rollback, 0.30.0 refused the new
option. A fresh review and approval through a host that preserved both
strings allowed the same edit.

## 2026-12-16 · Windows 0.31.0 preview

The [release example](releases/v0.31.0.md) uses a JSON key and a
similar string in another file. Both can give the same match count.
The package check uses the extracted programs to confirm the exact
key, file and column before an edit. It also checks that three
invalid requests leave each test checkout untouched.

本版[双语示例](releases/v0.31.0.md#中文)中，丢失引号后可能命中另一份文件，
次数仍然相同。打包时用解压出的程序核对键名、文件与列号，再检查写入结果。
三种无效请求都必须停下并保留原文件和暂存内容。

## 2026-12-16 · Keep quotes in a literal edit

Two terms can lose their quotes in Windows PowerShell 5.1 or Legacy
mode and still match the expected number of times in a different file.
The [pipe example](edit-host.md#preserve-double-quotes-in-a-rename)
keeps both terms visible for approval. The
[PowerShell check](../scripts/quoted-edit-smoke.py) verifies the
reviewed text, the written bytes, the unchanged index and the receipt.
It also tries different terms, a missing term and a missing count in
independent checkouts.

## 2026-12-16 · Review several folders in one Windows command

The Windows help now starts its rename example with two folders and
two file extensions. It shows when to include untracked files and
how to set a known encoding for a folder. The [Windows check](../scripts/writer-smoke.cjs)
runs the displayed command against tracked and untracked files. It
also checks that the same bytes yield different text under UTF-8 and
GBK while the files and the staged entries stay unchanged.

## 2026-12-16 · Verify the Windows 0.30.0 download

The [published CLI](../evals/trials/protocol.md#windows-0300-receipt) passed
57 checks. In 24 separate writer checks the [rename example](releases/v0.30.0.md)
kept a file with protected matches out of the write list. On rollback,
0.29.0 still produced the same preview in Windows PowerShell 5.1 and
PowerShell 7 when using the earlier writer guide.

## 2026-12-16 · Windows 0.30.0 preview

The [rename guide](releases/v0.30.0.md) shows how to protect a whole
line even when the file needs no edits. In the Windows package check
both languages use the same trailing space in the prefix. Omitting the
exception in the second file stops the writer before it writes anything.
The approved run changes two UTF-16LE matches and preserves three others.

Read-only Git scans on Windows can keep sharing concurrent checks in
a dense directory when an unrelated path is deep or the scan sees more
than 32 parent directories. Scattered paths may get no benefit.
The effect on full agent tasks across projects still needs measurement.

## 2026-12-16 · Verify the Windows 0.29.0 download

The [published CLI](../evals/trials/protocol.md#windows-0290-receipt) passed
57 checks. The [release example](releases/v0.29.0.md) changed the intended
UTF-16LE file and left the other two files and Git index untouched. With
17 matching files, two guarded reads recovered the text after the combined
command declined to return it all at once.

## 2026-12-16 · Windows 0.29.0 preview

The [release example](releases/v0.29.0.md) finds two files with identical
matches and reads their headers in one call. Only one qualifies for the
edit. The [package check](../scripts/writer-smoke.cjs) checks which file
changed, both protected occurrences and the staged entries.

For multiple conditions, `verify --expect-all` now compares each file's
digest once. Concurrent Git scans on Windows can share a parent check
when they reach the same directory at the same time. Each file still
gets its own check.

## 2026-12-16 · Verify the Windows 0.28.0 download

The [published CLI](../evals/trials/protocol.md#windows-0280-receipt)
passed 57 checks. The [rollback example](install.md) recovered the same
200 lines with a 16 KiB JSON limit on 0.28.0 and a 100-line limit on
0.27.0. Both versions rejected the continuation after line 1 changed.

## 2026-12-16 · Windows 0.28.0 preview

The [release example](releases/v0.28.0.md) reads the first 136 lines of a
200-line file along with the review. The [package check](../scripts/writer-smoke.cjs)
compares both pages with the original UTF-16 text and checks that changing
line 1 prevents a read from line 137. Another fixture keeps a whole file
out of the write list while verifying every protected match.

## 2026-12-15 · Reuse directory handles while checking small files

The [Windows writer](adr/0008-windows-writer.md#checking-many-files-in-the-same-directories)
can hold parent directories after sampling the first files of an approved
plan or receipt. Each file still gets a fresh handle. The
[scan tests](../src/scope/writer_scan_tests.rs) check directory renames,
budget stops, large files, spelling changes and errors.

## 2026-12-15 · Fit the review and file text in one reply

The [page size](cli.md#fit-a-page-to-the-json-reply) can now account for
paths, Unicode escapes, review rows and Git status. The [CLI tests](../tests/page_bytes.rs)
check exact boundaries and reject changed files on later pages. The
[package check](../scripts/changes-smoke.py) recovers a final setting
from the next page without repeating the review.

## 2026-12-15 · Verify the Windows 0.27.0 download

The [published CLI](../evals/trials/protocol.md#windows-0270-receipt)
passed 57 checks. On the two-file [rollback example](install.md),
0.26.0 returned the same text using a continuation and a read after
the edit. On 0.27.0 the writer kept the receipt when the full text
would have exceeded its output limit. A guarded read recovered it.

## 2026-12-15 · Windows 0.27.0 preview

The [release example](releases/v0.27.0.md) keeps a comment on line 1
and updates a setting on line 101. The [package check](../scripts/writer-smoke.cjs)
compares the verified text with an independent read, including the mixed
line endings, UTF-16LE byte digest and unchanged Git index.

## 2026-12-15 · Keep pytest exception locations

Short and single-line pytest output can now supply locations for errors
such as `KeyError` and `RuntimeError`. The [excerpt checks](../scripts/test-diagnosis.py)
read back the exact bytes on both streams, including a failure between
two unretained regions. [The limits](run.md#read-a-failing-assertion-directly)
for saved excerpts and the rules for incomplete output still apply.

## 2026-12-15 · Choose how many lines to read during review

The first [review page](cli.md#read-named-files-with-a-review) can now
include up to 2,000 lines per file within the existing text budget.
[CLI checks](../scripts/changes-smoke.py) compare the result with a
separate guarded read and keep Git status visible when the text overflows.

## 2026-12-15 · Follow a review across file pages

The [English](writer.en.md) and [Chinese](writer.zh-CN.md) writer guides
show how to request the first page during review and continue from
`next_line`. The [package check](../scripts/writer-smoke.cjs) runs both
examples with a final setting on line 101. It also changes the first
page and checks that the same review ID can no longer read the second.

## 2026-12-15 · Return verified text with a Windows edit

The [Windows writer](edit-host.md#read-the-verified-files-with-the-windows-receipt)
can return the text of explicitly approved targets from the post-write
scan. The [package test](../scripts/writer-smoke.cjs) compares the text
and byte digests with a separate guarded read. The
[failure test](../examples/review/writer.test.cjs) checks that incomplete
verification after writing withholds the text.

## 2026-12-15 · Verify the Windows 0.26.0 download

The [published CLI](../evals/trials/protocol.md#windows-0260-receipt)
passed 57 regression checks. In a separate [rollback test](install.md),
a review and a guarded read on 0.25.0 returned the same file text and
Git inventory as the combined call on 0.26.0. Both versions could
recheck all 12 saved searches and reviews after edits.

## 2026-12-15 · Windows 0.26.0 preview

The [Windows example](releases/v0.26.0.md) reads two files during review
and keeps one comment intact. The [package test](../scripts/writer-smoke.cjs)
checks the documented arguments and runs them against a private checkout.
The [rollback instructions](install.md) show how to read the same files
against the review ID on 0.25.0.

## 2026-12-15 · Protect a whole line in one approved edit

The [Windows help](../src/windows-edit-help.txt) starts by reading named
files during a review. It shows where to put line exceptions and how to
count replacements. The [writer test](../scripts/writer-smoke.cjs)
uses that example with and without exceptions. It checks that both old
names on a protected line remain, verifies the exact UTF-8 and UTF-16LE
bytes and compares the raw index. A later read uses the new receipt ID.
The [agent guide](agents.md) includes a separate preview for callers
who need byte offsets before approval.

## 2026-12-15 · Copy selected Git paths after validation

A search in one directory can encounter many unrelated index entries.
[Scope enumeration](../src/scope.rs) checks each name directly in the
Git output and copies it only when retaining the path. Windows device
names no longer need an uppercase copy. Tests exercise repeated separators,
unsafe parents, Unicode and reserved names. Narrow tracked and working
searches still record the same index digest as the full search.

Local Windows trials found a benefit when many entries lay outside the
selected paths. Small checkouts had mixed results. These tests compare
two builds of Sash and do not measure a full agent task.

## 2026-12-15 · Limit scenario slowdowns in new trials

The [scoring protocol](../evals/trials/protocol.md#interpret-the-report)
keeps the 10% overall target. A routine scenario may take at most 5%
longer than its fastest control. The frozen study allows one slower
scenario per four, rounded down, with one allowed in smaller studies.
Ties use no allowance. The [tests](../evals/trials/test_trial.py)
cover a one-millisecond difference across the threshold, specialists
leading different scenarios and missing comparisons. These synthetic
cases establish no actual product speedup.

## 2026-12-15 · Recheck process exit after the pipes close

A short Windows process can finish writing output just before it exits.
After the pipes close, the [capture loop](../src/process.rs) now requests
at most two milliseconds of sleep for its first check. It then resumes the
usual five-millisecond interval for longer jobs. Windows tests cover a
blocked child, a voluntary exit code of 124 and a descendant that outlives
its parent without holding any output pipes. Git commands, executable
selection and deadlines stay the same.

## 2026-12-15 · Check named files during review

The [source CLI](cli.md#read-named-files-with-a-review) can include the
original files and Git changes with a review. The [CLI tests](../scripts/changes-smoke.py)
compare the individual replies with the combined result, including a
partial read and a failed Git inventory. The [Windows test](../scripts/writer-smoke.cjs)
checks the example in the help text, the approved write and a subsequent
read guarded by the verification ID.

## 2026-12-15 · Verify the Windows 0.25.0 download

The [published CLI](../evals/trials/protocol.md#windows-0250-receipt)
passed 57 regression checks. In a separate [rollback check](install.md),
the two commands on 0.24.0 returned the same file text and Git results
as `read --changes` on 0.25.0, including the error for a damaged index.
Both versions could open and recheck the 12 saved searches and reviews.

## 2026-12-15 · Windows 0.25.0 preview

The [release example](releases/v0.25.0.md) reads a staged UTF-8 file
and an unstaged UTF-16LE file in one call. The [smoke test](../scripts/changes-smoke.py)
checks the two texts, all three Git paths and the raw index, then
confirms that a broken index leaves the file contents available.

## 2026-12-15 · Stop a redundant status scan

Compressed and split Git indexes can produce a listing larger than
the output limit even if the main index file is small. If the index
check fails, [changes](cli.md) reports that error and stops a pending
status scan. Partial inventories still include available changes.
The [process tests](../src/process.rs) check cancellation before launch
and release of a file held by a Windows descendant.

## 2026-12-15 · Overlap independent Windows Git queries

After validating the checkout root and filter configuration, the
[change inventory](cli.md) can inspect index flags and ask Git for
working tree status at the same time. Large local index files keep
the sequential path so a rejected listing can stop before the status
scan. The [tests](../src/changes.rs) cover scheduling, error priority
and the size boundary.

## 2026-12-15 · Inspect files and Git changes in one call

The [combined read](cli.md#read-files-and-check-changes-together) keeps
both results when one is partial or fails. The [checkout tests](../scripts/changes-smoke.py)
compare both reports with separate calls and check the raw index after
each command. A mistyped `sash cat` now suggests a bounded read without
opening the requested files.

## 2026-12-15 · Check the published Windows 0.24.0 files

The [download checks](../evals/trials/protocol.md#windows-0240-receipt)
cover 57 cases on the released CLI. Version 0.23.0 opened and verified
the two reviews saved with `--file-table` in 0.24.0. The
[rollback guide](install.md) explains which options to use for a new
batch on 0.23.0.

## 2026-12-15 · Prepare the 0.24.0 Windows preview

The [release example](releases/v0.24.0.md) keeps a UTF-16LE file
unchanged while renaming two original keys in a UTF-8 file. The
[package check](../scripts/writer-smoke.cjs) verifies the exact example
arguments, both resulting B positions and the original Git index.

## 2026-12-15 · Fit more complete paths in a review

The optional [file table](cli.md#share-the-directory-prefix-in-a-numbered-review)
prints shared directories and column names once. The Windows package
test restores all 64 paths and 256 original positions before approving
a batch. The same numbers then identify all 192 remaining positions
in the verified reply. The default CLI and host output stay unchanged.

## 2026-12-15 · Keep the complete batch receipt in a short reply

When a Windows host retains the original numbered review, it can request
[file numbers in the receipt](edit-host.md#return-file-numbers-in-the-receipt).
The writer still checks full paths before shortening a successful reply.
The [Windows package test](../scripts/writer-smoke.cjs) expands 64 file
numbers and all 192 remaining positions and compares them with the full
receipt. It also checks reversed approvals and a fully protected file.
The initial review still includes the full paths and original lines.

## 2026-12-15 · Find simultaneous renames in Windows help

The Windows CLI, `find` and separate writer now show the same two-rule
example. A read-only review ends with the original rows. A separately
approved edit reports the new source positions in its verified receipt.
The [packaged writer check](../scripts/writer-smoke.cjs) exercises the
help commands with mixed encodings, different line endings and existing
staged content. The [agent guide](agents.md) covers searches where the
host cannot save an ID.

## 2026-12-15 · Compare the released search commands

Both released CLIs found every expected line in the
[Windows search sample](comparison.md#stock-command-line-search).
fastsh finished first in all 24 pairs. The measurement includes
process startup, output capture and exit. An end-to-end evaluation
requires separate [agent sessions](../evals/trials/protocol.md#freeze-before-collecting-observations).

## 2026-12-15 · Check the published Windows 0.23.0 files

The [download checks](../evals/trials/protocol.md#windows-0230-receipt)
tie all 57 observations to the published CLI. The separate writer test
exercises the release example with mixed line endings. The
[rollback guide](install.md)
explains how to recover a numbered multi-rule review if the old reader
reports an invalid result.

## 2026-12-15 · Prepare the Windows 0.23.0 preview

The [release example](releases/v0.23.0.md) shows how to preserve one
original line while changing two names on another. The Windows package
check exercises the numbered approval with the extracted CLI and writer.
Keep both programs and the five optional host modules together.

## 2026-12-15 · Hand off small files together on the first scan

For at least 256 candidates, the [ordered reader](../src/ordered.rs)
starts with individual files. After four small results per active worker
on average, each worker can receive a range of up to four names. Each
path still goes through the ordinary checks and a fresh read.

Results reach the consumer in order. Once a group reaches 64 KiB of
buffer capacity, the worker hands back its prefix and waits. New ranges
return to one file each until enough small results arrive again.
An unfinished range still counts against the scan budget. Tests cover a
partial group at the last permitted file, failed reads, limited thread
availability and uneven buffer sizes.

## 2026-12-15 · Find the review and receipt from Windows help

The Windows CLI, `find` and the separate writer now show the same example.
The [package check](../scripts/writer-smoke.cjs) reads the example from
all three help screens. It runs the review, checks the original rows,
approves three replacements in a disposable checkout and verifies the
receipt against the actual bytes and index. The files include mixed
line endings, UTF-16LE and changes made after staging.

## 2026-12-15 · Review a chain or swap in one host request

The [Node.js example](../examples/review/README.md#propose-simultaneous-renames)
can present all source rows, their proposed exceptions and the exact
numbered Windows command together. A separate decision still selects
the files, count and lines. The host independently projects the final
counts and remaining positions, including matches across joins.
[Windows checks](../examples/review/writer.test.cjs) cover a fully
protected file, a swap and edits during approval. The package test
checks all 192 positions in a 64-file example.

## 2026-12-15 · Reuse parent handles during Windows writer checks

The [Windows writer](edit-host.md#windows-writer-from-source) can hold
parent directories for one verification phase at a time in dense trees.
The [Windows tests](../src/scope/parents.rs) check that a replaced file
is observed through a fresh handle, a directory rename is possible
again after release and a sharing conflict releases earlier handles.
Read-only commands keep their existing sharing behavior.

## 2026-12-15 · Fit a paired approval on the Windows command line

With 64 long paths and 128 protected lines, spelling out the paths alone
can exceed the Windows command line limit. A
[numbered batch](edit-host.md#approve-a-batch-by-file-number) keeps the
full mapping in the original review. The [writer checks](../scripts/writer-smoke.cjs)
exercise both rules across all 64 files, verify every remaining source
position and reject changed rows or damaged evidence before writing.
Use the CLI and writer built from the same revision.

## 2026-12-15 · Apply an approved batch to the original rows

The [Windows writer](edit-host.md#apply-simultaneous-renames-on-windows)
can now use one complete paired review for a chain or swap. Approval
binds every rule in order, the scope, exceptions, count and changed paths.
The [Windows checks](../scripts/writer-smoke.cjs) include UTF-16, GBK,
protected files, wrong approvals and a change to the index alone.
The CLI and MCP have no new write capability.

## 2026-12-15 · Keep the source line with a short pytest assertion

A [short traceback](run.md#read-a-failing-assertion-directly) can put
the file and line before the assertion. Focused capture previously kept
only the message in a long log. The [CLI checks](../scripts/test-diagnosis.py)
read the original byte ranges for short and single-line assertions,
repeat diagnosis from the same record and check the adjacent gaps.
Incomplete output still leaves the result unknown.

## 2026-12-15 · Recover late source positions in a receipt

An ordinary search over both names could lose the receipt after a
correct edit when NEW filled the hit list. Verification now fills
incomplete source groups from the same decoded file. This adds no file
read or saved page. [Paired changes](../tests/pairs.rs) and
[single changes](../tests/native_review.rs) cover an existing target
prefix, a new boundary match, a later UTF-16 file and a changed index.
More than 2,048 remaining sources still prevent a complete receipt.

## 2026-12-15 · Choose protected lines from a paired review

A [complete paired review](cli.md#choose-exceptions-from-a-paired-review)
can support line choices after the initial search. Check
`baseline.keep_on_verify` first and decide before editing. The
[verification code](../src/verify/selection.rs) checks the original
file hash and reapplies the selected changes. The [CLI tests](../tests/pairs.rs)
cover ambiguous GBK bytes, protected source positions, staging changes
and edits that cancel each other out. The saved search stays unchanged.

## 2026-12-15 · Check the 0.22.0 download

The [verified preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.22.0)
passed [57 fixed checks](../evals/trials/protocol.md#windows-0220-receipt)
on the published CLI. The prior version read an ordinary GBK review
but missed two excerpts in a focused log. Both were still available
with the matching reader. The test process ran once.

## 2026-12-15 · Prepare the 0.22.0 Windows preview

The [release notes](releases/v0.22.0.md) cover simultaneous renames,
numbered approvals and focused test output. The [packaging check](../scripts/package.ps1)
now runs the [excerpt tests](../scripts/test-diagnosis.py) against the
extracted CLI. It compares original bytes on both pipes, follows a
saved middle range and checks that missing bytes stay unavailable.
Keep the [matching version](install.md) for records created by the new options.

## 2026-12-15 · Isolate the standalone guide check

An [Ubuntu run](https://github.com/Fanglei-Liu/Sash/actions/runs/49398895078/job/152042915921)
could not start the temporary copy of Sash. The [portability check](../tests/guide_portability.rs)
now runs in its own integration test process. It still copies the built
binary, checks both languages in plain text and JSON, and verifies that
no project instructions change. The other [guide examples](../tests/agent_guide.rs)
run in parallel as before.

## 2026-12-15 · Reserve review space for the names being changed

Existing destination names could exhaust the location budget before
the first source. A [paired review](cli.md#review-the-original-names-in-a-batch)
counts all terms and retains source positions. [Tests](../tests/pairs.rs)
put 2,500 destination rows before a small edit. The full review and
its receipt fit. Too many source matches still prevent a full review.

## 2026-12-15 · Check dependent renames together

Two individually correct edits can cascade into the wrong result.
[Simultaneous checks](cli.md#verify-several-renames-together) use the same
original bytes for every rule. [CLI tests](../tests/pairs.rs) cover swaps
that leave counts unchanged, a missed UTF-16 file, overlapping source names
and a protected row. The [MCP test](../scripts/mcp-smoke.py) reads back
the original page after verification. See [decision 11](adr/0011-simultaneous-literals.md).

## 2026-12-15 · Preserve failure evidence between two noisy tests

The optional [failure capture](run.md#focus-on-failures-inside-a-long-log)
tracks complete rows on each pipe while it drains. The [boundary tests](../src/process.rs)
move both cuts through a UTF-8 assertion and CRLF. The [readback test](../scripts/test-diagnosis.py)
checks three gaps, early navigation, saved byte ranges and an ordinary zero
exit that prints text resembling an error. The default capture limits are unchanged.

## 2026-12-15 · Read a saved assertion without paging through the log

The [test report](run.md#read-a-failing-assertion-directly) can now quote
the compared values or compiler diagnostic even beyond the first preview.
The [readback check](../scripts/test-diagnosis.py) compares the original
bytes on both pipes and after a gap. A missing section stays missing and
the overall diagnosis remains uncertain when output is incomplete.

## 2026-12-15 · Detect Windows commands that cannot start

The [Node host](../examples/review/README.md#windows-command-length)
checks each command before launching a search or requesting write approval.
The [boundary test](../examples/review/review.test.cjs) runs a real quoted
command at the Windows limit. The [batch test](../scripts/writer-smoke.cjs)
checks both approval callbacks on a 64-file selection with 128 protected
lines. A separate numbered CLI review of the same files verifies the
edit and every retained location.

## 2026-12-15 · Keep file numbers stable across a Windows edit

The [numbered review](edit-host.md#approve-numbered-files-on-windows)
lets an agent select long paths by number. The Windows writer checks
the [saved mapping](adr/0010-numbered-windows-selection.md) against a fresh scan, including when the caller keeps
no lines. The [integration tests](../examples/review/writer.test.cjs)
cover protected files, numeric filenames, damaged rows, scope changes,
mixed encodings and staged edits. The two-call example requires a
matching build from source. The 0.21.0 package remains unchanged.

## 2026-12-15 · Shorten the CLI handoff before an edit

The [brief review](cli.md#shorten-a-successful-review) removes repetitive
search metadata from a complete, saved review with OLD matches. The
[regression tests](../tests/native_review.rs) compare all original rows,
surrounding context, encoding rules, counts and the preview with the full
form. They also read a saved page and verify the edit against the same ID.
Both [writer examples](../scripts/writer-smoke.cjs) now use the short
form. Incomplete results still include the full diagnostics.

## 2026-12-15 · Verify the downloaded writer and its instructions

The [0.21.0 receipt](../evals/trials/protocol.md#windows-0210-receipt)
covers 57 checks on the downloaded CLI. The extracted Windows writer
also passed the [edit tests](../examples/review/writer.test.cjs) and
both guide examples. The [Codex check](../scripts/prompt-smoke.py)
now verifies that each writer snippet appears once after the existing
project rule and before the sample request. It uses a temporary profile
and makes no model request.

## 2026-12-15 · Prepare the Windows 0.21.0 preview

The [ZIP](releases/v0.21.0.md) pairs the CLI and separate Windows editor.
The build checks both versions and runs both writer guides after extraction.
It then loads the extracted Node.js session for a declined request and
an approved edit. The [packaging decision](adr/0009-package-windows-writer.md)
keeps the Python script available, preserves explicit approval and adds
no automatic writer selection or MCP write tool.

## 2026-12-15 · Review the search and get a verified Windows edit in two calls

The native writer accepts the same short approval fields as the Python
editor. The [Windows smoke test](../scripts/writer-smoke.cjs) runs both
languages of the new writer guide in disposable repositories. The
[integration tests](../examples/review/writer.test.cjs) give two files
identical bytes that mean different things under GBK and UTF-8. Only the
approved GBK target changes. The receipt includes every protected position.
This tests the handoff and the resulting files. Agent completion time
still needs a separate comparison.

## 2026-12-15 · Check the result of a single pass before writing

Changing `assets//` to `assets/` in `assets///` leaves a match. The
default session now catches this before approval. When the user wants
[one pass](../examples/review/README.md#replace-each-original-match-once),
the host can display and verify those positions. The [tests](../examples/review/review.test.cjs)
cover adjacent edits, equal counts at different columns and the 2,048
position limit. The [Windows writer](../examples/review/writer.test.cjs)
and [Python editor](../examples/review/session.test.cjs) exercise the same policy.

## 2026-12-15 · Run an approved session with the Windows writer

The [session example](../examples/review/README.md#use-the-windows-writer)
accepts an explicit path to the separately built `sash-edit.exe`.
The [Windows tests](../examples/review/writer.test.cjs) exercise both
approval flows with staged edits, protected lines and mixed encodings.
They also check refusal before launch and a failed position check after
writing. A failure never triggers a second writer.

## 2026-12-15 · Review the proposed command alongside the original lines

The [source host](../examples/review/README.md#review-a-literal-rule-and-command-together)
can prepare a literal rule and show one complete review to the approver.
The [session tests](../examples/review/session.test.cjs) cover a fully
protected file, changed exception lines with equal counts, reordered
targets and a change during approval. Matching counts alone cannot
authorize an edit. No timing claim follows from reducing the number
of agent requests.

## 2026-12-15 · Compare complete tasks with specialist workflows

At this stage, the trial protocol required 10% less total time per
correct routine task and no regression in any predeclared scenario.
Newer studies use the [revised limits](../evals/trials/protocol.md#interpret-the-report).
A specialist can set a scenario's
floor even when another control leads overall. Trials without an existing
competitor workflow stay preliminary. Batch wins and timing intervals
remain descriptive. Quality, tail and safety checks still apply. The
[synthetic tests](../evals/trials/test_trial.py) check the arithmetic
and cannot establish an observed speedup.

## 2026-12-15 · Keep a rename in one host session

The optional [Node.js session](../examples/review/README.md#run-one-approved-rename)
reuses the reviewed literals, file names and launch settings. A caller
returns the original ID, file numbers, edit count and any protected
lines. The trusted host sees the entire command for approval. The
[tests](../examples/review/session.test.cjs) check refusal, simultaneous
requests, drift during approval and a new match across an edit boundary.
The last case preserves evidence of the completed write and fails the
position check. The example makes no timing claim.

## 2026-12-15 · Verify the 0.20.0 download

The [published Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.20.0)
passed [57 fixed checks](../evals/trials/protocol.md#windows-0200-receipt).
A separate [Codex RPC check](../scripts/codex-smoke.py) reviewed five
occurrences, protected two on one line and verified three edits. All
five OLD positions remained visible because the replacement contained
OLD. Making a previously unmatched file unreadable prevented a
successful review or receipt. The test uses an isolated Codex home
and sends no model request. Agent completion time remains unmeasured.

## 2026-12-14 · Windows 0.20.0 preview

The [release notes](releases/v0.20.0.md) cover grouped MCP review,
receipts and optional CLI and MCP previews. The package check reviews
101 occurrences and rejects a count of 100 without the separate line
selection. After the editor gets that selection it must report the
single remaining occurrence at line 202, column 3. The separate native
writer remains a source example.

## 2026-12-14 · Review all matches over MCP

An agent can request [all original rows](mcp.md#review-a-literal-change-and-get-a-receipt)
and later check the final bytes, staged entries and remaining locations
with the original ID. Both CLI and MCP can [suggest a selection](cli.md#preview-a-literal-rule)
when the user specified a literal rule. Approval stays with the host.
The MCP server reuses the text it measured for the response limit.
The [stdio checks](../scripts/mcp-smoke.py) exercise missing evidence,
protected lines, unrelated staging changes and oversized responses.
Tasks that already fit in one search and one check save no calls.

## 2026-12-14 · Keep the checks in one Windows writer

The [source example](edit-host.md#windows-writer-from-source) uses the
existing plan and receipt library calls. After approval it avoids starting
Python and two CLI processes. It still checks the whole selected scope
and repository-wide staged entries. The [integration tests](../examples/review/writer.test.cjs)
include a write that succeeds but produces too many remaining locations
for a complete receipt. The host stops and lists the written file.
No agent completion-time claim or release change accompanies this example.

## 2026-12-14 · Preview a selection before approval

The [optional host](../examples/review/README.md#preview-a-literal-selection)
can count edits and list file numbers and protected lines from a
complete review. A literal prefix only applies at the start of a line.
A missing prefix match stops the suggestion. The caller still supplies
a separate choice, approves the expanded command and checks the receipt.

The [integration test](../examples/review/prepare.test.cjs) checks a
GBK file with two protected occurrences and a UTF-16LE file with both
retained and edited lines. It verifies the bytes, remaining positions
and unchanged Git index. The helper cannot infer which comments to
preserve. We have not measured its effect on agent completion time
against an equally configured host.

## 2026-12-14 · Verify the 0.19.0 download

We verified all three published build attestations and compared the
extracted executable with the tested Windows build. All
[57 fixed checks](../evals/trials/protocol.md#windows-0190-receipt)
passed. The downloaded CLI and editor also passed the separate
edit and read-only MCP checks. The optional host example ran from
the source tree. The release package has not changed.

A separate upgrade check reproduced the false absence with the
0.18.0 executable. The new reader marked the historical page
incomplete and refused content checks until a fresh search found
both occurrences. The earlier reader rejected records with literal
encoding paths, including focused and selective results. These
compatibility checks do not measure agent task time.

## 2026-12-14 · Prepare the Windows 0.19.0 preview

The [release notes](releases/v0.19.0.md) include a migration check
for searches affected by a current-directory prefix. To update Sash
itself, we reviewed five version references in three files, used the
editor with a verified receipt and independently compared each file
with the expected bytes. Staged entries stayed unchanged.

## 2026-12-14 · Select files and decoders without writing globs

The same hit count can identify different files. An encoding glob
containing `[A].ini` can match `A.ini`. With `--encoding-path`, brackets
are part of the name. The [native host test](../examples/review/native.test.cjs)
edits one GBK file while preserving the neighboring UTF-8 file containing
identical bytes. [Selection tests](../tests/typed_scope.rs) also exercise
missing prefixes, fixed commits and new files during verification.

## 2026-12-14 · Prevent a false absence after a GBK override

We reproduced a missed match on the 0.18.0 download. With the bytes
`C2 A9`, `legacy/**/*.ini=gbk` found two occurrences of 漏, while the
same pattern prefixed by `./` found none. Verification incorrectly
passed the absence check. The CLI and read-only MCP tools now normalize
the rule before the first scan and save the effective pattern.
[Regression tests](../tests/encoding_scope.rs) cover the original
bytes, ordered rules, plans, guarded reads and old observations.
[Upgrade guidance](encoding.md#current-directory-prefixes) explains
when a fresh search is required.

## 2026-12-14 · Verify the 0.18.0 download

We verified all three published build attestations and compared the
extracted executable with the tested Windows build. All
[57 fixed checks](../evals/trials/protocol.md#windows-0180-receipt)
passed. The downloaded CLI and editor also passed the separate
edit and read-only MCP checks. The optional host example ran from
the source tree. The release package has not changed.

A separate replay read the same GBK review in 0.16, 0.17 and 0.18.
All three opened the new verification page and rejected a misplaced
edit with the correct replacement count. These compatibility checks
do not measure agent task time.

## 2026-12-14 · Check for only the selected exceptions

The [source example](../examples/review/README.md#require-only-the-protected-positions)
can compare every remaining path, line and column with the original
protected positions. A caller can require this condition during
selection. The host still displays the full command and waits for
approval. A failed check leaves the original reply available for
inspection. The CLI, editor, MCP tools and release package are unchanged.

## 2026-12-14 · Prepare the 0.18.0 Windows preview

We used a local development build to update the package version,
lockfile and installation commands. A native review with a page
limit of one showed all five occurrences across three files. After
approval the editor reported exactly those changed files and no
remaining old versions in scope. An independent comparison checked
the expected bytes and original Git index entries.
[Release notes](releases/v0.18.0.md) explain what to check when
a new name still contains the old name.

## 2026-12-14 · Connect native review and verification in a host

The [Node.js example](../examples/review/README.md#two-calls-from-a-host)
now accepts a complete native review, checks every line and column, and
expands the caller's choices into a full argument list for approval.
The approved editor supplies the verified paths and positions in the
second host request. A [working-tree test](../examples/review/native.test.cjs)
checks a protected file, an untracked UTF-16 file and an existing staged
change. The paged adapter remains available for older installations.

## 2026-12-14 · Report the final positions during verification

A new name can still contain the old name. For example, replacing
`code` with `item_code` can leave one match per edit. Reading the
first 20 examples in a successful summary cannot tell a caller where
every match remains. [`verify --receipt`](cli.md#get-every-verified-location-in-one-response)
uses the complete set of retained OLD coordinates from that check.
It also reports the actual changed paths. No further page reads are
needed on success.

The [tests](../tests/native_review.rs) cover a match formed at an
edit boundary, a wholly protected file, a changed index and a result
with 2,049 positions. The last case preserves both individual checks
but refuses an incomplete list. The optional [editor](edit-host.md)
checks support before any write and never retries to obtain a receipt.

## 2026-12-14 · Check the 0.17.0 download and protected lines

All [57 fixed checks](../evals/trials/protocol.md#windows-0170-receipt)
passed on the published Windows executable. The verified release
archive also passed the packaged editor and read-only MCP checks.
These results cover specific regressions. Measuring agent task time
still requires a separate study.

We reproduced a case where two GBK byte sequences display as the same
euro sign. A review can show both lines but may lack the evidence
needed to select an exception later. The [new test](../tests/native_review.rs)
repeats the search with a protected line, then checks that verification
rejects an edit which changed its bytes without changing its appearance.
The source guides now explain how to repeat the search without
`--review` and check the new result before writing. The downloadable
0.17.0 guides predate this clarification.

## 2026-12-14 · Prepare the Windows 0.17.0 preview

For this [preview](releases/v0.17.0.md), we used native review on
the two Cargo files and the installation guide. A one-hit saved page
size still yielded all five version occurrences in one response.
The optional editor changed those five positions. An independent
comparison checked all three files and the original staged entries.

The package check uses the extracted executable to review 101
settings with their section headers. It passes that same ID to
the extracted editor, protects the archive section and checks the
other 100 changes. Both packaged READMEs link to the host example
in the corresponding source tag.

## 2026-12-14 · Review a repeated setting in one CLI call

The same setting can appear under several section names. With
[`find --review --context 1`](cli.md#review-all-old-lines-together)
the caller can read the section names and all OLD positions from
one scan. Each matching line appears once with its full column list.
The result ID still opens ordinary saved pages and supports the
existing exact edit checks.

[Integration tests](../tests/native_review.rs) cover a line split
across pages, 2,048 retained matches, refusal at 2,049, and two GBK
byte sequences that display identically. A rewrite of unrelated bytes
still fails the exact check.

## 2026-12-14 · Review all saved matches together

One line can straddle two result pages. The optional [host example](../examples/review/README.md#review-more-than-one-page)
now gathers all pages of a complete OLD search before numbering files
and checking line exceptions. A single page requires no follow-up call.
The existing single-page entry point still refuses incomplete results.

The [three-page test](../examples/review/pages.test.cjs) splits a line
between hits 100 and 101, preserves two OLD matches on one UTF-16
line, and checks all 199 replacements and the raw Git index.
Mixing search IDs or skipping a page prevents selection.

## 2026-12-14 · Recover the full list after a verified edit

The editor can finish all writes even when its summary shows only the
first 20 paths. Long paths can fill the byte limit earlier. The optional
[host example](../examples/review/README.md#recover-a-shortened-result)
checks the original write list against the selection, verified count
and prefix. Only missing OLD locations require saved pages.

The [integration test](../examples/review/readback.test.cjs) changes 100
occurrences in 21 files. Each replacement contains the old text twice.
Two saved pages supply the 200 remaining locations. A change to the last
file makes the second page stale and stops collection.

## 2026-12-14 · Review long paths once

Repeated directory names make it easy to mistype an approved file or
line. The [host example](../examples/review/README.md) groups one full
page of OLD matches by file. It checks explicit selections against that
page and expands the full argument array before approval. A separate
receipt check rejects partial writes and truncated result lists.

The [demo](../examples/review/demo.cjs) runs on two disposable checkouts.
One keeps an original line, the UTF-16 BOM and staged entries. In the
second, a file changes after review and the plan refuses the entire edit.
The editor, CLI and MCP interfaces retain their existing permissions.

## 2026-12-14 · Report why an edit stopped

On a disposable Windows checkout, a search stopped at a configuration
file with an embedded NUL. The caller made a second request to inspect raw
bytes, list files and compare Git entries. The original control-character
message left the specific character ambiguous.

The [search response](cli.md#check-staging-after-a-stop) now distinguishes
decoded NUL and compares staged entries when the incomplete search saved
a usable two-literal baseline at the Git root. The comparison costs extra
Git reads on that path only. An integration test checks that a good hit
survives alongside the gap and a matching index. No write permission or
coverage verdict changes. A single example cannot establish a speedup.

## 2026-12-14 · Verify the 0.16.0 Windows download

All three [published files](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.16.0)
matched their build attestations. The extracted editor matched the
reviewed source. The [57 fixed checks](../evals/trials/protocol.md#windows-0160-receipt)
passed on the released executable. Two reads recovered the clipped
marker with one child invocation.

We also ran the packaged editor on disposable working copies. It
preserved a partially staged file, handled a protected line in a new
file and stopped after a simulated sync failure. A later change to
another file failed verification. The GBK tests exercised a choice
made after the original search and rejected a different protected
line at the same match counts. These checks cover behavior. They
cannot establish how fast an agent will complete a real task.

## 2026-12-14 · Prepare the Windows 0.16.0 preview

For this [preview](releases/v0.16.0.md) we reviewed a search for five
version references in the two Cargo files and the install guide. A
separate copy of the editor used that ID and an explicit list of three
files. Verification passed. We also compared the resulting bytes with
an independent projection and checked the full staged entries before
making the remaining documentation changes.

The archive smoke test runs the optional script and executable from
the extracted ZIP. An existing editor remains a good choice for simple
changes. No independent study has established a speed advantage for
the host.

## 2026-12-14 · Review GBK exceptions on the original search

In a mixed-encoding migration, a caller may need to read the old lines
before deciding which historical comments to preserve. A saved search
can now [support this decision](adr/0003-protected-lines.md) for GBK
when each original OLD interval survives re-encoding byte for byte.
The caller still checks `baseline.keep_on_verify`. This saves a second
search in eligible cases. A missing flag keeps the existing workflow.

The [plan checks](../tests/plan.rs) compare a choice made on the original
search with the same choice made up front, including a GBK character
whose second byte looks like an ASCII hit. The MCP smoke test exercises
a one-time selection in an untracked GBK file and checks staged entries.

## 2026-12-14 · Run a reviewed edit without generating a writer

After an ordinary search, a caller can supply the original ID, approved
paths, literal pair, scope and replacement count to an optional
[Python host](edit-host.md). One invocation runs a fresh plan, preflights
the entire batch, writes and checks the result. It adds Python startup
and a plan scan. Keep ordinary editor workflows when they fit the task.

The [host checks](../scripts/edit-smoke.py) use the CLI on disposable
Git projects. They cover UTF-8, both UTF-16 byte orders, GBK, protected
lines, new files and partial staging. A simulated failure on the second
sync left one completed path and one uncertain path. A change after the
last sync failed verification with the completed paths still visible.
Neither failure retried. We have no independent timing result for an
agent using this workflow.

## 2026-12-14 · Check the published 0.15.0 executable

The [Windows preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.15.0)
passed the [fixed suite](../evals/trials/protocol.md#windows-0150-receipt).
All three release assets matched the build attestations. On a
four-encoding example, a host applied the eight planned edits and
preserved a protected line. The original ID verified the resulting
bytes and unchanged staging.

The [download measurements](../evals/README.md#windows-0150-download)
include both fast and slow cases. Ten pages with 950 occurrences took
125.77 ms median and a first-call plan took 56.55 ms.
For a single page of 48, ordinary hits took 32.69 ms and the plan
took 54.86 ms. Keep the regular search for small reviews.

## 2026-12-14 · Prepare the Windows 0.15.0 preview

[The preview](releases/v0.15.0.md) adds read-only byte plans and an
optional Git executable setting for trusted hosts. To prepare it we
ran the development build on the two Cargo files and the install guide.
A single plan covered five version changes. The host checked the three
original files and target images before writing. Exact verification
against that ID passed with unchanged staged entries before further
documentation edits.

The archive check now exercises the packaged executable on an isolated
UTF-8, UTF-16 and GBK replacement, including a protected line. The
[local measurements](../evals/README.md#collecting-byte-ranges) describe
specific inputs and process costs. Full agent trials remain open.

## 2026-12-14 · Measure Git startup inside a checked edit

A small edit starts Git once to list candidates and twice to verify
the files and final inventory. On one Windows installation, selecting
the same Git installation's underlying executable saved a median of
25.52 ms per pair on a five-file fixture and 26.33 ms with 1,029 files
in scope. In the larger fixture three of twelve pairs favored the default.
[Results and method](../evals/README.md#git-for-windows-startup).

The [host setting](cli.md#select-a-git-executable) is optional. The
wrapper can affect user configuration, so Sash keeps the existing PATH
lookup by default. An explicit invalid path stops Git discovery. The
read-only MCP tools accept no executable parameter.

## 2026-12-14 · Collect original byte ranges without paging

An editor that needs every occurrence can spend more time fetching
saved pages than searching. In [one Windows check](../evals/README.md#collecting-byte-ranges)
with 950 matches, fetching ten pages took 120.35 ms. A
[first-call plan](cli.md#plan-literal-edits) took 55.26 ms and included
an expected hash for each changed file. With 48 or 250 matches the
page workflow was quicker. Use ordinary hits for context. Use a separate
plan only when a previous search must still match or a decision depends
on its hits.

[The design](adr/0006-byte-plans.md) shares the byte projection with exact
verification. One regression joins two GBK spans into the UTF-8 BOM.
The resulting bytes would agree with the hash but the file would no
longer decode under the saved rule. The projection now rejects this
before the host writes. [Run the isolated example](../scripts/plan-demo.py)
to check the successful path from a plan through the original ID.

## 2026-12-14 · Choose the encoding on the first search

In a mixed UTF-16 development task, two agents checked the help before
searching for the text to replace. The help gave the page limit but
omitted BOM detection. Both [edit guides](agents.md) and the CLI and MCP
search descriptions now explain the defaults. A regression test reads
both UTF-16 byte orders without overrides and checks the page boundary
and original byte offsets.

With the revised guidance, two more agents started with the search and
finished in two host calls each. One still repeated the search after
verification. The agents reported these counts on copies of one task.
Those counts cannot establish an elapsed-time advantage.

## 2026-12-14 · Windows download and line ranges

The [0.14.0 review](../evals/trials/protocol.md#windows-0140-receipt)
combines 54 local checks, two release-host link checks and recovery
from a clipped command. In a [four-range check](../evals/README.md#independent-line-ranges)
on the same download, four Sash processes took a median of 55.97 ms.
One request covering all four ranges took 13.69 ms. Both measurements
used direct CLI calls.

The [edit guide](edits.en.md) now distinguishes looking up locations
from preparing a byte edit. When a caller needs each hit's hash and
offsets, requesting full hits up front can avoid a follow-up page.
Recheck all target bytes before writing.

## 2026-12-14 · Windows 0.14.0 preview

For this [preview](releases/v0.14.0.md) we used one guarded read to
inspect the three different ranges containing package and installation
versions. The subsequent exact check confirmed all five substitutions
and unchanged Git staged entries. The first attempt stopped before writing
because we checked a selected-pattern field on an unfiltered search.
Both edit guides now name the field to use without `--hit-pattern`.
The archive check now exercises
out-of-order ranges, stale reads, a directional line ending hint and
byte delivery from saved stdout.

## 2026-12-14 · Read only the lines needed for a decision

The CLI and read-only MCP accept [independent ranges](cli.md#read-different-ranges-together)
in a single request. A [saved search](adr/0005-guarded-ranges.md) can supply the expected digest and
encoding for each path. One changed file leaves the other items usable.
The [Windows measurement](../evals/README.md#independent-line-ranges)
separates the cost of starting a shell from launching Sash.

## 2026-12-14 · Explain a failed byte check

If converting only the current file's line endings would reproduce all
expected bytes, [exact verification](cli.md#diagnose-a-line-ending-mismatch)
now reports the direction. The file still fails. The diagnostic reuses
the existing second read and never changes workspace bytes. The
[Git fixture](../evals/README.md#git-patches-and-line-endings) covers
successful patch applications with differing bytes and unreadable text.

## 2026-12-14 · Reuse stdout without a text conversion

The development CLI can [send retained bytes](run.md#send-saved-stdout-as-bytes)
from a successful run to a separately approved receiver. A missing range,
failed producer or incomplete input stops the transfer before launch.
The [Windows check](../evals/README.md#native-byte-transport) compares the
receiver's byte count and digest in both PowerShell versions. The read-only
MCP interface is unchanged.

## 2026-12-14 · Check staging after a stop

The CLI and read-only MCP can [check staging alone](cli.md#check-staging-after-a-stop)
when an agent skipped an edit. This preserves the original search gaps
without rerunning a file check. [Two Windows fixtures](../evals/README.md#checking-staging-after-a-stop)
measure the cost of this narrower question. The bilingual edit guides
also show when to combine host operations and when to stop.

## 2026-12-14 · Choose exceptions from the original hits

The development CLI and read-only MCP can [verify a selection](cli.md#choose-protected-lines-at-verification)
without repeating an eligible search. Check the original lines before
editing. The [design](adr/0003-protected-lines.md) keeps saved searches
unchanged and validates the old and new bytes. On a [48-file fixture](../evals/README.md#choosing-lines-after-the-search),
the command count fell from three to two. The time saved applies to
that workflow on a warm filesystem. Agent time remains unmeasured.

## 2026-12-14 · Windows 0.13.0 download

The [published archive](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.13.0)
passed [57 fixed checks](../evals/trials/protocol.md#windows-0130-receipt).
We checked provenance for the archive, dependency list and checksums,
then matched the extracted executable with the release job.

The new reader opened saved pages from 0.6.0 onward and kept older
index evidence gaps visible. Both 0.12.x releases and 0.13.0 read each
other's protected-line baselines and rejected a same-count edit at
the wrong location. Only the new reader supplied the edit summary.

Isolated Codex RPC, both languages and four scripted workspace edits
passed with the downloaded binary. The scripts checked changed paths
and remaining OLD locations, including the two protected version
strings. An extra byte and a staging change were rejected separately
on each fixture. The release stays in preview pending full agent trials.

## 2026-12-14 · 0.13.0 Windows candidate

We checked the release edit with the new summary before building the
package. Five occurrences changed in the manifest, lockfile and install
instructions. The only remaining 0.12.1 in that selection belonged to
`linux-raw-sys`. The staged entries matched their pre-edit digest.

The preview combines the [edit report](cli.md#report-the-changed-files),
the [standalone instructions](agents.md) and a
[decoding improvement](../evals/recheck.md#reusing-decoded-text).
The performance experiment compares matched development builds.
The small-file and full-session questions remain open.

## 2026-12-14 · Ship the edit instructions with the CLI

Three local development agents received the earlier short instructions
and a trusted executable path on separate disposable workspaces. We
checked final files and Git state independently. All three reports
identified the changed paths, remaining old names and unchanged staged
entries. The agents reported two shell calls for TypeScript, three for
mixed encodings and six for a selective version update. In the last
case a fixed-column assumption stopped an edit after two files. The
agent finished the third file before rechecking. This exercise reused
development cases without a timed control.

The [focused guide](agents.md) now asks for all targets to be checked
before writing. A standalone executable prints the reviewed text in
English and Chinese. Local Codex prompt inspection found each snippet
once after an existing project rule. Scripted replay from the exported
guides passed the four development fixtures. Whether the new wording
prevents the partial-write mistake in practice remains open.

## 2026-12-14 · Decode once per observation

Saved searches decoded a matching file again to hash the expected
replacement. The projection now borrows the validated input of that
scan. Later reads validate their own bytes, even if they decode to the
same text. A regression test checks two different GBK spellings of the
euro sign and rejects a later malformed sequence.

Across two [Windows comparisons](../evals/recheck.md#reusing-decoded-text),
the time for search and exact recheck fell 20.46% on large GBK files,
13.30% on UTF-16 and 11.88% on UTF-8. The small-file controls differed
by less than 2% in aggregate. Most of the cost on a large tree of small
files remains. These are local CLI timings.

## 2026-12-14 · Report exactly what changed

An agent reporting a rename needs the files that actually changed and
the old names that remain. The first page can omit both. The new
[edit summary](cli.md#report-the-changed-files) uses the verified file
hashes and current matches. It adds no filesystem reads.

With scripted decisions in Windows Codex, all four development fixtures
returned the expected file lists in the compact recheck. The package
update reported three changed paths and two remaining version strings.
The other three reported zero old matches. In separate executable tests,
an extra byte suppressed the summary on each fixture. A staging change
preserved the byte evidence and failed the overall check in all four.

On the [48-file fixture](../evals/compact_replies.py) with eight changes,
combined compact stdout grew from 2,422 to 2,783 bytes compared with
0.12.1. Full output grew from 5,495 to 5,856 bytes. The extra 361 bytes
give the caller the file list. Whether agents skip a follow-up command
or finish sooner remains unmeasured.

## 2026-12-14 · Windows 0.12.1 download and shorter edit instructions

The [download](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.12.1)
passed the [expanded suite](../evals/trials/protocol.md#windows-0121-receipt).
We verified the three published files against the release workflow,
tag and commit. We also read saved searches from 0.6.0 onward. Version
0.12.0 and the patch could each read the other's protected-line search
and reject the same-count edit at the wrong location.

The development sessions below repeated searches and Git checks. We
added [optional project instructions](agents.md) for literal edits that
must preserve staging. We then replayed four fixtures using **scripted
decisions** with local responses in Windows Codex CLI 0.177.4. The
English and Chinese snippets loaded in full. The script requested the
initial search, then grouped the edit and exact recheck in a
second shell request. The package update needed one additional search
to protect two lines. All four final trees and staged entries matched.
An independent executable replay rejected both an extra byte and a
staging change on each fixture.

The host replay required a separate Codex workspace. Starting a nested
Windows desktop inside the outer sandbox failed before the first shell
command. This exercise tests whether a short sequence can work. It
cannot show how often an agent will choose it or how fast it will be.

## 2026-12-14 · 0.12.1 Windows candidate

The version edit had five old references and one pre-existing match
for the new version. The exact check confirmed all five substitutions
and unchanged staged entries. Independent byte and Git comparisons
agreed. The [release notes](releases/v0.12.1.md) describe which older
results require a new check.

The [0.12.0 Windows comparison](../evals/recheck.md#0120-release-binaries)
shows the latest release improved combined time on the larger fixture
relative to 0.11.1. The combined p95 increased. The experiment
measured two CLI calls on a fixed fixture.

## 2026-12-14 · Two CLI checks missed by the 0.12.0 suite

A Windows Codex session asked for both presence and unchanged staging.
The CLI reported a pass for presence alone. The agent then made a
separate exact check and the final files and index were correct. A
[new control](../evals/trials/search_checks.py) deliberately stages an
unrelated change. Now the mixed command exits 3 without a verdict, and
the exact check fails on staging even when the replacement passes.

An argument-order review also found that `sash --json output ID --raw`
could emit bytes from a saved process. The
[process check](../evals/trials/process_checks.py) exercises both JSON
flags in both positions on a saved run. The fixed suite now has 57
checks. See the [historical 55](../evals/trials/protocol.md#windows-0120-receipt).

### Four development tasks on Windows

Four development runs offered Sash 0.12.0 and its CLI guide to
Codex CLI 0.177.4 with GPT-6.2 Sol at medium reasoning. Each worker
chose its tools in an isolated Git workspace. The table shows the
Sash condition only. Elapsed times include the input-count guard.

| Change | Observed outcome | Shell commands |
| --- | --- | ---: |
| Rename a Rust function | Completed in 25.44 s | 10 |
| Update one package version | Interrupted | 4 |
| Edit mixed-encoding profiles | Completed in 61.92 s | 14 |
| Update module settings | Interrupted before the first command | 0 |

The local evaluation bridge reported a file error twice. Both incomplete
runs remain in the record. The two completed runs passed independent
file and Git checks and a review of their reports. Network time for
input counting varied substantially. This small sample cannot establish
reliability or speed.

In the profiles task, the agent missed a known encoding on its first
search and repeated checks. The revised
guide puts encoding next to scope and separates exact verification from
presence. Next, test whether the first search and one exact recheck
can supply enough evidence without extra inspection.

## 2026-12-14 · 0.12.0 Windows candidate

We used Sash to check the [release edit](cli.md#preserve-specific-lines)
in this repository. With one line of context, the first search showed
the package names above the three matching Cargo.lock entries. We
protected the two unrelated versions in a fresh baseline, edited the
three files, then checked the bytes and the entire Git index together.
The counts went from [7, 0] to [2, 5]. All five intended replacements
matched. We also compared the full files and staged entries independently.
This is a development example from the project itself.

## 2026-12-14 · Preserve unrelated versions in an exact edit

The 0.11.1 version string occurs seven times in three release files.
Two matches in Cargo.lock belong to strsim and wasi. A global replacement
would change unrelated dependencies. Checking the two counts alone could
accept the right number of changes in the wrong places.

[Protected lines](cli.md#preserve-specific-lines) fix the intended
exceptions before the edit. The [release fixture](../tests/selective_cases.rs)
requires five byte-exact changes, checks staged entries and rejects a
swap with the same totals. Ordinary presence checks still find both
protected occurrences.

## 2026-12-14 · Put saved log positions ahead of the preview

The [log replay](../evals/output_pages.py) captures 8 KiB each on
stdout and stderr. On the first full JSON page, `next_offset` moved
from byte 8328 in 0.11.1 to byte 121 and `text` from 8465 to 194
(zero-based). Plain output shows both reads before the excerpts.
With a gap, the first retained tail byte was 3584. Requests for
missing byte 1024 failed explicitly. Both versions recovered the
two end markers with one child invocation per case. This measures
where a reader can find the next command, not agent retry rates.

## 2026-12-14 · Preserve JSON values across PowerShell code pages

We sent two Unicode files through `sash read` and `ConvertFrom-Json`
using Windows PowerShell 5.1 and PowerShell 7.7. Each ran in isolation
with output code pages 936, 1252 and 65001. The UTF-8 control succeeded
in both shells. With the other settings the CLI exited successfully,
yet six replies changed both file name and content and two did not parse.
The SHA-256 string still matched in all six damaged replies.

All twelve [pipeline cases](../evals/json_handoff.py) matched the original
data with [`--ascii-json`](cli.md#reading-an-observation). Both direct
UTF-8 controls matched too. The two responses grew from 326 to 363 bytes
and from 288 to 314 bytes. Use ordinary JSON with a known UTF-8 reader.

## 2026-12-14 · Check the final file name on an attribute handle

After the independent content check, the final Git inventory can now
inspect the leaf and its normalized name on a single Windows handle
without requesting data access. A case-only rename in the interval
still prevents confirmation. Replacing a file with a directory or
locking its contents also leaves that file unconfirmed.
Two [working-scope runs](../evals/recheck.md#checking-the-final-git-inventory-without-reading-content)
reduced verification time by 7.94% and 8.94% at 768 files. The small
fixture showed little change.

## 2026-12-14 · Rechecked the 0.11.1 download

The [55 fixed checks](../evals/trials/protocol.md#windows-0111-receipt)
passed on the published Windows executable. On the 768-file fixture,
search and two presence conditions took
[15.67% less total time](../evals/recheck.md#0111-release-binaries)
than 0.11.0. These are local CLI measurements. Agent task time
remains unmeasured.
Fanglei-Liu and Yue3335 designed the search scope, encoding rules
and post-edit checks exercised here.

## 2026-12-14 · 0.11.1 Windows candidate

The release check stopped before writing because it assumed that the
new version had no previous matches. The lockfile already contained
`0.11.1` in the versions of `strsim` and `wasi`. We checked those entries
and repeated the search. It retained all five old locations. After
editing, the counts changed from [5, 2] to [0, 7]. Exact replacement
and staged entry checks passed. Independent byte and index checks
confirmed that both unrelated versions were untouched.
There are no changes to CLI options, MCP tools or saved result formats.

### Recover failed test names on the first call

Eight controlled Windows failures used Rust libtest with and without
`-q` and `--nocapture`, and pytest with ordinary, spaced and parameterized
names and shorter output. The 0.11.0 download reported four complete
names and three matching source lines. The local development build
reported eight names and six matching lines. In two cases the panic
was on stderr and the name on stdout. We left the lines unset.
Each test ran once and its two saved diagnoses matched the first.
These development examples do not measure agent performance.
The [fixture script](../scripts/test-diagnosis.py) includes a quiet
Rust test and a pytest case with both separators.

## 2026-12-14 · Inspect the Windows file before reading its bytes

On canonical drive paths, inspect the leaf on the handle that supplies
the data. Keep per-file ancestor checks and the final spelling check.
An alternative prototype cached names from each directory. A case-only
rename made its spelling check stale, so that approach was discarded.

Two [paired runs](../evals/recheck.md#checking-the-leaf-before-reading)
saved 14.4% and 13.4% of the combined CLI time at 768 files. At 48 files
one run was slower overall. The direct read fixtures also exercise
directory junctions and symbolic links.

## 2026-12-14 · Rechecked the 0.11.0 download

The [preview](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.11.0)
passed the original 54 checks and a new
[selected location check](../evals/trials/search_checks.py).
The executable SHA-256 matched the
[Windows job](https://github.com/Fanglei-Liu/Sash/actions/runs/49163443955/job/151237440145).
The extra case puts 2,050 destination matches before two old names
in a tracked GBK file and a new UTF-8 file. Replacing both names leaves
the destination count unchanged because the new name occurs inside the
old one. Adding a newline to a third file still fails the exact check.
The [trial scorer](../evals/trials/README.md) treats a 54-check receipt
as incomplete under the expanded suite. These are regression checks.
End-to-end agent performance remains open.

## 2026-12-14 · 0.11.0 Windows candidate

Used the new selection on the two Cargo files and the installation
guide. The first page contained all five source locations. Both the
exact substitution and the staged entry checks passed, corroborated by
independent file and index comparisons. The new version had no existing
matches in these files. This rehearsal tests compatibility only.

## 2026-12-14 · Keep the old name visible during a migration

A common destination can fill the first page and even the entire
retained hit list. The optional [hit pattern](cli.md#keep-locations-for-one-pattern)
selects locations before those limits in both CLI and read-only MCP.
The search still counts every term. A test puts 4,201 destination
matches before the two source hits and then changes a destination-only
file. The exact check still rejects the unintended edit.

## 2026-12-14 · 0.10.0 Windows candidate

The first version search found five occurrences but rejected a state
directory inside the workspace. Both readiness flags were false and
the release script stopped before writing. We reran the search with
a private state directory outside the checkout. All five replacements
across three files passed the exact byte and staged entry checks.
Independent comparisons with the original files and stage records agreed.
This development run needed a retry. It is excluded from the agent study.

## 2026-12-14 · Untracked Git directories and recursive searches

With a clean `src/visible.txt` and an untracked nested checkout containing
`other/hidden.txt`, Git listed only `other/` for the latter. In 0.9.1 a
working search for `*.txt` could incorrectly confirm absence. Selecting
only `--path src` could instead report an unrelated path error. The reader
now treats this record as a blocked directory and applies path and glob
selection before reporting the gap. The [regression suite](../evals/trials/README.md)
checks both selections and a directory appearing after the initial search.

## 2026-12-14 · Check the replacement before editing

With `legacy.ini=gbk`, a search for OLD and an emoji can read every file
yet have no way to verify the intended substitution. New two-literal
searches report [baseline readiness](cli.md#verify-an-exact-replacement)
before the first hit in both CLI and MCP text. This uses the in-memory
search result and adds no file reads. Search coverage and exit codes stay
independent of that optional check.

## 2026-12-14 · 0.9.1 Windows candidate

Used the revised first-call guidance to update both Cargo files and
the [installation example](install.md). The initial search showed
both package names and all five version locations. The exact replacement
and staged entry checks passed. A separate byte comparison and
`git ls-files --stage -z` agreed. This was a development use of Sash.

## 2026-12-14 · Check the package name on the first call

- A [development replay](../evals/release-replay.md) of a three-file
  version update exposed an ambiguous version line and a rejected state
  directory. The three workers who used Sash each produced the expected
  final tree and staged entries. The last one used three tool calls.
- The four [agent guides](agents.md) now suggest one line of context for
  versions and a saved ID before edits. Each is within 1,400 UTF-8 bytes.
- A failed save adds `storage_hint` alongside `storage_error`. The
  observation, child exit, preview and existing path restrictions remain
  intact. A deliberate `--no-store` leaves out the warning.

## 2026-12-14 · Check the open Windows file before reading

- For a canonical Windows drive path, compare the file handle's
  normalized UTF-16 name with the checked Git path. Keep all component
  checks and refuse aliases before reading. Other roots and unavailable
  handles keep the existing path checks.
- A new test renames the open file and puts different bytes at the old
  path. It verifies that the original handle still reads the first
  file and that a new open enforces the byte limit on its replacement.
  The symbolic link fixture now exercises Git scopes as well.
- [Two local comparisons](../evals/recheck.md#checking-the-file-name-on-the-read-handle)
  saved 10.1% and 11.3% at 768 files. Total time at 48 files varied in
  both directions. No change to the agent trial status.

## 2026-12-14 · Verify the downloaded 0.9.0 build

- All [52 executable checks](../evals/trials/protocol.md#windows-090-receipt)
  passed across the local run, Windows release job and a clipped Codex
  command response. The new offline merger checks build identity and
  preserves the original evidence digests.
- At 768 files, the [working-scope pair](../evals/recheck.md#repeating-the-path-check-with-release-binaries)
  took 18.7% less total time than 0.8.0.

## 2026-12-14 · 0.9.0 Windows candidate

- Put the one-time PowerShell handoff check in both quick starts.
  Test the extracted executable under Windows PowerShell and both
  current and legacy argument modes of PowerShell 7.
- Collect the path checks on the hosted build and compare the
  executable digest to the downloaded archive before using the results.
  Keep all remaining gaps visible.

## 2026-12-14 · Tie regression observations to a specific binary

- The [collector](../evals/trials/protocol.md#check-a-candidate-executable)
  ran 49 named checks on the downloaded 0.8.0 executable, including
  actual pytest, concurrent file writes, native statuses and storage
  failures. The Windows junction fixture passed separately. This
  host did not grant permission to create a real symbolic link.
- A separate host test limited the command response to 230 tokens.
  The resulting message retained the child code 7 and the run ID,
  but the middle marker was absent. Reading ten bytes at offset 960
  recovered the marker. The child counter was still one.
- A missing check keeps the primary decision preliminary. Even a
  complete executable receipt supplies no held-out agent observations.

## 2026-12-14 · Measure the shell handoff directly

- The [doctor sample](cli.md#check-the-current-shell-invocation) checks
  the outer invocation separately from the Sash child probe. The
  original `sash doctor` output is unchanged.
- The [test](../scripts/doctor-handoff.py) compares four argument
  groups with what an independent Python process received. Locally
  Windows PowerShell 5.1 passed only Unicode. PowerShell 7.7 in
  Windows mode passed all four, while Legacy mode passed Unicode
  and the trailing backslash. These are observations of one fixed
  command per mode. The separate 12-command suite uses other inputs.

## 2026-12-14 · Read a checked Git path immediately

- At or below the file limit, each worker validates the path and
  Windows spelling, then opens it. This avoids a separate pass through
  all the ancestors before the initial read. Handle checks, the later
  content recheck and the final Git listing stay in place.
- Check missing and rejected paths beyond the byte budget without
  reading more files. Keep enumeration issues ahead of read errors.
  The [Windows test](../scripts/windows-paths.py) replaces a tracked
  ancestor with a junction and changes a filename's case.
- The [local comparison](../evals/recheck.md#checking-a-git-path-once-before-reading)
  saved 6.5% and 17.7% of total time on 48 and 768 files. Batching
  dispatch alone had a smaller effect and a worse large-tree p95.

## 2026-12-14 · Verify the published 0.8.0 executable

- Verified the [0.8.0 build](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.8.0)
  against the release workflow, tag and source commit `607ceb2`.
  Checked the four read-only tools through a disposable Codex home.
- On a working-scope presence and absence check, 0.8.0 saved
  [37.7% and 13.1%](../evals/recheck.md#windows-release-builds) of
  the total CLI time compared with 0.7.0 at 48 and 768 files.

## 2026-12-14 · 0.8.0 Windows candidate

- The local archive check now compares compact output with ordinary
  JSON and retrieves full saved pages from the extracted program.
  The Git and MCP checks exercise independent stage and replacement
  verdicts. All 116 Rust tests passed with one extra helper ignored.
- After publication, repeat the working-scope measurement on the
  Windows release binaries. Keep command timings separate from agent
  sessions and report any regressions.

## 2026-12-14 · Check nested encodings and conflicting test output

- Reproduced a false replacement pass in 0.7.0 with the same two
  bytes interpreted as GBK and UTF-8. With the original rules the
  candidate reports an ambiguous scope. Explicit recursive GBK
  identifies the missed edit. Older readers reject guarded records.
- A real pytest run printed GBK before its failure. Two diagnoses
  retained the same readable failure name and summary with an unknown
  outcome. The test ran once. A separate wrapper returned success
  after an earlier pytest usage error. Its new report preserves the
  native zero exit, the error and the conflicting pass summary.

## 2026-12-14 · Resolve one program before running it

- Three fresh sessions on a similar 48-file INI exercise each made
  one saved search and one recheck. All three returned the expected
  eight edits with the original staged entries. One needed to correct
  a separate Git invocation before the search.
- On this Windows machine PowerShell found two Git applications.
  Expanding `.Source` on both can pass an array to the call operator.
  The [guide](agents.md) selects one path for review. The
  [shell fixture](../evals/shell_choice.py) supplies two candidates
  without changing the caller's PATH.

## 2026-12-14 · Verify the edit and the staged entries together

- Three fresh sessions on the same 48-file exercise each chose the
  suffix filter on the first Sash search. Each also repeated a search
  after verification and checked the index separately. These are
  observations on one development task, without a timing comparison.
- A [combined check](cli.md#preserve-staged-entries) reuses the three
  existing listings. It notices a changed staged blob even when the
  short Git status stays the same. An old 0.7.0 baseline verified the
  file bytes but left the staged result unknown, as required.

## 2026-12-14 · Catch a narrow file selection before editing

- In a small local exercise, three separate agent sessions initially
  selected the exact name `.env` when looking for a suffix. All three
  corrected the selection and completed the same edit. These observations
  describe one synthetic task and cannot estimate the frequency of retries.
- The [guide](agents.md) now shows a literal directory with a suffix glob.
  The [CLI tests](../tests/verification.rs) and [MCP checks](../scripts/mcp-smoke.py)
  cover both an empty result and an exact dotfile alongside another
  matching suffix. Neither interface expands the user's selection.

## 2026-12-14 · Avoid repeating the matching lines after a clean pass

- The [compact reply check](../evals/README.md#compact-replies) compared
  both JSON forms and recovered the full saved matches. Two responses
  used 3,073 fewer bytes on this fixture. Fetching both full pages would
  cost more than asking for full output up front.
- The CLI and read-only MCP share the same output rules. Preserve
  details for failures, gaps and missing IDs. Check a passed presence
  assertion with incomplete coverage separately from a clean pass.

## 2026-12-14 · Use one Git listing per working scan

- Git's record tags disambiguate new filenames that resemble index rows.
  Check out-of-order names, missing files, skip-worktree and conflict
  stages in the [Git fixture](../scripts/changes-smoke.py).
- In [40 paired CLI runs](../evals/recheck.md#working-results), the
  combined listing reduced median time for search and strict verification
  by about 95 ms at 48 files and 116 ms at 768 files. The query, matches,
  hashes and coverage remained identical. The default tracked scope and
  the directory scan use their existing paths.

## 2026-12-14 · Count the commands behind each answer

- A first submission can be correct after several failed invocations.
  [Trial reports](../evals/trials/protocol.md#optional-command-observations)
  now separate initial command intent, retries and output recovery from
  the grade on the submitted change.
- Missing traces stay visible. Command counts are optional and contain
  no command text. All 18 offline tests passed locally. The synthetic
  example exercises the calculations without supplying performance data.

## 2026-12-14 · 0.7.0 Windows candidate

- The local Windows build passed 105 Rust tests with one ignored
  subprocess helper. The 20 CLI cases and 15 offline trial tests passed.
- The [archive check](../scripts/package.ps1) verified two replacements
  in a Chinese filename, excluded another file and detected a CRLF change.
  The JSON exit matched the process exit for success, a failed comparison
  and an empty selection. The extracted read-only MCP tools also passed
  the scope and replacement checks.
- The scripted argument checks cover fixed inputs. Measure whether agents
  choose the right command unaided and how much time they spend on retries.

## 2026-12-14 · Keep native status visible in the first reply

- An incomplete local search returned 2. Three PowerShell invocations
  through the same agent command tool returned 1 for the bare command,
  2 with explicit propagation and 0 with a trailing successful command.
  The [JSON status](cli.md#verdicts-and-exits) remained 2 in all three.
- The [command selection check](../evals/README.md#powershell-command-selection)
  preserved all twelve lists in three modes. The modern Windows mode
  needed no pipe on these fixtures. The older modes used four pipes each.
  Actual model choices remain a separate question.

## 2026-12-14 · Check for unintended edits

- A clean presence check can miss deletion of a line when the destination
  name already existed. [Exact replacement](cli.md#verify-an-exact-replacement)
  compares expected file hashes with a new, rechecked observation.
- [CLI tests](../tests/exact_replacement.rs) cover line endings, extra
  edits, incomplete baselines and 2,050 changes with 2,048 retained hits.
  A local replay confirmed five substitutions in five readable files
  while leaving the overall verdict unknown for one missing tracked file.
  Changing CRLF to LF produced a failure alongside that gap.

## 2026-12-14 · Match file names across shells

- PowerShell 7.7 passed `docs/agent*.txt` unchanged to a native program.
  The literal Sash path selected nothing. The new [file glob](cli.md#file-globs)
  selected all four guide files. The literal form remains available for
  names containing brackets.
- The [MCP test](../scripts/mcp-smoke.py) checks cross-interface IDs,
  nonmatching invalid text, GBK, new matches and disappearing files.
  Codex RPC used a filtered baseline without a model request.
  The released 0.6.0 reader rejected glob IDs for literal, multi-term,
  regex and fixed-commit searches.

## 2026-12-14 · Include discovery in the comparison

- [Clean renames](comparison.md#clean-rename-with-file-discovery) change
  the timing picture. When every input is readable, two ripgrep searches
  beat a saved Sash search and strict verification at both sizes tested.
  On 768 files, the default Sash workflow took 614 ms and returned over
  5 KiB. Ripgrep took 106 ms and returned under 1 KiB.
- Measure where the extra evidence avoids a wrong answer or repeated
  work in an agent session. Keep direct commands available for routine
  tasks and account for output size as well as time.

## 2026-12-14 · Check the search boundary

- A successful subtree search can miss a sibling reference. The CLI
  and MCP show the observed [boundary](cli.md#scope-and-text) and keep
  it on historical pages. The [regression check](../scripts/mcp-smoke.py)
  changes a subtree into a Git root with identical names and bytes.
  Rechecking the original ID returns unknown.
- The default search stays in the selected workspace. Recovering from
  an unavailable Git listing takes an explicit scope choice. This check
  cannot detect a repository swap with the same boundary and file state.

## 2026-12-14 · Evidence on the first search

- [On supplied Windows paths](comparison.md#first-call-evidence), Git,
  ripgrep and Sash each returned the expected matching files across 12
  routine cases. Eight further cases required both valid UTF-8 matches
  and a list of gaps. From each command's first output, those two sets
  were exact in 3/8 cases for Git, 5/8 for ripgrep and 8/8 for Sash.
- The [hosted shell test](https://github.com/Fanglei-Liu/Sash/actions/runs/49131975192)
  reproduced the four PowerShell 5.1 losses. Direct calls on PowerShell
  7.6.10, zsh 5.9 and Bash 5.3.9 all preserved 12/12. All pipes passed.
- Next, check the starting directory. Supplying the file list in advance
  leaves open whether an agent selected the intended scope.

## 2026-12-14 · Independent shell invocations

- [Twelve separate calls](../evals/README.md#native-argument-handoff)
  distinguish a successful exit from intact arguments. Windows PowerShell
  5.1 silently changed four argument lists in the local check. PowerShell
  7.7 in Windows mode preserved each list. Both passed through the pipe.
- CI now checks the same literals on Windows, macOS and Linux. A scripted
  handoff can show where quoting matters. Model choices and task time
  still require separate measurement.

## 2026-12-13 · 0.6.0 Windows candidate

- The local Windows build passed 87 Rust tests with one subprocess helper
  ignored. The extracted archive passed the bilingual guide, Git scope,
  MCP, native argument, timeout and long-output checks.
- A hosted Windows PowerShell 5.1 pipe produced consecutive UTF-8
  preambles. [PR 26](https://github.com/Fanglei-Liu/Sash/pull/26)
  handles the extra prefix while preserving a BOM inside an argument.
  Both hosted shells then delivered all 12 values. The local release
  check also passed PowerShell 7.7 in Legacy mode.
- Next, compare first-attempt command fidelity and recovery on actual
  tasks. Synthetic examples cannot determine the Windows versus macOS gap.

## 2026-12-13 · Project instructions before the first command

- [Opt-in guidance](agents.md) covers the installed CLI or just the
  connected read-only tools. Rendering never writes to the project.
- Codex CLI 0.177.4 rendered all four language and interface combinations
  in a temporary project before the user request. The check inspects
  prompt placement only. Claude Code prompt placement and real model
  choices remain unmeasured.

## 2026-12-13 · First-call argument fidelity

- A [12-argument check](run.md#choose-the-argument-source) reproduced
  argument loss in Windows PowerShell 5.1. A scoped UTF-8 pipe preserved
  every value on 5.1 and 7.7. In 7.7 Windows mode the direct control
  preserved the same array too.
- The CLI rejects malformed arrays and conflicting sources before launch.
  Only the existing CLI process path can start the child. The read-only
  MCP interface has no execution capability.
- Next, supply a short opt-in instruction for selecting these paths at
  the beginning of a session.

## 2026-12-13 · Tool selection before the first request

- MCP initialization and each tool description now explain when to
  search, fetch earlier evidence, read current lines or recheck an edit.
- [Codex CLI 0.177.4](../scripts/codex-smoke.py) received the descriptions
  and read-only annotations on Windows. An ephemeral thread exercised all
  four tools and saw the expected verdict after each of three edits.
- The harness chooses the calls. Autonomous selection and the number of
  avoided retries still need measurement.

## 2026-12-13 · Strict working-tree reads

- Bounded readers preserve path order and reserve the maximum file size
  for each pending read. Verification repeats both hashing and enumeration.
- Tests cover out-of-order completion, read budgets, equal-size edits with
  restored timestamps, changed membership, gaps and replayed pages.
- [Two synthetic Windows comparisons](../evals/recheck.md#strict-working-tree-reads-across-two-builds)
  measured 14.0% and 41.0% lower combined CLI time against 0.5.0.
  Verification p95 rose 8.8% on the smaller fixture.
- Next, assess small-repository latency and compare equivalent outcomes
  with other search workflows. End-to-end agent performance is unmeasured.

## 2026-12-13 · 0.5.0 candidate

- A live PowerShell 7.7 check caught a split compiler flag. The shell
  smoke test now exercises the documented JSON file creation command
  with nine arguments, including `-Clinker-flavor=ld.lld`.
- The Windows build passed 81 tests with one subprocess helper ignored.
  The extracted candidate passed bilingual CLI, Git, MCP, process and
  long log checks. Both failing test fixtures still ran exactly once.
- The 20 CLI cases and 15 offline evaluation tests passed. No real model
  sessions were run. The primary efficiency target remains unmeasured.

## 2026-12-13 · Keep the last failure in a long log

- The [long log test](../scripts/tail-smoke.py) sends over 16 MiB on each
  stream, keeps 128 bytes at the start and 1,024 at the end, and checks
  original offsets, gaps, binary pages and a synthetic pytest failure.
  The execution counter stayed at one across repeated reads.
- Re-downloaded 0.4.0 and verified its checksums and build provenance.
  The archive passed its versioned MCP test, Git checks, native process
  fixture and all 20 development cases.

## 2026-12-13 · One recheck for both migration conditions

- A multi-pattern query can recheck all its conditions in one CLI or MCP call.
  Tests cover mixed verdicts, missing byte order marks, repeated queries,
  old pages and matches beyond the excerpt budget.
- In one [synthetic Windows comparison](../evals/recheck.md), sharing a
  tracked recheck reduced total measured CLI time by 49.3% across 20 pairs.
  This compares two invocation patterns of the same build on a warm fixture.

## 2026-12-13 · 0.4.0 candidate

- The extracted Windows x64 archive passed the Git, MCP and process checks.
  The optimized binary reproduced all [20 CLI cases](comparison.md).
- On the local Windows GNU toolchain the default fixture linker failed.
  The diagnostic harness now accepts explicit compiler arguments. With
  rust-lld, Rust and pytest each located one failure. Both invocation
  counters stayed at one after two more reads.
- Next, compare real tasks using the frozen evaluation protocol. Preview
  results do not establish a speed or cost advantage.

## 2026-12-13 · Read-only client responses

- Added explicit observation modes. A saved recheck retains its mode when
  paged without asserting that the current workspace has stayed unchanged.
- The stdio test checks text and structured results for equal data. It checks
  the first 512 bytes for coverage fields and exercises a 100-hit page with
  quote-heavy excerpts. Actual host truncation policies can differ.
- On Windows, a temporary Codex home discovered the four tools. Claude Code
  2.1.332 reported a connected local server in an isolated configuration.
  Both test registrations were removed. Neither check started a model turn.

## 2026-12-13 · Ambiguous edits

- Removing the UTF-16LE BOM from `中` leaves the bytes for `-N` in UTF-8.
  An automatic recheck now preserves the gap, including after another
  verification. An explicit UTF-16LE rule still finds the character.
- A path that was inaccessible during a directory walk may have hidden
  descendants. Replacing it with a readable file cannot clear that uncertainty.

## 2026-12-13 · Reproducible evaluation

- Added [offline scheduling and analysis](../evals/trials/README.md) for
  paired Windows Codex tasks. A three-arm, 60-task schedule has 540 slots.
- Exercised scoring with invented data only. No model sessions were run.
  Real results require a frozen study, budget approval and independent grading.

## 2026-12-13 · Fixed Git observations

- A staged rename now has a paired test. The current checkout returns the
  new path and a pinned commit returns the old path, even on recheck.
- A commit search requires a full local object ID and remains CLI-only.
  Limits and unavailable objects surface as errors or coverage gaps.

## 2026-12-13 · Choose a scope from Git changes

- Added a bounded, read-only Git change inventory to the CLI. A disposable
  worktree confirmed that an edited staged file contributes to both columns,
  a rename preserves its original path and the index bytes stay unchanged.
- Rechecked the public 0.3.0 checksums and build provenance. Native execution
  and read-only MCP remain separate entry points.

## 2026-12-13 · Multi-pattern baselines

- The CLI and MCP client can count the old and new names during one pass.
  The [verification test](../tests/verification.rs) then checks each side
  independently and verifies that the original result remains frozen.
- Tests cover overlaps, raw GBK offsets, invalid patterns and regex work limits.
  Older Sash versions reject the extended records to avoid reinterpreting them.

## 2026-12-13 · 0.3.0 candidate

- The Windows candidate passed both native runner and MCP smoke tests after
  extraction. The optimized binary passed all 20 CLI development cases and
  reproduced both failure locations on first inspection.
- Re-downloaded 0.2.0 from GitHub. The checksum, provenance and extracted
  four-tool contract passed. No agent throughput claim has been established.

## 2026-12-13 · Saved failure diagnostics

- The [test fixture](../scripts/test-diagnosis.py) produced real failures at
  `test_widget.py` line 4 under pytest 6.2.4 and `widget.rs` line 5 under Rust.
  Both first responses identified the test and line. Each counter stayed at
  one after two subsequent inspections.
- The sample covers two deliberately failing cases. More frameworks, colored
  logs and end-to-end agent comparisons remain outside this result.

## 2026-12-13 · Native execution

- The Windows Job Object tests covered an exited parent with a live descendant,
  blocked input and noisy pipes. A retrieval counter stayed at one after repeated reads.
- Eight fixture arguments survived the UTF-8 JSON path in PowerShell 7.7.0 and
  Windows PowerShell 5.1.26100.9818. The local 5.1 policy blocked script files.
  That check invoked the binary directly without a policy change.
- See [execution limits](run.md) for differences on Unix and for raw stream handling.

## 2026-12-13 · Candidate review

- A smaller tree could conceal a root-level gap from a prior budget stop.
  Added a regression and carried the uncertainty through the next verification.
- Windows Git entries must have an unambiguous spelling. Truncated MCP pages
  retain the visible stale path, total stale count, verdict and numeric changes.

## 2026-12-13 · 0.2.0 candidate

- The extracted Windows candidate passed the four-tool MCP round trip and bilingual smoke checks.
  The source build passed 33 Windows tests and the 20-case CLI development set.
- The previous 0.1.0 archive was downloaded, verified against the GitHub workflow
  attestation and checksums, and exercised again with the mixed-encoding demo.
- Next, keep native process execution on a separate CLI path with explicit authorization.

## 2026-12-13 · Read-only MCP

- [0.1.0](https://github.com/Fanglei-Liu/Sash/releases/tag/v0.1.0) shipped with checksums and build provenance.
- On Windows x64, the [stdio harness](../scripts/mcp-smoke.py) exercised all four tools.
  A temporary Codex CLI 0.177.4 home discovered the exact four names via app-server.
  Nested client startup returned Windows error 5 inside the original sandbox.
  Discovery succeeded when the client could start its local subprocess.
- Next, test voluntary tool selection with independent model sessions.
  Discovery alone cannot measure tool choice or throughput.

## 2026-12-13 · 0.1.0 candidate

- A local Windows x64 build passed the [demo](demo.md) and [20 fixtures](comparison.md).
  An extracted archive passed the native probe, bilingual search and verification.
- The package includes checked notices from 61 locked dependencies.
- Next, exercise the same evidence model through a read-only MCP client.
  End-to-end performance and client selection remain unmeasured.

## 2026-12-13 · Working-tree verification

- [Search primitives](https://github.com/Fanglei-Liu/Sash/pull/3) passed on all three platforms.
  The Linux job exercises file names with invalid UTF-8 bytes. The macOS runner
  rejected creation of that fixture before the search could run.
- The Windows CLI passed all 20 [development cases](../evals/README.md).
  Rechecking preserves a counterexample even alongside a coverage gap.
- Next, build a Windows candidate and verify a clean extraction.

## 2026-12-13 · Probe and search fixtures

- The native probe passed Windows, macOS and Linux CI in [PR 1](https://github.com/Fanglei-Liu/Sash/pull/1).
- On Windows x64 with Git 2.55.0 and ripgrep 15.2.0, the
  [location checks](../evals/README.md#what-gets-checked) passed 12 routine
  and 8 edge cases. One empty candidate set used no search process.
- Next, check the same coordinates and compare coverage after edits using Sash.

## 2026-12-13 · Design

- Defined the first release around a working-tree search and a check after edits.
- Recorded the [evidence rules](adr/0001-evidence.md).
- Next, build the offline comparison cases, implement the CLI and test Windows builds.

Release claims will link to measurements. A development fixture is never a held-out task.
