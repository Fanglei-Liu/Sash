# Sash

[简体中文](README.zh-CN.md) · [CLI reference](docs/cli.md) · [Run the demo](docs/demo.md) · [Development log](docs/PROGRESS.md)

**Run Windows commands with the intended arguments and check what an edit left behind.**
Sash gives coding agents a native CLI and four read-only MCP tools. Keep
quoted arguments intact, inspect a failed command without rerunning it,
and tell a clean rename from a search that skipped files.

[Install Sash 1.0 for Windows x64](docs/install.md) · [Try a round trip with quoted JSON and an empty argument](docs/releases/v1.0.0.md#try-the-argument-check)

**Do you need another search after a write?** The [0.38.1 example](docs/releases/v0.38.1.md)
shows how to check the receipt and catch a later change even when hit counts stay the same.

**Need just the coordinates?** In [0.38.0](docs/releases/v0.38.0.md), use
`sash find OLD --locations --ascii-json`. [Check coverage and page through results](docs/cli.md#hit-positions)
before claiming you found every match. Sash saves the full hits locally
unless you add `--no-store`, which also disables paging.

**Can't find the error in a long build log?** In [0.37.0](docs/releases/v0.37.0.md),
use `sash output ID --find TS2322` to search both streams. If you know
only the format of normal progress lines, [filter those lines](docs/run.md#review-lines-outside-a-known-pattern)
and inspect what remains.

To give your agent a first command and a verification example, choose
a [project guide](docs/agents.md#describe-the-installed-tools).
For read-only access, see [MCP setup](docs/mcp.md).
For edits with your own editor, run `sash guide --agent edits`.
With the optional Windows writer,
use `sash guide --agent rename` to replace a literal everywhere or keep
lines with one exact prefix. For other edits, use `sash guide --agent writer`.
These commands only print instructions. Review them before setup.

**Setting up a Windows agent?** After verifying the ZIP, use
`sash.exe guide --agent writer --local-paths` to [check the paired editor](docs/agents.md#private-windows-preview)
and print both paths with the guide. The preview never launches the editor.
For use across projects, add `--skill` to preview a [personal Codex skill](docs/agents.md#optional-personal-skill).
Keep the paths private and approve each write separately.

Checked two files but only see one? The [0.34.1 example](docs/releases/v0.34.1.md)
shows how to check decoding across the selection. The file without a
match still participates in verification.

Already have `log.id.v2` and `log.id` on the same line? A whole-line
preview stops there. [Keep one match](docs/edit-host.md#keep-one-original-match)
with `--keep-hit` on the separately approved write. Protect a compatibility
file with `--keep-file` and still verify it along with the edits.

## Try it

Download the Windows x64 ZIP and verify it using the
[installation guide](docs/install.md). If you are unsure how the
agent's PowerShell passes arguments, copy this fixed example exactly.
Run it once from that same command tool. Use Sash 0.9.0 or later.

```powershell
sash doctor --json --handoff -- a '' b '{"x":"a b"}' c '中文' d 'path with space\'
```

Check [`handoff`](docs/cli.md#check-the-current-shell-invocation)
for dropped or altered values. If any check fails, review the
[JSON argument example](docs/run.md#choose-the-argument-source).
Renaming a key like `"label"`? Windows PowerShell 5.1 and PowerShell 7
in Legacy mode can drop the quotes. With 0.31.0 or later, use
[`--terms-stdin` for both review and write](docs/edit-host.md#preserve-double-quotes-in-a-rename).
Check the actual strings and paths even when the count looks right.
In 0.33.0, choose [`--receipt --brief`](docs/releases/v0.33.0.md) before approval
for a shorter success report. Failure details stay intact. Inspect the
files and staging if the outcome is unclear. Never replay an uncertain write.

Search from the Git root. This example assumes GBK for `legacy.ini`.
Let the agent read [JSON directly](docs/cli.md#reading-an-observation)
so the command also works when PowerShell cannot create an output pipe.

```powershell
sash find OLD_FLAG --encoding 'legacy.ini=gbk' --context 1 --ascii-json
```

Check `hits`, `issues` and `complete`. Save the returned `id`.
Edit the files, then replace `ID` below with that value to check the same scope.

```powershell
sash verify ID --expect absent
```

| What the new scan found | Verdict | Exit |
| --- | --- | --- |
| One confirmed match and an unread file | Failed | 1 |
| No matches and an unread file | Unknown | 2 |
| No matches and complete coverage | Passed | 0 |

Use `sash show ID --page 2` to retrieve a saved page. A changed file is flagged.
Use `--scope working` to include non-ignored new files, or `--scope directory`
outside Git. Searches default to tracked working-tree content.

To check both sides of a rename, capture a baseline, edit the files and
check both conditions in one observation. A confirmed old reference fails
the check even when some files could not be read.

```powershell
sash find OLD_FLAG --also NEW_FLAG --ascii-json
# Check counts, save this id and edit the files. Replace ID below.
sash verify ID --expect-all absent,present
```

If the edit should **only replace one literal with another**, use
[`sash verify ID --exact-replacement`](docs/cli.md#verify-an-exact-replacement) in 0.7.0 or later.
This catches an accidentally deleted line even when the new name already
existed. The check never edits project files.

**Multiple renames** · Use [one baseline for all the names](docs/cli.md#verify-several-renames-together).
With `sash find --pair A B --pair B C --json`, the expected result for
`A B` is `B C`. Only the original B becomes C. Add [`--review`](docs/cli.md#review-the-original-names-in-a-batch)
at the Git root to see each source row once. Apply the batch in your editor,
then check `sash verify ID --receipt --json`. The Python editor accepts one pair
per edit. Since 0.23.0 the separate Windows
[paired writer](docs/edit-host.md#apply-simultaneous-renames-on-windows)
can apply the approved rules together and check every remaining source position.
If repeated paths would make the command too long,
[approve the batch by file number](docs/edit-host.md#approve-a-batch-by-file-number).
If your host clips long replies, [review a file table and request a numbered receipt](docs/releases/v0.24.0.md).
Keep the entire mapping and check every path before approving the edit.

With the matching 1.0.0 modules, a Node.js host can also
[present all pairs for one approval](examples/review/README.md#propose-simultaneous-renames).
The reviewer sees the original lines and every predicted remaining match.

Two packages may share one version number. Decide which lines to keep
**before editing**. For a single replacement with
[`baseline.keep_on_verify=true`](docs/cli.md#choose-protected-lines-at-verification),
reuse the first search ID. Add `--keep-line PATH:LINE` to the exact
check once per original line to preserve. If you need exceptions and
the flag is missing or false, [set them on a new search](docs/cli.md#preserve-specific-lines)
before editing. Review its planned count and use the new ID.

In 0.10.0 or later, check both [baseline flags](docs/cli.md#verify-an-exact-replacement)
before editing. Even a complete search may lack the expected bytes if
the new text cannot be encoded. Start at the Git root. The edit below
selects Rust files under `src`. The [staged entry check](docs/cli.md#preserve-staged-entries)
covers the whole checkout. Since 0.11.0, [`--hit-pattern 0`](docs/cli.md#keep-locations-for-one-pattern)
reserves the available locations for OLD, even when NEW already occurs
thousands of times. Both terms still count.

```powershell
$base = sash find OLD_FLAG --also NEW_FLAG --hit-pattern 0 --scope working --path src -g '*.rs' --compact | ConvertFrom-Json
if (!$base.baseline.exact_ready -or !$base.baseline.index_ready) { throw 'Review the baseline.' }
$base | Select-Object id, counts, hit_capture_complete, has_more, hits | ConvertTo-Json -Depth 6
# Edit the files here.
sash verify $base.id --exact-replacement --same-index --compact
```

Use `--same-index` with `--exact-replacement` to check both the edit and
[`index_entries.verdict`](docs/cli.md#preserve-staged-entries). From 0.14.0
you can also [check staging alone](docs/cli.md#check-staging-after-a-stop).
Through 0.12.0 a presence check could silently skip the requested index check.

If a patch applied but the bytes differ, 0.14.0 can
[identify a line ending change](docs/cli.md#diagnose-a-line-ending-mismatch)
in the same failed check. Review the file before retrying.

Before editing, check `hit_capture_complete`. Request another page only
when `has_more` is true and you have a result ID.
Read `counts` in old, new order. [Compact replies](docs/cli.md#compact-replies)
avoid repeating matches on a clean pass. Use the returned ID with `show`
for the full retained page.

**New in 0.19.0** · Use `--suffix .ini --encoding-path legacy=gbk`
to search INI files at every depth and decode the selected files under
`legacy` as GBK. If you used a pattern starting with `./` in an older
`--encoding` rule, [check the scope and search again](docs/encoding.md).
For UTF-8-only tasks, [set the encoding before review](docs/encoding.md#require-utf-8).
Automatic decoding also accepts UTF-16 with a BOM, including files
with no matches.
The earlier result could have missed a match.

After an approved edit, use 0.18.0 or later to run
`sash verify ID --receipt --ascii-json` with the original search ID
and any exceptions chosen after the search. Omit `--keep-line` if the
search already recorded them. The [receipt](docs/cli.md#get-every-verified-location-in-one-response)
lists all changed files and every remaining OLD position, even inside
a new name. Check the scope and both verdicts. If the receipt is
missing, inspect the checks before taking further action. Never
repeat a write to retrieve missing output.

For a search alone, use `sash find OLD --ascii-json` with the desired filters.
To review a replacement, supply both literals, even if you only need the
lines containing OLD. For repeated lines across many pages, try
`sash find OLD --also NEW --review --context 1 --ascii-json`.
The [native review](docs/cli.md#review-all-old-lines-together) groups
all OLD columns by file and line and shows adjacent text once.
Use the saved ID for planning and verification. No Node.js required.

**New in 0.20.0** · If the task specifies a literal rule, add
[`--preview-all` or `--preview-keep-prefix`](docs/cli.md#preview-a-literal-rule)
to see the count, files and exceptions alongside the original lines.
[Read-only MCP](docs/mcp.md#review-a-literal-change-and-get-a-receipt)
can now return the entire review before an edit and a receipt after it.
The host still needs approval to write.

For example, review all `.ini` files including nonignored new files, keeping
lines that start with `# keep` exactly.

```powershell
sash find OLD --also NEW --suffix .ini --scope working --review --brief --preview-keep-prefix '# keep' --ascii-json
```

Stop on `preview.unavailable`. Check the count, files and exceptions against
the original lines. The ID does not save the exceptions. Repeat each approved
`--keep-line` even for a file with no edits. Omit such files from `--write`.

In 0.13.0 or later, a byte-exact pass includes
[`edit_summary`](docs/cli.md#report-the-changed-files). Check its truncation
flags before reporting changed paths and remaining old names.

Run `sash changes --json` to inspect staged and unstaged paths.
In 0.25.0 or later, [read files and check changes together](docs/cli.md#read-files-and-check-changes-together)
with `sash read src/lib.rs --changes --ascii-json` at a trusted Git root.
Check both results even if one fails. On 0.24.0, run the commands separately.

Starting in [0.29.0](docs/releases/v0.29.0.md), when filenames are unknown, add
[`--read-matches`](docs/cli.md#read-files-discovered-by-a-review) to
`find --review` to see the first page of each file with OLD hits, up to
16 files. This includes protected lines and may expose sensitive text.
On 0.28.0 review first, then read those files with `--if-unchanged ID`.

In 0.26.0 or later, if you already know the files and replacement,
[read them while reviewing the edit](docs/cli.md#read-named-files-with-a-review).
Add `--read-paths` to `find --review` with up to 16 explicit file paths.
Use `proposal.id` to refer to that review. Writing needs separate approval.
From [0.27.0](docs/releases/v0.27.0.md), use `--lines 250` for more short
lines. If the host limits reply bytes, choose
[`--page-bytes 16384`](docs/releases/v0.28.0.md) instead on 0.28.0 or
later. Follow `next_line` with the same ID and stop on a stale read.
To see the resulting text too, include `--read-written` in the Windows
writer command before seeking approval.

For a [fixed Git commit](docs/cli.md#inspect-the-exact-bytes-of-an-existing-git-commit)
use `--commit` with its full hash. Rechecking that result always reads
the same commit, even after a local edit.

**Privacy** · Matching excerpts and queries are stored locally as plaintext.
Use `--no-store` to skip saving. See [limits and storage](docs/cli.md).

**New in 0.15.0** · For replacements that span many pages,
[plan the byte ranges](docs/cli.md#plan-literal-edits) in one search.
The host controls writing. [Try the example](scripts/plan-demo.py)
in a disposable repository.

**Windows writer** · After reviewing a search, approve the exact
files, count and exceptions. The separate [`sash-edit.exe`](docs/edit-host.md#short-windows-receipt)
plans, writes and verifies in one process without Python. Its short
receipt lists changed paths, every remaining OLD position and the Git
index check. The [Python editor](docs/edit-host.md#short-receipt-from-source)
remains available. Choose one before approval. Use only with a backed-up,
quiet checkout. An interrupted write can leave partial changes. Never
repeat a write to recover a reply.

**Numbered approvals** · For paths with spaces, brackets or non-ASCII characters,
[select by file number](docs/edit-host.md#approve-numbered-files-on-windows)
after checking the complete mapping. Use both executables from the
same 1.0.0 archive. The 0.21.0 download uses literal paths.

Building an agent host? The [Node.js example](examples/review/README.md)
can gather saved pages for one review, lets a caller select files by
number, shows every literal path for approval
and returns the verified changes and remaining locations. It can recover
shortened lists without another write. The ZIP includes the runtime
modules under `review/`. With an
[authorized search form](examples/review/README.md#start-with-a-search-form),
the host can include the complete review with the initial task.
For ordinary renames, the [session example](examples/review/README.md#run-one-approved-rename)
keeps the original search and asks your approval UI to confirm the full
editor command. It can write in place once. Keep a recovery copy.
For a literal rule, a trusted UI can also [show the original rows and
the proposed command together](examples/review/README.md#review-a-literal-rule-and-command-together).
The approver must confirm the exact files, count and exceptions.
If one pass can leave OLD inside a new name or across a join, the host
can [show and verify every predicted position](examples/review/README.md#replace-each-original-match-once).
On Windows, [choose the native writer](examples/review/README.md#use-the-windows-writer)
by its trusted absolute path. The host supplies the approval UI.

## Inspect a failure once

If Windows PowerShell 5.1 loses a built-in command when called from PowerShell 7,
[check the child module path](docs/run.md#when-windows-powershell-cannot-find-a-built-in-command)
before reinstalling anything.

Use [native runs](docs/run.md) for an authorized local process. The CLI captures stdout
and stderr separately. Ask for a byte range with `sash output` or use `sash diagnose`
for pytest and Rust test logs. Reading stored output never starts the program again.
Version 0.22.0 can [quote failing assertions](docs/run.md#read-a-failing-assertion-directly)
with their original stream and byte range.
For long logs, [`--focus`](docs/run.md#focus-on-failures-inside-a-long-log)
can preserve evidence between the prefix and tail.

Version 0.14.0 can [send saved stdout as bytes](docs/run.md#send-saved-stdout-as-bytes)
to a separately approved program. This also works when a Windows PowerShell
pipeline would change the encoding or line endings.
For a long log, add `--tail-bytes 65536` to `run` and inspect `tail_evidence`.
The first and last bytes are separated by an explicit gap.

## Read-only client

Use `sash guide` or follow the [MCP setup](docs/mcp.md)
for a workspace-bound server. Use `sash read a.txt b.txt --lines 40` to read a
range across files. Compare content hashes before joining successive ranges.

Version 0.14.0 can [read different ranges in one call](docs/cli.md#read-different-ranges-together).
For example, `sash read --range a.rs:9-14 --range b.ini:23:gbk` reads six
lines of Rust and one line of GBK text. With `--if-unchanged ID`, omit
encodings and let a saved search supply them and check the file hashes.

## Evidence and scope

A [historical Windows test](docs/comparison.md#stock-command-line-search)
timed a single search command in Sash 0.23.0 and fastsh 1.5.0. Both
found every expected line. fastsh finished first in all 24 pairs.
See the [20 search fixtures](evals/README.md#what-gets-checked)
and [evidence rules](docs/adr/0001-evidence.md) for coverage checks.
The [paired recheck experiment](evals/recheck.md) compares two separate CLI
calls with a combined check on the same 48 files.
These checks do not establish a speedup for an entire agent session.
Sash checks literals or line-oriented regular expressions. A text check
cannot establish that a behavior has been migrated.

## Project and design

[Fanglei Liu](https://github.com/Fanglei-Liu) leads Sash.
[Jiayue Zhao](https://github.com/Yue3335) co-designed the
[search scope and decoding rules](docs/adr/0002-search-coverage.md),
verification after edits and the read-only MCP interface.

[Contribute](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md) · [MIT](LICENSE)
