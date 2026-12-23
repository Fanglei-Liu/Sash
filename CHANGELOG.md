# Changelog

## 1.0.0

[Check Windows arguments and retrieve the result from one saved run](docs/releases/v1.0.0.md).

- See the [Windows study](docs/benchmarks/windows-1.0.md) and [中文报告](docs/benchmarks/windows-1.0.zh-CN.md)
  for 1,080 sessions with six configurations, including Sash 0.38.1.
- The bilingual guides include a short visual walkthrough of a rename
  that reaches zero matches before it can be verified.
- The Windows x64 package keeps the CLI, optional writer and read-only MCP
  tools from 0.38.1. Existing commands and verification rules are unchanged.
- The installation guide checks the selected ZIP, CLI version and paired
  writer before changing the current session's PATH. It leaves the writer idle.

## 0.38.1 · 2026-12-22

[Decide when to verify an edit again](docs/releases/v0.38.1.md).

- The Windows quick start now explains how to review matching lines
  and check the writer's receipt. It also shows when later changes
  need a fresh check. Search, writing and verification are unchanged.

## 0.38.0 · 2026-12-19

[Get match positions without sending source lines](docs/releases/v0.38.0.md).

- Use `find --locations` or `show ID --locations` to return hit coordinates
  without source lines. Check coverage and retention separately. Saved
  observations still contain text unless you use `find --no-store`.
- Identify invalid UTF-8 in search results by `issues[].code` as well as
  the existing byte offset. A gap still blocks a complete review.
- Start with a short Windows replacement example in `sash --help` and
  `sash find --help`. The full guide remains in `sash-edit.exe --help`.

## 0.37.0 · 2026-12-17

[Review a saved log without repeating a command](docs/releases/v0.37.0.md).

- Search both pipes with `output ID --find TEXT`, or exclude known
  progress lines with a whole-line pattern. Inspect the original byte
  offsets, partial lines and missing ranges.
- Return exit 2 if the child exits zero before Sash can finish writing
  live stdin. A short write now leaves test results unconfirmed, even
  when inspecting records saved with an earlier version.

## 0.36.0 · 2026-12-17

[Reuse the Windows writer guide across projects](docs/releases/v0.36.0.md).

- Preview a personal Codex skill with `guide --agent writer --local-paths --skill`
  in a verified Windows package. Export leaves installation to the user.
- Explain when a receipt already answers a question about staged entries
  and when to inspect Git separately.

## 0.35.0 · 2026-12-17

[Check the Windows writer before sharing its path](docs/releases/v0.35.0.md).

- Add `--local-paths` to the Windows writer and rename guides. Print the
  two private paths and remind the agent to review both terms together.
- Check the adjacent writer against the packaged CLI's embedded size and
  SHA-256 during that preview. Withhold paths when the check fails.
- Clarify directory filters in Windows help. Suggest how to fix an
  explicit read outside the saved search when no page budget is set.

## 0.34.1 · 2026-12-17

[Check files without matching lines](docs/releases/v0.34.1.md).

- Report decoder counts, files without OLD and the decoded NUL check
  in CLI and read-only MCP reviews. Under a tight reply budget, keep
  the requested text and review rows ahead of the optional summary.
- Validate counts against displayed files in the bundled Node.js hosts.
  Update the paired host and CLI together.
- Explain when an exact edit receipt already covers staged entries in
  both Windows writer guides.

## 0.34.0 · 2026-12-17

[Keep one match while changing its neighbor](docs/releases/v0.34.0.md).

- Protect a whole file with `--keep-file` or one original literal match
  with `--keep-hit` in the Windows writer. Protected files remain in scope.
- Check original positions on read-only plans and exact verification.
  Receipts report the final positions after earlier edits shift columns.
- Add `preview_keep_files` to MCP search and `keep_hits` to MCP verification.
  All four MCP tools remain read-only.
- Start with matched rows in both Windows writer guides. Request full
  file text when needed. Explain how to pass filenames to review reads.

## 0.33.2 · 2026-12-17

[Review encodings beyond the matching lines](docs/releases/v0.33.2.md).

- Report automatically decoded UTF-16 files without source matches in
  CLI and read-only MCP reviews. Use explicit rules to require UTF-8.
- Explain how to recover from a missing replacement target without
  losing the original filters.
- Clarify which files to approve and which replacements to count in
  both languages of the Windows writer guide.

## 0.33.1 · 2026-12-16

[Check the Git index selected by the host](docs/releases/v0.33.1.md)
before approving a Windows edit.

- Explain [byte matching](docs/encoding.md#multibyte-filenames) when
  file or encoding globs use question marks or bracket classes.
- Refuse a [redirected Git context](docs/cli.md#check-the-git-context)
  before checking the wrong checkout or index. The Windows writer stops
  during planning if the host switches to a temporary index.
- The [trial scorer](evals/trials/README.md) checks independently recorded
  prompt digests and distinguishes missing command records from zero calls.

## 0.33.0 · 2026-12-16

The [Windows x64 preview](docs/releases/v0.33.0.md) shows how to change
one quoted JSON key and verify the result in a short reply.

- The Windows writer accepts `--receipt --brief` with `--terms-stdin`
  or a single explicit `--old` and `--new` rule. It returns a short
  `edit_receipt` on success and retains the original refusal details.
  The full report remains the default for these forms.
- Windows `doctor --handoff` can point to the quoted input path after
  a failed JSON sample. The [quickstart](README.md) reads JSON directly
  to avoid output pipe failures in restricted hosts.
- Search issues can include [the first invalid UTF-8 byte offset](docs/cli.md).
  A failed decode still leaves a gap.
- The [offline scorer](evals/trials/README.md) separates control selection
  from holdout scoring, checks paid usage records and can report startup
  delays without excluding them from elapsed time.

- [Focused pytest capture](docs/run.md#focus-on-failures-inside-a-long-log)
  can keep collection, setup and teardown headings from the middle of
  a long log when space remains after failure names. Incomplete logs
  still report an unknown outcome.

- The English and Chinese CLI guides now show how to review all original
  lines, choose exceptions before editing and [reuse one search ID](docs/cli.md#choose-protected-lines-at-verification)
  for the byte and staging checks. The optional Windows writer still
  requires separate approval.

## 0.32.0 · 2026-12-16

The [Windows x64 preview](docs/releases/v0.32.0.md) walks through a
rename where `log.id` and `log.id.v2` already occur in the same file.

- Preview a rename without doubling a suffix already present in the
  file. [`--preview-keep-new`](docs/cli.md#keep-existing-copies-of-the-new-name)
  and the read-only MCP field `preview_keep_new` can also protect
  lines with an explicit prefix. Mixed lines stop the suggestion.
- Reject `--brief` and preview flags with conflicting `find` modes
  even when `--review` was omitted. Older builds could silently drop
  those options when producing a plan or search results.
- Locate the first invalid UTF-8 sequence in `read` and `sash_read` with
  the optional `invalid_utf8_at` byte offset. The read stays incomplete.

## 0.31.0 · 2026-12-16

The [Windows x64 preview](docs/releases/v0.31.0.md) shows how to rename
a JSON key when PowerShell might drop its quotes.

- Preserve embedded quotes in two literal terms with `--terms-stdin`
  for `find` and the separate Windows writer. See the
  [PowerShell example](docs/edit-host.md#preserve-double-quotes-in-a-rename).
- Show how to review a Windows rename across several folders and file
  extensions in one command, including how to specify a known encoding.
- Show which encoding rule to use when a search covers files with
  different encodings.

## 0.30.0 · 2026-12-16

The [Windows x64 preview](docs/releases/v0.30.0.md) shows how to
review a rename when one file contains only protected lines.

- Add `sash guide --agent rename` in English and Chinese for Windows
  literal changes that keep lines with a specific prefix.
- Show how to review the first line of each matching file in one
  read-only call in the Windows CLI and writer help.
- On Windows, keep sharing overlapping parent checks in a read-only Git
  scan when a few files are deep or spread over many directories.
  Files outside the selected directories still get full path checks.

## 0.29.0 · 2026-12-16

The [Windows x64 preview](docs/releases/v0.29.0.md) shows how to use the
first line of each matching file to decide which settings to change.
The writer still requires separate approval.

- Compare file changes once across all conditions in `verify --expect-all`.
  On Windows, overlapping read-only Git requests for the same directory
  can share one fresh parent check. Each leaf is still checked separately.
- [Read files discovered by a review](docs/cli.md#read-files-discovered-by-a-review)
  with `find --review --read-matches`. Check the first page of up to 16
  files with original source hits against the same saved review ID.

## 0.28.0 · 2026-12-16

The [Windows x64 preview](docs/releases/v0.28.0.md) shows how to read
a 200-line UTF-16 file across two replies under a 16 KiB JSON limit,
using the same review ID to check for changes between pages.

- Show how to [review a file type](docs/cli.md#preview-a-literal-rule)
  and preserve lines by prefix in Windows help. Explain which exceptions
  to pass to the writer and how to check the staged entries in its reply.
- Let the [Windows writer](docs/edit-host.md#windows-writer-from-source)
  reuse parent directory handles when scanning many small files. Directory
  renames or removals can briefly fail during this additional check.
  Read-only commands retain their usual sharing behavior.
- [Fit the complete JSON reply](docs/cli.md#fit-a-page-to-the-json-reply)
  to a byte budget with `--page-bytes N` on `read` or
  `find --review --read-paths`. Page through whole lines with the same
  review ID. Existing fixed-line requests keep their behavior.

## 0.27.0 · 2026-12-15

The [Windows x64 preview](docs/releases/v0.27.0.md) shows how to read
a 101-line file during review and get the verified text back with the
approved edit. Both text requests are optional.

- Keep locations for [pytest errors](docs/run.md#read-a-failing-assertion-directly)
  in short and one-line tracebacks when excerpt space remains.
- Set the first page size with [`find --review --read-paths --lines N`](docs/cli.md#read-named-files-with-a-review).
  The default stays at 100 lines per file. All files still share the same
  32 KiB text budget.
- Show how to include file text and Git status in a review and follow a
  later page with the same review ID in both Windows writer guides.
- Include [verified file text](docs/edit-host.md#read-the-verified-files-with-the-windows-receipt)
  on request with the Windows writer's `--read-written`. It reuses the
  verification scan. Existing approvals and receipts keep their format.

## 0.26.0 · 2026-12-15

The [Windows x64 preview](docs/releases/v0.26.0.md) reads two files
while reviewing a rename. The example keeps two matches in a comment
and checks both positions in the receipt.

- Windows help now shows how to read two files while reviewing a rename
  and how to [keep whole lines](docs/agents.md) in the approved edit.
  Use the single-rule receipt ID to check a later read.

- Reduce path copying in Git searches and reviews with a narrow scope.
  Sash still validates paths outside the selection and checks the full
  staged listing when recording index evidence.

- Freeze [routine scenario limits](evals/trials/protocol.md#interpret-the-report)
  before a new trial. Report every slowdown against the scenario leader.
  Keep the overall 10% savings requirement, quality and tail checks.

- On Windows, check once sooner for a finished process after capturing
  its output. Git inventories, fixed-commit searches and `sash run` keep
  their existing timeouts, cancellation and checks for active descendants.

- [Read named files while reviewing a replacement](docs/cli.md#read-named-files-with-a-review)
  with `find --review --read-paths`. The saved review guards the bytes
  and supplies the encoding. Add `--changes` for the repository inventory.
  Each result reports its own exit code. Existing calls keep their format.

## 0.25.0 · 2026-12-15

The [Windows x64 preview](docs/releases/v0.25.0.md) shows how to
read two configuration files with different encodings and distinguish
staged, unstaged and untracked paths in one reply.

- Overlap the two Git inventory queries on Windows for small local
  indexes. Stop a pending status scan if the index check fails.
  Keep the same checks for paths Git may silently skip.

- [Read files and inspect Git changes](docs/cli.md#read-files-and-check-changes-together)
  in one CLI call with `read --changes`. Each result keeps its own exit
  code. A mistyped `sash cat` suggests the bounded text reader.

## 0.24.0 · 2026-12-15

The [Windows x64 preview](docs/releases/v0.24.0.md) shows how to review
two files, protect a line and verify the remaining locations by file number.

- Share a [directory prefix](docs/cli.md#share-the-directory-prefix-in-a-numbered-review)
  across numbered review rows with `--file-table`. Each file keeps
  its number, encoding, original text, positions and context.

- Request a [numbered receipt](docs/edit-host.md#return-file-numbers-in-the-receipt)
  for Windows batch renames. The writer can return all verified positions
  without repeating long paths. Keep the original numbered review.

- Show how to [review simultaneous renames](docs/agents.md) from Windows
  help. The example covers approval, tracked files and expected matches
  left by one rule that supplies another rule's source text.

## 0.23.0 · 2026-12-15

See the [Windows x64 preview notes](docs/releases/v0.23.0.md) for a
reviewed chain of two renames, approval checks and rollback limits.

- Group small file reads during large working tree searches. The reader
  keeps the same file order and scan budget and returns large buffers
  separately.

- Show how to review a tracked replacement and check the writer's receipt
  in Windows [command help](docs/agents.md). The separate writer still
  requires explicit approval.

- Let a Windows Node.js host [propose two to eight simultaneous renames](examples/review/README.md#propose-simultaneous-renames)
  in one request. Require an independent decision on the numbered files
  and protected lines. Check all final counts and source coordinates.

- Reduce repeated parent lookups during Windows writer verification
  in dense local directories. A [held directory](docs/adr/0008-windows-writer.md#checking-many-files-in-the-same-directories)
  can briefly block a rename during a reread or final inventory.

- [Approve several renames by file number](docs/edit-host.md#approve-a-batch-by-file-number)
  on Windows when repeated paths would make the command too long.
  The writer checks the original mapping and still returns full paths.

- The [separate Windows writer](docs/edit-host.md#apply-simultaneous-renames-on-windows)
  can apply 2 to 8 explicitly approved literal rules to one original
  review, then verify the final bytes, staged entries and source positions.

- Preserve source locations in [pytest assertion excerpts](docs/run.md#read-a-failing-assertion-directly)
  for short and single-line tracebacks, including focused log capture.

- [Verification receipts](docs/cli.md#get-every-verified-location-in-one-response)
  can recover OLD locations beyond full search pages in the CLI and MCP.
  Explicit pattern filters and the saved pages stay unchanged.

- [Choose whole lines from a paired review](docs/cli.md#choose-exceptions-from-a-paired-review)
  before editing and reuse the same ID to verify the selection in the CLI
  or read-only MCP. Check `baseline.keep_on_verify` first.

## 0.22.0 · 2026-12-15

- The [Windows x64 preview](docs/releases/v0.22.0.md) includes these
  review and log features. Keep 0.22.0 available to read new paired
  searches and focused recordings if you switch back to an earlier version.

- Use [paired reviews](docs/cli.md#review-the-original-names-in-a-batch)
  to keep source positions available even when existing target names
  fill the ordinary search pages. Both CLI and MCP group each row once.

- Check two to eight [simultaneous literal changes](docs/cli.md#verify-several-renames-together)
  against the original bytes. The CLI and read-only MCP server can flag
  intersecting edits and report final positions for every source name.

- Use [`run --focus`](docs/run.md#focus-on-failures-inside-a-long-log)
  with a framework to preserve bounded failure text between the prefix and tail.
  Focused records can have multiple gaps. Read `missing_ranges` and `next_range`.

- Inspect [failure excerpts](docs/run.md#read-a-failing-assertion-directly)
  with exact stream offsets in pytest and Rust diagnostics.

- The Node review host reports [oversized Windows commands](examples/review/README.md#windows-command-length)
  before a search starts or the host asks to run an editor.

- `find --review --brief` shortens the header and keeps all OLD rows.
  With matching Windows builds, use [a numbered review](docs/edit-host.md#approve-numbered-files-on-windows)
  to approve specific files and line exceptions without repeating paths.
  Both options leave the original CLI and MCP review formats available.

## 0.21.0 · 2026-12-15

- The [Windows x64 preview](docs/releases/v0.21.0.md) includes a separate
  native writer, the existing Python editor and the four optional Node.js
  runtime modules. The native writer needs Git and no interpreter.

- Use `sash guide --agent writer` with a matching Windows writer.
  Its [`--replace` form](docs/edit-host.md#short-windows-receipt) returns
  every checked path and remaining position in one short success report.
  A failed edit keeps the available diagnostics.

- Detect an OLD match formed across a replacement boundary before the
  Node.js session asks for approval. For an explicit [single pass](examples/review/README.md#replace-each-original-match-once),
  preview and verify all remaining OLD positions, including those inside NEW.

- Select the [Windows writer](examples/review/README.md#use-the-windows-writer)
  in the Node.js host. Both approval flows can use the native editor
  without starting Python. They still require a complete verification receipt.

- Show the original rows beside a [proposed literal edit](examples/review/README.md#review-a-literal-rule-and-command-together).
  The optional Node.js host checks a separate decision against every
  displayed argument before running the editor.

- Supply the approved literals, scope and count together with
  [`--replace`](docs/edit-host.md#short-receipt-from-source) in the Python
  editor. A successful check returns the complete changed and remaining
  lists once. A failed check keeps the detailed error report.

- Connect a numbered selection to a single approved editor run in the
  [Node.js host](examples/review/README.md#run-one-approved-rename).
  The host keeps the original query and state directory across both calls.
  By default it checks that OLD remains only at the protected positions.

## 0.20.0 · 2026-12-14

- Preview a [literal rule](docs/cli.md#preview-a-literal-rule) during
  review. See the proposed count, paths and whole lines to keep before
  making a separate edit decision.
- Use [read-only MCP](docs/mcp.md#review-a-literal-change-and-get-a-receipt)
  to review all OLD rows and check an editor's changes with a full receipt.
  Oversized results return an inconclusive verdict and preserve the saved ID.

- Build a separate [Windows writer](docs/edit-host.md#windows-writer-from-source)
  from source to plan, apply and verify an explicitly approved selection
  in one process. Only the separate writer can perform the edit.

- Preview file numbers, replacement counts and lines to keep in the
  [optional Node.js example](examples/review/README.md#preview-a-literal-selection).
  The caller still makes an explicit selection before approval.

- Group small verification results in batches of eight for large scans.
  Each file is still checked independently. The initial read keeps its
  original byte budget, and the final Git inventory runs after the reread.

- Size the optional editor's two source reads to the open file. Keep
  the 8 MiB cap and check for unexpected growth before writing.

- Let a [Node.js host](examples/review/README.md#start-with-a-search-form)
  submit an authorized search alongside a structured task. The optional
  source example returns a complete review before any file selection.
  It cannot run an editor.

## 0.19.0 · 2026-12-14

- Add [literal suffixes](docs/cli.md#literal-suffixes) and
  [encoding paths](docs/encoding.md#literal-files-and-directories) for
  CLI, read-only MCP and the Node.js review example. Report a coverage
  gap if a literal decoder path matches no candidate.
- Fix an [encoding path](docs/encoding.md#current-directory-prefixes)
  starting with `./` that could silently fall back to UTF-8 and yield
  a false absence. Start a new search for affected saved queries.
- Let a [Node.js host](examples/review/README.md#require-only-the-protected-positions)
  check that every remaining match is at an explicitly protected position.
  This optional check uses the original selection and never starts an editor.

## 0.18.0 · 2026-12-14

- Add [`verify --receipt`](docs/cli.md#get-every-verified-location-in-one-response)
  for complete changed paths and remaining OLD positions from the same
  byte and index checks. The [optional editor](docs/edit-host.md)
  accepts the same flag after approval.
- Connect native review and the approved edit in
  [two host calls](examples/review/README.md#two-calls-from-a-host).
  The host checks all returned paths and positions before handing
  them to the caller.
- Clarify how to keep a line when a [review](docs/cli.md#review-all-old-lines-together)
  needs a new search before edits. Both guides now describe when to
  drop `--review` and check the new ID.

## 0.17.0 · 2026-12-14

- Add [`find --review`](docs/cli.md#review-all-old-lines-together)
  for a native, read-only view of all OLD lines, columns and optional
  context from one saved scan. Refuse incomplete views and keep the
  original diagnostics and saved page format.
- Add a [host integration example](examples/review/README.md) for
  collecting saved search pages, reviewing targets by number,
  expanding every path for approval and
  collecting a checked result from the optional Python editor. Hosts
  can recover shortened lists from that result and saved verification
  pages without repeating the edit.
- On an incomplete, saved two-literal search at the Git root, [report
  staged entries](docs/cli.md#check-staging-after-a-stop) again when the
  baseline permits it. Mark decoded NUL characters with `decoded_nul`.
  A matching index leaves the coverage gap and exit status intact.

## 0.16.0 · 2026-12-14

- Allow a [one-time line choice](docs/cli.md#preserve-specific-lines)
  after a fresh GBK search when every original OLD match round-trips.
  Older GBK records retain their original restrictions.
- Add an optional [Python editing host](docs/edit-host.md). It requires
  an explicit file list and replacement count. The Sash executable and
  MCP tools retain their existing permissions.

## 0.15.0 · 2026-12-14

- Allow a trusted host to [select Git by absolute path](docs/cli.md#select-a-git-executable)
  with `SASH_GIT_EXE`. The default PATH search stays unchanged.

- Add [read-only byte plans](docs/cli.md#plan-literal-edits) to the CLI.
  Use `find OLD --also NEW --plan` for known edits across many lines, or
  `plan ID` to recheck a saved search before the host edits. Withhold the
  entire plan if the original bytes, scope or staged entries have changed.
- Reject exact replacement projections that would create a new byte order
  mark, including one formed where two GBK byte sequences meet.

- Explain UTF-8 and UTF-16 BOM detection and page limits in the edit
  guides, CLI help and read-only MCP search schema. Ask for full hits
  when the first search needs byte offsets.

## 0.14.0 · 2026-12-14

- Read disjoint line ranges and mixed encodings in a single CLI or
  read-only MCP call. [Require unchanged files](docs/cli.md#require-unchanged-bytes)
  to reuse a saved search's encoding rules and check full-file hashes.

- [Explain line ending changes](docs/cli.md#diagnose-a-line-ending-mismatch)
  in failed CLI and MCP exact checks. A hint requires the full transformed
  file to match the expected digest. The verdict stays failed.

- Forward a successful run's complete stdout to a new CLI process with
  [`run --stdin-from ID`](docs/run.md#send-saved-stdout-as-bytes). Compare the
  reported SHA-256 with a digest from the receiver without rerunning the producer.

- [Check Git staging alone](docs/cli.md#check-staging-after-a-stop) with
  `verify ID --same-index` or `sash_verify` with `same_index: true`. A pass
  covers staged entries only. Keep the original search gaps visible.

- [Choose lines to keep](docs/cli.md#choose-protected-lines-at-verification)
  from the first search when it reports `baseline.keep_on_verify=true`.
  Pass `--keep-line` to an exact check or `keep_lines` to `sash_verify`.
  The choice applies to that check only.

## 0.13.0 · 2026-12-14

- Print a focused cross-file edit guide from the binary with
  `sash guide --agent edits` or add `--lang zh` for Chinese.
- Report changed paths and remaining OLD locations in a bounded
  [edit summary](docs/cli.md#report-the-changed-files) on a byte-exact pass.
  Keep staged entry failures visible in both compact and full replies.
- Preserve the original baseline in recovery advice for large MCP rechecks.
  Escape line separators and bidirectional controls in human-readable paths.
- Use a recursive GBK override for nested INI files in the CLI agent guides.
- Reuse the validated text of each file when computing expected edit
  hashes. Verification still reads the current bytes independently.

## 0.12.1 · 2026-12-14

- Reject `--same-index` without `--exact-replacement` even with explicit
  presence options. Earlier CLI results without `index_entries.verdict`
  cannot establish unchanged staging. [Recovery steps](docs/cli.md#preserve-staged-entries).
- Reject raw output combined with either JSON flag, including flags
  before the subcommand. Previously that order could emit raw bytes.
- Show how to specify known GBK input on the first search in the
  [agent guides](docs/agents.md). Add two CLI regression checks.

## 0.12.0 · 2026-12-14

- Protect selected lines with [`--keep-line`](docs/cli.md#preserve-specific-lines)
  or MCP `keep_lines` before an exact edit. Check all other bytes and
  keep protected occurrences in the ordinary counts. Earlier versions
  reject saved IDs containing this option.
- Add [`--ascii-json`](docs/cli.md#reading-an-observation) for Unicode
  responses sent through non-UTF-8 PowerShell pipes.
- Put [saved log positions](docs/run.md) before long excerpts, including
  separate tail offsets when the middle is missing.
- Check the final Windows file name and type on one attribute handle
  after the independent content check. See the
  [paired measurements](evals/recheck.md#checking-the-final-git-inventory-without-reading-content).

## 0.11.1 · 2026-12-14

- On Windows, check the file type on the handle used to read the bytes
  for eligible drive paths. Keep ancestor checks, Git spelling checks,
  independent rereads and the final inventory. See the
  [paired development runs](evals/recheck.md#checking-the-leaf-before-reading).
- Extend direct read checks to directory junctions and symbolic links.
  The offline trial protocol now checks the planned task mix before
  collection and requires independently recorded session reviews.
- Preserve quiet Rust test names and handle ` - ` in pytest paths and
  parameter IDs. See [failure diagnosis](docs/run.md) for the limits.

## 0.11.0 · 2026-12-14

- Use [`--hit-pattern 0`](docs/cli.md#keep-locations-for-one-pattern)
  or `"hit_pattern":0` with a two-term search to keep locations for the
  old name and counts for both names. Selection precedes the retention
  limits. Existing commands keep their original behavior.
- Show whether the selected locations fit. Preserve the selection on
  saved pages, combined checks and exact byte comparisons. Older builds
  reject IDs created with this option.

## 0.10.0 · 2026-12-14

- Fix a possible false absence result for recursive working searches
  when Git lists a nested checkout as one directory. Disjoint path
  selections no longer report an unrelated ambiguous name. Rerun
  affected searches and checks from earlier versions.
- Show whether the initial search has enough evidence for an exact
  replacement and staged entry comparison before editing. Applies to
  CLI and read-only MCP. Existing search and exit semantics are unchanged.
- Expand the [executable regression suite](evals/trials/README.md)
  from 52 to 54 checks and report [0.9.1 timings](docs/comparison.md#091-release-check).

## 0.9.1 · 2026-12-14

- Validate Git path spelling on the open Windows file before its first
  read. Preserve the per-component link checks, second content read
  and final inventory. See the [paired comparisons](evals/recheck.md#checking-the-file-name-on-the-read-handle).
- Show a recovery hint when saving fails. Preserve the original
  search verdict, native exit and output preview.
- Add version context and saved ID checks to the bilingual
  [agent guides](docs/agents.md). The [release edit replay](evals/release-replay.md)
  records the extra calls and the setup mistakes behind the change.

## 0.9.0 · 2026-12-14

- Check the actual shell arguments against a [fixed sample](docs/cli.md#check-the-current-shell-invocation)
  with `doctor --handoff`. Original doctor calls still check the native child.
- Validate and open selected Git paths in one worker during the first
  read. Keep both content reads and the last inventory on a recheck.
- Publish a [regression runner](evals/trials/protocol.md#check-a-candidate-executable)
  that records missing evidence against the supplied executable's hash.

## 0.8.0 · 2026-12-14

- Flag [ambiguous encoding rules](docs/encoding.md) on nested paths.
  A saved check cannot confirm a rename across undecided files.

- Retain readable [test failure details](docs/run.md#inspect-failing-tests)
  around broken lines. Report a conflict when a pytest usage error
  accompanies a later pass summary.

- Show how to select one application path when PowerShell discovers
  several installations of the same program.

- Verify [staged entries](docs/cli.md#preserve-staged-entries) with
  `--exact-replacement --same-index` or the read-only MCP equivalent.
  Use the counts from the same recheck to inspect old and new names.

- Explain when a glob selects an exact dotfile name. Include a recursive
  suffix example in both agent guides. Keep the requested scope intact.

- Request [compact JSON](docs/cli.md#compact-replies) for CLI and MCP
  searches and rechecks. Retain full saved matches for later retrieval.

- Reduce Git launches for [working-scope searches](evals/recheck.md#working-results).
  A tagged listing now distinguishes tracked and new files in a single
  process. Rechecks still read contents twice and repeat the listing.

## 0.7.0 · 2026-12-14

- Put the CLI exit code and decision before long JSON excerpts. A
  PowerShell wrapper may report a different status. Add [first-call
  checks](evals/README.md#powershell-command-selection) for direct
  invocation and the JSON pipe.

- Verify a [byte-exact literal replacement](docs/cli.md#verify-an-exact-replacement)
  across the original file set in the CLI and read-only MCP. Report
  unexpected edits and missing evidence separately.

- Select files with [`-g` or `--glob`](docs/cli.md#file-globs) in the CLI
  or `globs` in MCP. Repeat the selection during verification, including
  newly eligible files. Keep literal paths distinct.

- Report the [search boundary](docs/cli.md#scope-and-text) in the CLI
  and read-only MCP results. Preserve it on saved pages. Rechecking a
  subtree that became a Git root now reports an unknown verdict.
- Include a recovery hint when Git cannot list files. Directory scope
  remains explicit because it may expose ignored files.

## 0.6.0 · 2026-12-13

- Print a short, reviewable [project instruction](docs/agents.md) in English
  or Chinese with `sash guide --agent cli` or `sash guide --agent mcp`.
- Send a reviewed JSON argument array to `run --args-stdin` without an
  intermediate file. The Windows pipe requires a UTF-8 BOM. See the
  [PowerShell example](docs/run.md#choose-the-argument-source).
- Explain scope and tool selection in the read-only MCP catalog. Exercise
  all four tools through a disposable Codex app server session.
- Overlap working-tree file reads and verification on larger path sets.
  Keep the original page order and repeat content and membership checks.
  See the [Windows measurements](evals/recheck.md#strict-working-tree-reads-across-two-builds)
  and [buffer limits](docs/cli.md).

## 0.5.0 · 2026-12-13

- Run one recheck for every condition of a multi-pattern baseline. Use
  `--expect-all absent,present` or `expect_all` on the read-only MCP tool.
- Preserve an optional tail of each output stream. `output` uses the original
  byte offsets and stops at gaps. `diagnose` separates tail evidence.
- Add a [paired CLI experiment](evals/recheck.md) and verify the packaged
  executable with over 16 MiB per stream.

## 0.4.0 · 2026-12-13

- Count up to 16 literals or line regexes per search. Verify each condition
  independently with the original result ID in the CLI and read-only MCP.
- Inspect staged, unstaged, renamed and new files with `changes`. The CLI can
  also check an immutable local Git commit using Git 2.45 or newer.
- Keep missing UTF-16 signatures and uncertain directory membership visible
  on recheck. Distinguish single-pass scans, rechecks and fixed observations.
- Put verdicts first in MCP text replies and bound the combined response.
  Document [Codex and Claude Code setup](docs/mcp.md).
- Add [offline paired trial tooling](evals/trials/README.md). Real agent
  throughput has not yet been measured.

## 0.3.0 · 2026-12-13

- Add local-only native execution, explicit JSON argument arrays, byte-range
  output retrieval and Windows process-tree cancellation on timeout.
- Inspect retained pytest and Rust logs without repeating the test command.
- Require Rust 1.100 or newer for the Windows process API.

## 0.2.0 · 2026-12-13

- Preserve unknown scope membership after an earlier scan budget stop.
  Surface ambiguous Windows Git paths and retain stale-page warnings on large replies.

- Add a [read-only MCP server](docs/mcp.md) with a fixed workspace and four tools.
- Batch reads include per-file gaps, continuation lines and SHA-256 hashes.
- Use `sash guide` or `sash guide --lang zh` for built-in examples.
- Verify stdio behavior against the extracted release archive. Rust 1.88 or newer
  is required to build the MCP adapter from source.

## 0.1.0 · 2026-12-13

- Check native argument, pipe and exit status handling with `doctor`.
- Find literals across tracked, working and directory scopes. Preserve byte
  offsets, context and explicit gaps for mixed UTF-8, UTF-16 and GBK content.
- Read frozen pages with `show` and repeat queries with `verify` after edits.
- Add the [offline comparison](docs/comparison.md) and [Windows guide](docs/install.md).
